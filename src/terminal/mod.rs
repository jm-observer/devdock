//! 内置终端（ConPTY）。归属：terminal 子任务。契约见 docs/design.md §terminal。
//!
//! 每个会话三条线程：
//! - **reader**：阻塞读 PTY 输出，原样转给 flusher；
//! - **flusher**：攒批（[`BATCH_WINDOW`] 或 [`BATCH_BYTES`] 先到者）经 `Channel` 推前端，
//!   reader 断开后发 `Exit`；
//! - **waiter**：`child.wait()`。ConPTY 的坑：子进程退出后输出管道**不会**自己 EOF，
//!   要等 `ClosePseudoConsole`（即 drop master）。所以 waiter 拿到退出码后从表里摘掉会话，
//!   drop master → reader 读到 EOF → flusher 冲完最后一批再发 Exit，输出不会被截尾。

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context};
use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, MasterPty, PtySize};
use tauri::ipc::Channel;

mod capture;

/// 攒批时间窗：首个字节到达后最多等这么久再推（~一帧）。
const BATCH_WINDOW: Duration = Duration::from_millis(8);
/// 攒批上限：攒够即推，不等时间窗。
const BATCH_BYTES: usize = 32 * 1024;

type Sessions = Arc<Mutex<HashMap<u32, Session>>>;

/// 所有 PTY 会话（id → 会话）。
#[derive(Default)]
pub struct TermState {
    next_id: AtomicU32,
    sessions: Sessions,
}

struct Session {
    /// 单独加锁：大段粘贴写阻塞时不占住整张表。
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    master: Mutex<Box<dyn MasterPty + Send>>,
    killer: Box<dyn ChildKiller + Send + Sync>,
    pid: Option<u32>,
}

impl Session {
    /// 结束整棵进程树：`taskkill /T` 先杀子孙（cargo run 起的服务之类），再兜底杀 pwsh 本身。
    /// 之后 waiter 收到退出 → 摘表 → drop master，会话自然收尾。
    fn kill_tree(&mut self) {
        if let Some(pid) = self.pid {
            kill_tree_by_pid(pid);
        }
        let _ = self.killer.kill();
    }
}

impl TermState {
    /// 应用退出时调用：杀掉全部会话的进程树并关闭 PTY。
    pub fn kill_all(&self) {
        let drained: Vec<Session> = {
            let mut map = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
            map.drain().map(|(_, s)| s).collect()
        };
        for mut s in drained {
            s.kill_tree();
            drop(s); // drop master = ClosePseudoConsole
        }
    }

    fn spawn(
        &self,
        cwd: &str,
        hook: &Path,
        cols: u16,
        rows: u16,
        on_event: Channel<TermEvent>,
        command: Option<&str>,
        project_path: Option<&str>,
        skip_history: bool,
    ) -> anyhow::Result<u32> {
        let cwd = Path::new(cwd);
        anyhow::ensure!(cwd.is_dir(), "目录不存在：{}", cwd.display());

        let pair = native_pty_system()
            .openpty(pty_size(cols, rows))
            .context("openpty 失败")?;

        let mut command = shell_command(cwd, hook, command);
        command.env("DEVDOCK_PROJECT_PATH", project_path.unwrap_or_default());
        command.env(
            "DEVDOCK_SKIP_STARTUP_HISTORY",
            if skip_history { "1" } else { "" },
        );
        let mut child = pair
            .slave
            .spawn_command(command)
            .context("启动 PowerShell 失败")?;
        // slave 持有 PseudoConsole 的一份引用，不放掉的话 drop master 也关不掉 ConPTY
        drop(pair.slave);

        let pid = child.process_id();
        let killer = child.clone_killer();
        let reader = pair
            .master
            .try_clone_reader()
            .context("取 PTY reader 失败")?;
        let writer = pair.master.take_writer().context("取 PTY writer 失败")?;

        let id = self.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        self.sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(
                id,
                Session {
                    writer: Arc::new(Mutex::new(writer)),
                    master: Mutex::new(pair.master),
                    killer,
                    pid,
                },
            );

        let (data_tx, data_rx) = mpsc::channel::<Vec<u8>>();
        let (exit_tx, exit_rx) = mpsc::channel::<Option<i32>>();

        std::thread::Builder::new()
            .name(format!("term-{id}-reader"))
            .spawn(move || read_loop(reader, data_tx))
            .context("起 reader 线程失败")?;

        std::thread::Builder::new()
            .name(format!("term-{id}-flusher"))
            .spawn(move || flush_loop(data_rx, exit_rx, on_event))
            .context("起 flusher 线程失败")?;

        let sessions = self.sessions.clone();
        std::thread::Builder::new()
            .name(format!("term-{id}-waiter"))
            .spawn(move || {
                let code = child.wait().ok().map(|s| s.exit_code() as i32);
                let _ = exit_tx.send(code);
                // 摘表并 drop（锁外 drop，ClosePseudoConsole 可能要等一会儿）
                let removed = sessions
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&id);
                drop(removed);
            })
            .context("起 waiter 线程失败")?;

        Ok(id)
    }

    fn with_session<T>(
        &self,
        id: u32,
        f: impl FnOnce(&mut Session) -> anyhow::Result<T>,
    ) -> anyhow::Result<T> {
        let mut map = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        let s = map
            .get_mut(&id)
            .ok_or_else(|| anyhow!("终端会话 {id} 不存在或已退出"))?;
        f(s)
    }
}

fn read_loop(mut reader: Box<dyn Read + Send>, tx: mpsc::Sender<Vec<u8>>) {
    let mut buf = vec![0u8; 16 * 1024];
    loop {
        match reader.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if tx.send(buf[..n].to_vec()).is_err() {
                    break;
                }
            }
        }
    }
}

fn flush_loop(
    rx: mpsc::Receiver<Vec<u8>>,
    exit_rx: mpsc::Receiver<Option<i32>>,
    out: Channel<TermEvent>,
) {
    let mut batch: Vec<u8> = Vec::with_capacity(BATCH_BYTES);
    // 前端已关（标签被关、窗口刷新）时 send 会失败；照常排空，直到 reader 断开
    let mut front_alive = true;
    let mut capture = capture::Capture::new(crate::history::log_dir());
    let mut send = |bytes: Vec<u8>, alive: &mut bool| {
        capture.push(&bytes, |event| {
            if *alive {
                let _ = out.send(event);
            }
        });
        if *alive && out.send(TermEvent::Data { bytes }).is_err() {
            *alive = false;
        }
    };
    'outer: while let Ok(chunk) = rx.recv() {
        batch.extend_from_slice(&chunk);
        let deadline = Instant::now() + BATCH_WINDOW;
        while batch.len() < BATCH_BYTES {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            match rx.recv_timeout(left) {
                Ok(chunk) => batch.extend_from_slice(&chunk),
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => {
                    send(std::mem::take(&mut batch), &mut front_alive);
                    break 'outer;
                }
            }
        }
        send(
            std::mem::replace(&mut batch, Vec::with_capacity(BATCH_BYTES)),
            &mut front_alive,
        );
    }
    if !batch.is_empty() {
        send(batch, &mut front_alive);
    }
    capture.finish();
    // reader 断开只会发生在 waiter 摘表之后，退出码此时基本已就绪；给个上限防万一
    let code = exit_rx.recv_timeout(Duration::from_secs(3)).ok().flatten();
    if front_alive {
        let _ = out.send(TermEvent::Exit { code });
    }
}

/// 生产用的 shell 启动命令（测试也走它）。
/// `hook` 由调用方给：生产走 `history::hook_script_path(&app)`（打包后在 resource 目录），
/// 测试走 `history::hook_script_path_dev()`。
fn shell_command(cwd: &Path, hook: &Path, command: Option<&str>) -> CommandBuilder {
    restore_ctrl_c_processing();
    let mut cmd = CommandBuilder::new(find_shell());
    for a in shell_args(hook) {
        cmd.arg(a);
    }
    cmd.cwd(cwd);
    cmd.env("DEVDOCK", "1");
    cmd.env("DEVDOCK_STARTUP_COMMAND", command.unwrap_or_default());
    cmd.env("DEVDOCK_STARTUP_CWD", cwd.as_os_str());
    // 部分工具（如 git 的分页器）按 TERM 判断颜色能力
    cmd.env("TERM", "xterm-256color");
    cmd.env("COLORTERM", "truecolor");
    cmd
}

fn pty_size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        rows: rows.max(1),
        cols: cols.max(1),
        pixel_width: 0,
        pixel_height: 0,
    }
}

/// pwsh（PowerShell 7）优先，找不到退回 Windows PowerShell 5.1。
fn find_shell() -> PathBuf {
    if let Some(p) = which_in_path("pwsh.exe") {
        return p;
    }
    for base in [
        std::env::var_os("ProgramFiles"),
        std::env::var_os("ProgramW6432"),
    ]
    .into_iter()
    .flatten()
    {
        let p = PathBuf::from(base)
            .join("PowerShell")
            .join("7")
            .join("pwsh.exe");
        if p.is_file() {
            return p;
        }
    }
    PathBuf::from("powershell.exe")
}

fn which_in_path(exe: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|d| d.join(exe))
        .find(|p| p.is_file())
}

/// `-NoLogo -NoExit -ExecutionPolicy Bypass -Command "<UTF-8 设置>; . '<hook>'"`。
/// 输出编码设成 UTF-8：ConPTY 在 Windows 代码页（936）下会把非 ASCII 原生程序输出转坏。
/// `-ExecutionPolicy Bypass` 只作用于这个进程：回退到 Windows PowerShell 5.1 时，默认的
/// Restricted 策略会拒绝 dot-source hook（本机实测）；pwsh 下加上也无副作用。
fn shell_args(hook: &Path) -> Vec<String> {
    let hook = hook.display().to_string().replace('\'', "''");
    let script = format!(
        "$__dd_utf8=[Text.UTF8Encoding]::new($false); \
         [Console]::OutputEncoding=$__dd_utf8; [Console]::InputEncoding=$__dd_utf8; \
         $OutputEncoding=$__dd_utf8; Remove-Variable __dd_utf8; \
         if (Test-Path -LiteralPath '{hook}') {{ . '{hook}' }}; \
         if ($env:DEVDOCK_STARTUP_COMMAND) {{ \
             . (& {{ \
                 $command = $env:DEVDOCK_STARTUP_COMMAND; \
                 $dir = $env:DEVDOCK_STARTUP_CWD; \
                 $skipHistory = $env:DEVDOCK_SKIP_STARTUP_HISTORY -eq '1'; \
                 Remove-Item Env:DEVDOCK_STARTUP_COMMAND, Env:DEVDOCK_STARTUP_CWD; \
                 Remove-Item Env:DEVDOCK_SKIP_STARTUP_HISTORY -ErrorAction SilentlyContinue; \
                 Set-Location -LiteralPath $dir -ErrorAction Stop; \
                 $script = [scriptblock]::Create($command); \
                 Write-Host ('> ' + $command); \
                 if (-not $skipHistory -and $command.Trim() -and -not $command.StartsWith(' ') -and \
                     (Get-Command __devdock_WriteEntry -ErrorAction SilentlyContinue)) {{ \
                     try {{ __devdock_WriteEntry ([DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()) (__devdock_Cwd) $command }} catch {{ }} \
                 }}; \
                 $script \
             }}) \
         }}"
    );
    vec![
        "-NoLogo".into(),
        "-NoExit".into(),
        "-ExecutionPolicy".into(),
        "Bypass".into(),
        "-Command".into(),
        script,
    ]
}

/// 「忽略 Ctrl+C」是进程属性、**随 CreateProcess 继承**：devdock 若被某个设过
/// `SetConsoleCtrlHandler(NULL, TRUE)` 的父进程拉起（IDE、某些启动器、后台任务），
/// 终端里所有程序都会对 Ctrl+C 无动于衷（实测 ping 打不断）。起 shell 前复位一次。
#[cfg(windows)]
fn restore_ctrl_c_processing() {
    #[link(name = "kernel32")]
    extern "system" {
        fn SetConsoleCtrlHandler(
            handler: Option<unsafe extern "system" fn(u32) -> i32>,
            add: i32,
        ) -> i32;
    }
    // SAFETY: handler 传 NULL、add=FALSE 只是清掉本进程的忽略标志，无指针参与
    unsafe {
        SetConsoleCtrlHandler(None, 0);
    }
}

#[cfg(not(windows))]
fn restore_ctrl_c_processing() {}

#[cfg(windows)]
fn kill_tree_by_pid(pid: u32) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let _ = std::process::Command::new("taskkill")
        .args(["/T", "/F", "/PID", &pid.to_string()])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status();
}

#[cfg(not(windows))]
fn kill_tree_by_pid(pid: u32) {
    let _ = std::process::Command::new("kill")
        .args(["-9", &pid.to_string()])
        .status();
}

/// 推给前端的事件。`data` 为原始字节（前端 `Uint8Array` 喂给 xterm.write）。
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum TermEvent {
    Data { bytes: Vec<u8> },
    Run { id: Option<String> },
    Exit { code: Option<i32> },
}

/// 在 `cwd` 起一个 pwsh（dot-source hook），返回会话 id。
#[tauri::command]
pub async fn term_spawn(
    app: tauri::AppHandle,
    state: tauri::State<'_, TermState>,
    cwd: String,
    cols: u16,
    rows: u16,
    on_event: Channel<TermEvent>,
    command: Option<String>,
    project_path: Option<String>,
    skip_history: Option<bool>,
) -> Result<u32, String> {
    let hook = crate::history::hook_script_path(&app);
    state
        .spawn(
            &cwd,
            &hook,
            cols,
            rows,
            on_event,
            command.as_deref(),
            project_path.as_deref(),
            skip_history.unwrap_or(false),
        )
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub async fn term_write(
    state: tauri::State<'_, TermState>,
    id: u32,
    data: String,
) -> Result<(), String> {
    let writer = state
        .with_session(id, |s| Ok(s.writer.clone()))
        .map_err(|e| format!("{e:#}"))?;
    // PTY 输入缓冲满时 write 会阻塞（大段粘贴），放到阻塞线程池里
    tauri::async_runtime::spawn_blocking(move || -> anyhow::Result<()> {
        let mut w = writer.lock().unwrap_or_else(|e| e.into_inner());
        w.write_all(data.as_bytes()).context("写入终端失败")?;
        w.flush().context("写入终端失败")?;
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub async fn term_resize(
    state: tauri::State<'_, TermState>,
    id: u32,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    state
        .with_session(id, |s| {
            let m = s.master.lock().unwrap_or_else(|e| e.into_inner());
            m.resize(pty_size(cols, rows)).context("调整终端尺寸失败")
        })
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub async fn term_kill(state: tauri::State<'_, TermState>, id: u32) -> Result<(), String> {
    // 已退出（waiter 摘表了）视为成功：关标签时进程可能刚好自己退了
    let session = state
        .sessions
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&id);
    if let Some(mut s) = session {
        tauri::async_runtime::spawn_blocking(move || {
            s.kill_tree();
            drop(s);
        })
        .await
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn startup_command_runs_in_requested_directory_and_records_history_once() {
        let (command, recorded) = run_test_startup_command(false);
        let recorded = recorded.unwrap();
        assert_eq!(recorded.lines().count(), 1);
        let entry: crate::model::HistoryEntry = serde_json::from_str(&recorded).unwrap();
        assert_eq!(entry.cmd, command);
    }

    #[cfg(windows)]
    #[test]
    fn link_startup_command_runs_without_recording_history() {
        let (_, recorded) = run_test_startup_command(true);
        assert!(recorded.is_none(), "unexpected history: {recorded:?}");
    }

    #[cfg(windows)]
    fn run_test_startup_command(skip_history: bool) -> (&'static str, Option<String>) {
        let temp = tempfile::tempdir().unwrap();
        let cwd = temp.path().join("project [1]");
        std::fs::create_dir(&cwd).unwrap();
        let history = temp.path().join("history.jsonl");
        let command = r#"$message = 'a "quoted" value'
if (-not (Test-Path Env:DEVDOCK_STARTUP_COMMAND) -and -not (Test-Path Env:DEVDOCK_SKIP_STARTUP_HISTORY)) {
    [IO.File]::WriteAllText((Join-Path $PWD 'result.txt'), $message)
}"#;
        let args = shell_args(&crate::history::hook_script_path_dev());
        let output = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive"])
            .args(args.iter().filter(|arg| arg.as_str() != "-NoExit"))
            .current_dir(temp.path())
            .env("DEVDOCK_STARTUP_COMMAND", command)
            .env("DEVDOCK_STARTUP_CWD", &cwd)
            .env(
                "DEVDOCK_SKIP_STARTUP_HISTORY",
                if skip_history { "1" } else { "0" },
            )
            .env("DEVDOCK_HISTORY_FILE", &history)
            .output()
            .unwrap();
        assert!(output.status.success(), "{:?}", output);
        assert_eq!(
            std::fs::read_to_string(cwd.join("result.txt")).unwrap(),
            r#"a "quoted" value"#
        );
        let recorded = history
            .exists()
            .then(|| std::fs::read_to_string(history).unwrap());
        (command, recorded)
    }

    #[test]
    fn shell_args_escapes_single_quote_in_hook_path() {
        let args = shell_args(Path::new(r"C:\Users\o'neil\devdock-hook.ps1"));
        assert_eq!(
            &args[..5],
            &[
                "-NoLogo",
                "-NoExit",
                "-ExecutionPolicy",
                "Bypass",
                "-Command"
            ]
        );
        assert!(
            args[5].contains(r". 'C:\Users\o''neil\devdock-hook.ps1'"),
            "{}",
            args[5]
        );
        assert!(args[5].contains("UTF8Encoding"));
    }

    #[test]
    fn pty_size_never_zero() {
        let s = pty_size(0, 0);
        assert_eq!((s.cols, s.rows), (1, 1));
    }

    #[test]
    fn find_shell_returns_something() {
        let p = find_shell();
        let name = p.file_name().unwrap().to_string_lossy().to_lowercase();
        assert!(name == "pwsh.exe" || name == "powershell.exe", "{name}");
    }

    /// 真起一个 ConPTY：验证输出能读到、退出后 reader 会 EOF（即 drop master 能关掉 ConPTY）。
    #[cfg(windows)]
    #[test]
    fn conpty_roundtrip_and_eof_after_exit() {
        let pair = native_pty_system().openpty(pty_size(80, 24)).unwrap();
        let mut cmd = CommandBuilder::new("cmd.exe");
        cmd.args(["/c", "echo devdock-%DEVDOCK%"]);
        cmd.env("DEVDOCK", "1");
        let mut child = pair.slave.spawn_command(cmd).unwrap();
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || read_loop_collect(&mut reader, tx));
        // ConPTY 启动时发 DSR（ESC[6n）并阻塞子进程直到收到光标位置回应（实测不回就卡几十秒）。
        // 生产里 xterm.js 会自动应答；测试里手动回一个。
        let mut writer = pair.master.take_writer().unwrap();
        writer.write_all(b"\x1b[1;1R").unwrap();
        child.wait().unwrap();
        drop(writer);
        drop(pair.master);
        let out = rx
            .recv_timeout(Duration::from_secs(10))
            .expect("reader 未在 drop master 后 EOF");
        let text = String::from_utf8_lossy(&out);
        assert!(text.contains("devdock-1"), "{text:?}");
    }

    #[cfg(windows)]
    #[test]
    fn conpty_passes_powershell_run_markers_and_output() {
        let temp = tempfile::tempdir().unwrap();
        let history = temp.path().join("history.jsonl");
        let pair = native_pty_system().openpty(pty_size(120, 24)).unwrap();
        let mut cmd = shell_command(
            temp.path(),
            &crate::history::hook_script_path_dev(),
            Some("$global:__devdockHook.OrigPrompt = { 'devdock-test> ' }; Write-Output 'devdock-log-test'"),
        );
        cmd.env("DEVDOCK_HISTORY_FILE", &history);
        let mut child = pair.slave.spawn_command(cmd).unwrap();
        drop(pair.slave);
        let reader = pair.master.try_clone_reader().unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || read_loop(reader, tx));
        let mut writer = pair.master.take_writer().unwrap();
        writer.write_all(b"\x1b[1;1R").unwrap();
        let mut out = Vec::new();
        let end_marker = b"devdock-test> ";
        for expected in 1..=3 {
            let deadline = Instant::now() + Duration::from_secs(5);
            while out
                .windows(end_marker.len())
                .filter(|bytes| *bytes == end_marker)
                .count()
                < expected
            {
                let chunk = rx
                    .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                    .unwrap_or_else(|error| panic!("{error}: {:?}", String::from_utf8_lossy(&out)));
                out.extend(chunk);
            }
            if expected < 3 {
                writer
                    .write_all(b"Write-Output 'devdock-interactive'\r")
                    .unwrap();
            }
        }
        writer.write_all(b"exit\r").unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while child.try_wait().unwrap().is_none() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        if child.try_wait().unwrap().is_none() {
            child.kill().unwrap();
        }
        drop(writer);
        drop(pair.master);
        while let Ok(chunk) = rx.recv_timeout(Duration::from_secs(5)) {
            out.extend(chunk);
        }
        let text = String::from_utf8_lossy(&out);
        let entry: crate::model::HistoryEntry = serde_json::from_str(
            std::fs::read_to_string(history)
                .unwrap()
                .lines()
                .next()
                .unwrap(),
        )
        .unwrap();
        let id = entry.run_id.unwrap();
        let logs = temp.path().join("logs");
        let mut capture = capture::Capture::new(logs.clone());
        let mut events = Vec::new();
        for chunk in out.chunks(3) {
            capture.push(chunk, |event| events.push(event));
        }
        capture.finish();
        assert!(
            matches!(events.first(), Some(TermEvent::Run { id: Some(start) }) if start == &id),
            "{text:?}"
        );
        assert!(
            matches!(events.get(1), Some(TermEvent::Run { id: None })),
            "{text:?}"
        );
        let log = std::fs::read_to_string(logs.join(format!("{id}.log"))).unwrap();
        assert!(log.contains("devdock-log-test"), "{log:?} in {text:?}");
        assert!(
            !log.contains("Write-Output") && !log.contains("6973"),
            "{log:?}"
        );
        for pair in events[..6].chunks_exact(2).skip(1) {
            let [TermEvent::Run { id: Some(id) }, TermEvent::Run { id: None }] = pair else {
                panic!("missing markers for repeated command: {text:?}");
            };
            let log = std::fs::read_to_string(logs.join(format!("{id}.log"))).unwrap();
            assert!(log.contains("devdock-interactive"), "{log:?} in {text:?}");
        }
    }

    /// 回归：父进程带着「忽略 Ctrl+C」拉起 devdock 时，终端里的 ^C 仍要能打断前台程序。
    #[cfg(windows)]
    #[test]
    fn ctrl_c_interrupts_even_if_parent_ignored_it() {
        #[link(name = "kernel32")]
        extern "system" {
            fn SetConsoleCtrlHandler(
                h: Option<unsafe extern "system" fn(u32) -> i32>,
                add: i32,
            ) -> i32;
        }
        unsafe { SetConsoleCtrlHandler(None, 1) }; // 模拟继承来的忽略标志

        let pair = native_pty_system().openpty(pty_size(120, 30)).unwrap();
        let mut cmd = shell_command(
            &std::env::temp_dir(),
            &crate::history::hook_script_path_dev(),
            None,
        );
        // hook 是真的：不重定向的话，测试里敲的命令会写进用户真实的 history.jsonl
        let hist = tempfile::tempdir().unwrap();
        cmd.env("DEVDOCK_HISTORY_FILE", hist.path().join("history.jsonl"));
        let mut child = pair.slave.spawn_command(cmd).unwrap();
        drop(pair.slave);
        let reader = pair.master.try_clone_reader().unwrap();
        let mut writer = pair.master.take_writer().unwrap();
        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        std::thread::spawn(move || read_loop(reader, tx));
        writer.write_all(b"\x1b[1;1R").unwrap(); // 应答 ConPTY 启动时的 DSR
                                                 // ping 跑 30 秒。^C 会连同整条语句列表一起中止，所以标记命令要在 ^C 之后单独发：
                                                 // ping 被打断 → pwsh 回到提示符立刻执行它；没打断 → 这行进 ping 的输入缓冲，30 秒后才执行。
        writer.write_all(b"ping -n 30 127.0.0.1\r").unwrap();
        // 等 ping 真的在跑（出现回复行，中英文系统都带 TTL=）再发 ^C。固定 sleep 在并行跑测试时
        // 不够：hook 加载 + pwsh 冷启动在负载下会超过 3 秒，^C 落在 ping 开始之前就测不到东西。
        let mut out = Vec::new();
        let started = Instant::now() + Duration::from_secs(30);
        while Instant::now() < started && !String::from_utf8_lossy(&out).contains("TTL=") {
            if let Ok(c) = rx.recv_timeout(Duration::from_millis(200)) {
                out.extend(c);
            }
        }
        assert!(
            String::from_utf8_lossy(&out).contains("TTL="),
            "30 秒内 ping 没有开始输出"
        );
        writer.write_all(b"\x03").unwrap(); // xterm.js 对 Ctrl+C 发的就是这个字节
        std::thread::sleep(Duration::from_millis(800));
        writer.write_all(b"'PING-' + 'DONE'\r").unwrap();

        let deadline = Instant::now() + Duration::from_secs(10);
        out.clear();
        while Instant::now() < deadline && !String::from_utf8_lossy(&out).contains("PING-DONE") {
            if let Ok(c) = rx.recv_timeout(Duration::from_millis(200)) {
                out.extend(c);
            }
        }
        let interrupted = String::from_utf8_lossy(&out).contains("PING-DONE");
        let _ = child.kill();
        drop(writer);
        drop(pair.master);
        assert!(interrupted, "^C 3 秒后发出，10 秒内 ping 仍未结束");
    }

    /// 实测探针（`cargo test conpty_probe -- --ignored --nocapture`）：用与生产相同的启动参数
    /// 起 pwsh，检查 ConPTY 是否原样透传 OSC 7 / 9;9 / 8、中文输出、大量输出耗时。
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn conpty_probe() {
        let pair = native_pty_system().openpty(pty_size(120, 30)).unwrap();
        let mut cmd = CommandBuilder::new(find_shell());
        for a in shell_args(&crate::history::hook_script_path_dev()) {
            cmd.arg(a);
        }
        cmd.env("DEVDOCK", "1");
        let hist = tempfile::tempdir().unwrap();
        cmd.env("DEVDOCK_HISTORY_FILE", hist.path().join("history.jsonl"));
        let mut child = pair.slave.spawn_command(cmd).unwrap();
        drop(pair.slave);
        let reader = pair.master.try_clone_reader().unwrap();
        let mut writer = pair.master.take_writer().unwrap();
        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        std::thread::spawn(move || read_loop(reader, tx));
        // ConPTY 启动时会发 DSR（ESC[6n）查询光标位置，不回应的话部分版本会卡住输出
        writer.write_all(b"\x1b[1;1R").unwrap();

        let script = concat!(
            "Write-Host \"A`e]7;file://host/D:/git/%E4%B8%AD%E6%96%87`e\\B\"; ",
            "Write-Host \"C`e]9;9;`\"D:\\资料`\"`e\\D\"; ",
            "Write-Host \"E`e]8;;https://example.com`e\\link`e]8;;`e\\F\"; ",
            "Write-Host '中文输出✓'; cmd /c echo 原生程序中文; ",
            "$sw=[Diagnostics.Stopwatch]::StartNew(); 1..20000 | % { \"line $_\" }; ",
            "Write-Host \"ELAPSED=$($sw.ElapsedMilliseconds)\"; exit 7\r",
        );
        writer.write_all(script.as_bytes()).unwrap();
        writer.flush().unwrap();

        let t0 = Instant::now();
        let code = child.wait().unwrap().exit_code();
        drop(writer);
        drop(pair.master);
        let mut all = Vec::new();
        while let Ok(c) = rx.recv_timeout(Duration::from_secs(10)) {
            all.extend(c);
        }
        let text = String::from_utf8_lossy(&all);
        let has = |s: &str| text.contains(s);
        println!(
            "exit code = {code}, wall = {:?}, bytes = {}",
            t0.elapsed(),
            all.len()
        );
        println!(
            "OSC 7   透传: {}",
            has("\x1b]7;file://host/D:/git/%E4%B8%AD%E6%96%87")
        );
        println!("OSC 9;9 透传: {}", has("\x1b]9;9;\"D:\\资料\""));
        println!("OSC 8   透传: {}", has("\x1b]8;;https://example.com"));
        // 命令回显里也有这两串，出现 ≥2 次才算真实输出里有
        println!(
            "中文(Write-Host): {}",
            text.matches("中文输出✓").count() >= 2
        );
        println!(
            "中文(原生 cmd):   {}",
            text.matches("原生程序中文").count() >= 2
        );
        println!("line 20000: {}", has("line 20000"));
        // rfind：命令回显里也有 "ELAPSED="，要的是最后那行真实输出
        if let Some(i) = text.rfind("ELAPSED=") {
            println!("{}", text[i..].lines().next().unwrap_or(""));
        }
        // 输出里所有真实的 OSC（ESC ]）序列，看 ConPTY 改写成了什么样
        for (i, _) in text.match_indices("\x1b]") {
            let seq: String = text[i..].chars().take(60).collect();
            let end = seq
                .find("\x1b\\")
                .map(|j| j + 2)
                .or_else(|| seq.find('\x07').map(|j| j + 1));
            println!("OSC: {:?}", &seq[..end.unwrap_or(seq.len())]);
        }
        assert_eq!(code, 7);
    }

    #[cfg(windows)]
    fn read_loop_collect(reader: &mut Box<dyn Read + Send>, tx: mpsc::Sender<Vec<u8>>) {
        let mut all = Vec::new();
        let _ = reader.read_to_end(&mut all);
        let _ = tx.send(all);
    }
}
