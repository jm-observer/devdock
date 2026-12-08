//! 按目录的 PowerShell 历史。归属：history 子任务。契约见 docs/design.md §history。
//!
//! 数据源：`shell/devdock-hook.ps1` 追加写的 JSONL（`history_file()`）。

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use tauri::Manager;

use crate::model::{HistoryEntry, HistoryItem};

/// 测试 / 调试时覆盖 JSONL 位置；hook 脚本认同一个变量。
const HISTORY_FILE_ENV: &str = "DEVDOCK_HISTORY_FILE";
const HOOK_NAME: &str = "devdock-hook.ps1";
const HOOK_BYTES: &[u8] = include_bytes!("../../shell/devdock-hook.ps1");
const DEFAULT_LIMIT: usize = 200;

/// JSONL 位置：`%LOCALAPPDATA%\devdock\history.jsonl`。hook 脚本与此处必须一致。
pub fn history_file() -> PathBuf {
    if let Some(p) = std::env::var_os(HISTORY_FILE_ENV).filter(|v| !v.is_empty()) {
        return PathBuf::from(p);
    }
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("devdock")
        .join("history.jsonl")
}

/// 开发态的 hook 脚本路径：仓库里的 `shell/devdock-hook.ps1`（编译期固化）。
/// 不需要 AppHandle，测试与 `cargo tauri dev` 直接可用。
pub fn hook_script_path_dev() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("shell")
        .join("devdock-hook.ps1")
}

/// hook 脚本路径（terminal 起 pwsh 时 dot-source 它）。
/// 优先 Tauri resource 目录（打包后 `tauri.conf.json` 的 `bundle.resources` 带上的
/// `shell/devdock-hook.ps1`），文件不存在则回退开发态路径。
pub fn hook_script_path<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> PathBuf {
    if let Ok(dir) = app.path().resource_dir() {
        let p = strip_verbatim(&dir.join("shell").join("devdock-hook.ps1"));
        if p.is_file() {
            return p;
        }
    }
    hook_script_path_dev()
}

/// 去掉 `\\?\` 前缀（PowerShell dot-source 与界面展示都不需要它）。
fn strip_verbatim(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        p.to_path_buf()
    }
}

/// 比较用的路径键：去 `\\?\`、`/`→`\`、去尾部分隔符、整体小写（Windows 路径大小写不敏感）。
/// `D:\` → `d:`，于是 `d:` + `\` 仍能作为子目录前缀。
fn path_key(p: &str) -> String {
    let s = strip_verbatim(Path::new(p.trim()))
        .to_string_lossy()
        .replace('/', "\\");
    s.trim_end_matches('\\').to_lowercase()
}

/// `cwd` 是否等于 `root` 或在其之下（分隔符边界：`D:\git\tool` 不匹配 `D:\git\toolkit`）。
fn is_under(cwd_key: &str, root_key: &str) -> bool {
    if root_key.is_empty() {
        return false;
    }
    cwd_key == root_key
        || (cwd_key.len() > root_key.len()
            && cwd_key.starts_with(root_key)
            && cwd_key.as_bytes()[root_key.len()] == b'\\')
}

/// 解析 JSONL：坏行（非 UTF-8 / 非 JSON / 缺字段 / 写了一半的末行）跳过。
fn parse_jsonl(bytes: &[u8]) -> Vec<HistoryEntry> {
    parse_lines(bytes)
}

fn parse_lines<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Vec<T> {
    bytes
        .split(|&b| b == b'\n')
        .filter_map(|raw| {
            let line = std::str::from_utf8(raw).ok()?;
            let line = line.trim_start_matches('\u{feff}').trim();
            if line.is_empty() {
                return None;
            }
            serde_json::from_str(line).ok()
        })
        .collect()
}

fn read_recorded(file: &Path) -> Result<Vec<HistoryEntry>> {
    match std::fs::read(file) {
        Ok(bytes) => Ok(parse_jsonl(&bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(e).with_context(|| format!("读取历史文件 {} 失败", file.display())),
    }
}

fn read_all(file: &Path) -> Result<Vec<HistoryEntry>> {
    let mut entries = read_recorded(file)?;
    match std::fs::read(deletions_file(file)) {
        Ok(bytes) => {
            let deletions: Vec<HistoryDeletion> = parse_lines(&bytes);
            entries.retain(|entry| !deletions.iter().any(|deletion| deletion.matches(entry)));
            Ok(entries)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(entries),
        Err(e) => Err(e).context("读取历史删除记录失败"),
    }
}

fn deletions_file(file: &Path) -> PathBuf {
    file.with_extension("deleted.jsonl")
}

fn belongs_to_project(entry: &HistoryEntry, key: &str) -> bool {
    entry.project_path.as_deref().map(path_key).map_or_else(
        || is_under(&path_key(&entry.cwd), key),
        |owner| owner == key,
    )
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum HistoryDeletion {
    Project {
        project_path: String,
        cmd: String,
        through: i64,
    },
    Run {
        cwd: String,
        cmd: String,
        ts: i64,
        run_id: Option<String>,
    },
}

impl HistoryDeletion {
    fn matches(&self, entry: &HistoryEntry) -> bool {
        match self {
            Self::Project {
                project_path,
                cmd,
                through,
            } => {
                entry.ts <= *through
                    && entry.cmd == *cmd
                    && belongs_to_project(entry, &path_key(project_path))
            }
            Self::Run {
                run_id: Some(id), ..
            } => entry.run_id.as_ref() == Some(id),
            Self::Run {
                cwd,
                cmd,
                ts,
                run_id: None,
            } => {
                entry.run_id.is_none() && entry.ts == *ts && entry.cwd == *cwd && entry.cmd == *cmd
            }
        }
    }
}

fn append_deletion(history: &Path, deletion: &HistoryDeletion) -> Result<()> {
    // 与 hook 的历史追加各写各的文件，删除时无需重写正在使用的 history.jsonl。
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = deletions_file(history);
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        std::fs::create_dir_all(parent)?;
    }
    let mut line = serde_json::to_vec(deletion)?;
    line.push(b'\n');
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?
        .write_all(&line)?;
    Ok(())
}

#[tauri::command]
pub async fn history_delete(deletion: HistoryDeletion) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || append_deletion(&history_file(), &deletion))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("{e:#}"))
}

fn filter_under(mut all: Vec<HistoryEntry>, root: &Path) -> Vec<HistoryEntry> {
    let root_key = path_key(&root.to_string_lossy());
    all.retain(|e| is_under(&path_key(&e.cwd), &root_key));
    all.sort_by_key(|e| e.ts); // 稳定排序：同 ts 保持文件顺序
    all
}

fn entries_under_file(file: &Path, root: &Path) -> Vec<HistoryEntry> {
    filter_under(read_recorded(file).unwrap_or_default(), root)
}

/// `root` 及其子目录下执行过的全部原始记录，按 ts 升序。供 tasks 统计 `cargo make` 执行时间。
pub fn entries_under(root: &Path) -> Vec<HistoryEntry> {
    entries_under_file(&history_file(), root)
}

/// 按命令文本合并（精确匹配），取次数、最大 ts 及那次的 cwd；按 last_run 倒序截断。
fn merge(entries: &[HistoryEntry], limit: usize) -> Vec<HistoryItem> {
    let mut map: HashMap<&str, HistoryItem> = HashMap::new();
    for e in entries {
        let item = map.entry(e.cmd.as_str()).or_insert_with(|| HistoryItem {
            run_id: None,
            cmd: e.cmd.clone(),
            last_run: e.ts,
            count: 0,
            last_cwd: e.cwd.clone(),
        });
        item.count += 1;
        if e.ts >= item.last_run {
            item.run_id.clone_from(&e.run_id);
            item.last_run = e.ts;
            item.last_cwd = e.cwd.clone();
        }
    }
    let mut items: Vec<HistoryItem> = map.into_values().collect();
    items.sort_by(|a, b| b.last_run.cmp(&a.last_run).then_with(|| a.cmd.cmp(&b.cmd)));
    items.truncate(limit);
    items
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentRun {
    project_path: String,
    #[serde(flatten)]
    item: HistoryItem,
}

#[tauri::command]
pub async fn history_recent(project_paths: Vec<String>) -> Result<Vec<RecentRun>, String> {
    tauri::async_runtime::spawn_blocking(move || -> Result<Vec<RecentRun>> {
        let mut roots: Vec<_> = project_paths
            .into_iter()
            .map(|path| (path_key(&path), path))
            .collect();
        roots.sort_by_key(|(key, _)| std::cmp::Reverse(key.len()));
        let mut entries = read_all(&history_file())?;
        entries.sort_by_key(|entry| entry.ts);
        Ok(entries
            .into_iter()
            .rev()
            .filter_map(|entry| {
                let cwd = path_key(&entry.cwd);
                let owner = entry.project_path.as_deref().map(path_key);
                let (_, project_path) =
                    roots
                        .iter()
                        .find(|(key, _)| owner.as_ref() == Some(key))
                        .or_else(|| roots.iter().find(|(key, _)| is_under(&cwd, key)))?;
                Some(RecentRun {
                    project_path: project_path.clone(),
                    item: HistoryItem {
                        cmd: entry.cmd,
                        last_run: entry.ts,
                        count: 1,
                        last_cwd: entry.cwd,
                        run_id: entry.run_id,
                    },
                })
            })
            .take(DEFAULT_LIMIT)
            .collect())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("{e:#}"))
}

pub fn log_dir() -> PathBuf {
    history_file().with_file_name("logs")
}

pub fn log_path(dir: &Path, id: &str) -> Option<PathBuf> {
    (id.len() == 32 && id.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then(|| dir.join(format!("{id}.log")))
}

#[derive(serde::Serialize)]
pub struct HistoryOutput {
    path: String,
    text: String,
}

#[tauri::command]
pub async fn history_output(id: String) -> Result<Option<HistoryOutput>, String> {
    use std::io::Read;
    tauri::async_runtime::spawn_blocking(move || -> Result<Option<HistoryOutput>> {
        let Some(path) = log_path(&log_dir(), &id) else {
            return Ok(None);
        };
        let file = match std::fs::File::open(&path) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let mut bytes = Vec::new();
        file.take(4 * 1024 * 1024).read_to_end(&mut bytes)?;
        Ok(Some(HistoryOutput {
            path: path.to_string_lossy().into_owned(),
            text: String::from_utf8_lossy(&bytes).into_owned(),
        }))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("{e:#}"))
}

/// 面板用：同一命令合并，按 last_run 倒序，最多 `limit` 条。
#[tauri::command]
pub async fn history_list(
    project_path: String,
    limit: Option<usize>,
) -> Result<Vec<HistoryItem>, String> {
    tauri::async_runtime::spawn_blocking(move || -> Result<Vec<HistoryItem>> {
        let key = path_key(&project_path);
        let mut entries = read_all(&history_file())?;
        entries.retain(|entry| belongs_to_project(entry, &key));
        Ok(merge(&entries, limit.unwrap_or(DEFAULT_LIMIT)))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("{e:#}"))
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HookStatus {
    /// 用户 $PROFILE 里是否已 dot-source hook（决定 Windows Terminal 等外部终端是否也会记录）
    pub installed_in_profile: bool,
    pub history_file: String,
    pub hook_script: String,
}

// ---------- $PROFILE ----------

/// 读文本文件，识别 UTF-16LE / UTF-8 BOM；返回 (文本, 是否 UTF-16LE)。
fn read_text(path: &Path) -> Result<Option<(String, bool)>> {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("读取 {} 失败", path.display())),
    };
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = rest
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return Ok(Some((String::from_utf16_lossy(&units), true)));
    }
    let rest = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    Ok(Some((String::from_utf8_lossy(rest).into_owned(), false)))
}

fn profile_hook_paths(profile: &Path) -> Result<Vec<PathBuf>> {
    let Some((text, _)) = read_text(profile)? else {
        return Ok(Vec::new());
    };
    Ok(text
        .lines()
        .filter_map(|line| {
            let literal = line.trim().strip_prefix(". ")?.trim_start();
            let path = PathBuf::from(
                literal
                    .strip_prefix('\'')?
                    .strip_suffix('\'')?
                    .replace("''", "'"),
            );
            let name = path.file_name()?.to_str()?;
            (path.is_absolute() && name.eq_ignore_ascii_case(HOOK_NAME)).then_some(path)
        })
        .collect())
}

/// 包括旧版本写入的 debug、release 和安装目录，只认仍存在的脚本。
fn installed_profile_hook(profile: &Path) -> Result<Option<PathBuf>> {
    Ok(profile_hook_paths(profile)?
        .into_iter()
        .find(|path| path.is_file()))
}

fn profile_has_hook(profile: &Path, hook: &Path) -> Result<bool> {
    let expected = path_key(&hook.to_string_lossy());
    Ok(profile_hook_paths(profile)?
        .iter()
        .any(|path| path_key(&path.to_string_lossy()) == expected || path.is_file()))
}

fn dot_source_line(hook: &Path) -> String {
    let p = hook.to_string_lossy().replace('\'', "''");
    format!(". '{p}'")
}

/// 往 profile 追加 dot-source 行；已存在返回 Ok(false) 不动文件，追加了返回 Ok(true)。
/// 新建文件写 UTF-8 BOM（Windows PowerShell 5.1 也能正确读中文路径）；已有 UTF-16LE 文件按 UTF-16LE 追加。
fn install_into_profile(profile: &Path, hook: &Path) -> Result<bool> {
    if profile_has_hook(profile, hook)? {
        return Ok(false);
    }
    let existing = read_text(profile)?;
    let mut block = String::new();
    if let Some((text, _)) = &existing {
        if !text.is_empty() && !text.ends_with('\n') {
            block.push_str("\r\n");
        }
    }
    block
        .push_str("\r\n# devdock：按目录记录 PowerShell 历史（devdock 界面「安装 hook」添加）\r\n");
    block.push_str(&dot_source_line(hook));
    block.push_str("\r\n");

    if let Some(dir) = profile.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("创建目录 {} 失败", dir.display()))?;
    }
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(profile)
        .with_context(|| format!("打开 {} 失败", profile.display()))?;
    let bytes: Vec<u8> = match &existing {
        Some((_, true)) => block.encode_utf16().flat_map(|u| u.to_le_bytes()).collect(),
        Some((_, false)) => block.into_bytes(),
        None => {
            let mut b = vec![0xEF, 0xBB, 0xBF];
            b.extend_from_slice(block.trim_start().as_bytes());
            b
        }
    };
    f.write_all(&bytes)
        .with_context(|| format!("写入 {} 失败", profile.display()))?;
    Ok(true)
}

/// CurrentUserCurrentHost 的 $PROFILE：`pwsh -NoProfile -Command $PROFILE`（没有 pwsh 则 powershell.exe）。
fn profile_path() -> Result<PathBuf> {
    let script = "[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false); $PROFILE";
    let mut last_err = None;
    for exe in ["pwsh.exe", "powershell.exe"] {
        let mut cmd = std::process::Command::new(exe);
        cmd.args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            script,
        ]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        match cmd.output() {
            Ok(out) if out.status.success() => {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !s.is_empty() {
                    return Ok(PathBuf::from(s));
                }
                last_err = Some(anyhow::anyhow!("{exe} 返回了空的 $PROFILE"));
            }
            Ok(out) => {
                last_err = Some(anyhow::anyhow!(
                    "{exe} 退出码 {:?}：{}",
                    out.status.code(),
                    String::from_utf8_lossy(&out.stderr).trim()
                ))
            }
            Err(e) => last_err = Some(anyhow::Error::new(e).context(format!("启动 {exe} 失败"))),
        }
    }
    Err(last_err.unwrap_or_else(|| anyhow::anyhow!("取不到 $PROFILE")))
}

fn profile_hook_path() -> Result<PathBuf> {
    Ok(dirs::data_local_dir()
        .context("找不到 %LOCALAPPDATA%")?
        .join("devdock")
        .join("shell")
        .join(HOOK_NAME))
}

fn hook_status(profile: &Path, hook: &Path) -> Result<HookStatus> {
    let installed = installed_profile_hook(profile)?;
    Ok(HookStatus {
        installed_in_profile: installed.is_some(),
        history_file: history_file().display().to_string(),
        hook_script: installed.as_deref().unwrap_or(hook).display().to_string(),
    })
}

fn install_profile_hook(profile: &Path, hook: &Path) -> Result<HookStatus> {
    if installed_profile_hook(profile)?.is_none() {
        let dir = hook.parent().context("找不到 hook 目录")?;
        std::fs::create_dir_all(dir).with_context(|| format!("创建目录 {} 失败", dir.display()))?;
        std::fs::write(hook, HOOK_BYTES)
            .with_context(|| format!("写入 {} 失败", hook.display()))?;
        install_into_profile(profile, hook)?;
    }
    hook_status(profile, hook)
}

#[tauri::command]
pub async fn history_hook_status() -> Result<HookStatus, String> {
    tauri::async_runtime::spawn_blocking(|| hook_status(&profile_path()?, &profile_hook_path()?))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("{e:#}"))
}

/// 只由用户在界面上点按钮触发：往 $PROFILE 追加一行 dot-source。
#[tauri::command]
pub async fn history_install_hook() -> Result<HookStatus, String> {
    tauri::async_runtime::spawn_blocking(|| {
        install_profile_hook(&profile_path()?, &profile_hook_path()?)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("{e:#}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_deletions_preserve_other_projects_and_later_runs() {
        let temp = tempfile::tempdir().unwrap();
        let history = temp.path().join("history.jsonl");
        let records = [
            e(1, r"D:\a", "git status"),
            e(2, r"D:\a\src", "git status"),
            e(3, r"D:\a", "git status"),
            e(1, r"D:\b", "git status"),
            e(4, r"D:\b", "git status"),
        ];
        std::fs::write(&history, jsonl(&records)).unwrap();
        std::fs::write(history.with_extension("deleted.jsonl"), format!("{}\n{}\n",
            serde_json::json!({"kind":"project","projectPath":r"D:\a","cmd":"git status","through":2}),
            serde_json::json!({"kind":"run","cwd":r"D:\b","cmd":"git status","ts":4,"runId":null}),
        )).unwrap();
        let remaining: Vec<_> = read_all(&history)
            .unwrap()
            .into_iter()
            .map(|entry| entry.ts)
            .collect();
        assert_eq!(remaining, vec![3, 1]);
    }

    fn e(ts: i64, cwd: &str, cmd: &str) -> HistoryEntry {
        HistoryEntry {
            run_id: None,
            project_path: None,
            ts,
            cwd: cwd.into(),
            cmd: cmd.into(),
        }
    }

    fn jsonl(entries: &[HistoryEntry]) -> String {
        entries
            .iter()
            .map(|x| serde_json::to_string(x).unwrap() + "\n")
            .collect()
    }

    #[test]
    fn prefix_needs_separator_boundary() {
        let root = path_key(r"D:\git\tool");
        assert!(is_under(&path_key(r"D:\git\tool"), &root));
        assert!(is_under(&path_key(r"D:\git\tool\src"), &root));
        assert!(!is_under(&path_key(r"D:\git\toolkit"), &root));
        assert!(!is_under(&path_key(r"D:\git\toolkit\src"), &root));
        assert!(!is_under(&path_key(r"D:\git"), &root));
    }

    #[test]
    fn prefix_is_case_and_slash_insensitive() {
        let root = path_key(r"D:\Git\Toolkit\");
        assert!(is_under(&path_key(r"d:\git\toolkit"), &root));
        assert!(is_under(&path_key("D:/GIT/toolkit/crates"), &root));
        assert!(is_under(&path_key(r"\\?\D:\git\TOOLKIT\x"), &root));
        assert!(is_under(&path_key(r"D:\git\toolkit\中文目录"), &root));
    }

    #[test]
    fn drive_root_matches_everything_on_drive() {
        let root = path_key(r"D:\");
        assert!(is_under(&path_key(r"D:\"), &root));
        assert!(is_under(&path_key(r"d:\git"), &root));
        assert!(!is_under(&path_key(r"E:\git"), &root));
        assert!(!is_under(&path_key(r"DD:\git"), &root));
    }

    #[test]
    fn bad_lines_are_skipped() {
        let good = jsonl(&[e(1, r"D:\a", "ls"), e(2, r"D:\a", "pwd")]);
        let mut bytes = Vec::new();
        bytes.extend_from_slice("\u{feff}".as_bytes());
        bytes.extend_from_slice(good.lines().next().unwrap().as_bytes());
        bytes.extend_from_slice(b"\r\nnot json\n{\"ts\":3}\n\n");
        bytes.extend_from_slice(&[0xFF, 0xFE, b'\n']); // 非 UTF-8
        bytes.extend_from_slice(b"{\"ts\":\"x\",\"cwd\":\"D:\\\\a\",\"cmd\":\"bad ts\"}\n");
        bytes.extend_from_slice(good.lines().nth(1).unwrap().as_bytes());
        bytes.extend_from_slice(b"\n{\"ts\":9,\"cwd\":\"D:\\\\a\",\"cm"); // 写了一半的末行
        let parsed = parse_jsonl(&bytes);
        let cmds: Vec<_> = parsed.iter().map(|x| x.cmd.as_str()).collect();
        assert_eq!(cmds, ["ls", "pwd"]);
    }

    #[test]
    fn multiline_command_roundtrips() {
        // 与 hook 里 ConvertTo-Json -Compress 的输出形态一致：换行转义成 \n
        let line =
            r#"{"ts":5,"cwd":"D:\\git\\中文 目录","cmd":"foreach ($i in 1..2) {\n  \"x $i\"\n}"}"#;
        let parsed = parse_jsonl(format!("{line}\n").as_bytes());
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].cmd, "foreach ($i in 1..2) {\n  \"x $i\"\n}");
        assert_eq!(parsed[0].cwd, r"D:\git\中文 目录");
    }

    #[test]
    fn merge_counts_and_takes_latest_cwd() {
        let entries = vec![
            e(10, r"D:\p", "cargo build"),
            e(20, r"D:\p\sub", "git status"),
            e(30, r"D:\p\sub", "cargo build"),
            e(25, r"D:\p", "cargo build"),
            e(40, r"D:\p", "ls"),
        ];
        let items = merge(&entries, 10);
        let summary: Vec<_> = items
            .iter()
            .map(|i| (i.cmd.as_str(), i.count, i.last_run, i.last_cwd.as_str()))
            .collect();
        assert_eq!(
            summary,
            [
                ("ls", 1, 40, r"D:\p"),
                ("cargo build", 3, 30, r"D:\p\sub"),
                ("git status", 1, 20, r"D:\p\sub"),
            ]
        );
        assert_eq!(merge(&entries, 2).len(), 2);
    }

    #[test]
    fn entries_under_filters_and_sorts() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("history.jsonl");
        std::fs::write(
            &file,
            jsonl(&[
                e(30, r"D:\git\toolkit\crates", "cargo test"),
                e(10, r"d:\git\TOOLKIT", "cargo make build"),
                e(20, r"D:\git\toolkit-other", "nope"),
                e(5, r"D:\git\tool", "nope2"),
            ]),
        )
        .unwrap();
        let got = entries_under_file(&file, Path::new(r"D:\git\toolkit"));
        let cmds: Vec<_> = got.iter().map(|x| x.cmd.as_str()).collect();
        assert_eq!(cmds, ["cargo make build", "cargo test"]);
        // 文件不存在 → 空
        assert!(
            entries_under_file(&dir.path().join("missing.jsonl"), Path::new(r"D:\")).is_empty()
        );
    }

    #[test]
    fn install_is_idempotent_and_preserves_content() {
        let dir = tempfile::tempdir().unwrap();
        let profile = dir
            .path()
            .join("sub")
            .join("Microsoft.PowerShell_profile.ps1");
        let hook = PathBuf::from(r"D:\git\it's 中文\shell\devdock-hook.ps1");

        // 新建：带 BOM，含 dot-source 行（单引号转义）
        assert!(!profile_has_hook(&profile, &hook).unwrap());
        assert!(install_into_profile(&profile, &hook).unwrap());
        let bytes = std::fs::read(&profile).unwrap();
        assert!(bytes.starts_with(&[0xEF, 0xBB, 0xBF]));
        let text = String::from_utf8(bytes[3..].to_vec()).unwrap();
        assert!(text.contains(r". 'D:\git\it''s 中文\shell\devdock-hook.ps1'"));
        assert!(profile_has_hook(&profile, &hook).unwrap());

        // 再装一次：不变
        assert!(!install_into_profile(&profile, &hook).unwrap());
        assert_eq!(std::fs::read(&profile).unwrap(), bytes);
    }

    #[test]
    fn profile_recognizes_a_working_hook_from_another_build() {
        let dir = tempfile::tempdir().unwrap();
        let profile = dir.path().join("profile.ps1");
        let debug_hook = dir.path().join("debug's build").join("devdock-hook.ps1");
        let release_hook = dir.path().join("release").join("devdock-hook.ps1");
        std::fs::create_dir(debug_hook.parent().unwrap()).unwrap();
        std::fs::write(&debug_hook, "# hook").unwrap();
        install_into_profile(&profile, &debug_hook).unwrap();

        assert!(
            profile_has_hook(&profile, &release_hook).unwrap(),
            "release should recognize the working debug hook"
        );
        let status = hook_status(&profile, &release_hook).unwrap();
        assert!(status.installed_in_profile);
        assert_eq!(status.hook_script, debug_hook.display().to_string());
        std::fs::remove_file(&debug_hook).unwrap();
        assert!(!profile_has_hook(&profile, &release_hook).unwrap());
        assert!(
            !hook_status(&profile, &release_hook)
                .unwrap()
                .installed_in_profile
        );
    }

    #[test]
    fn profile_install_restores_a_missing_shared_hook_without_appending_twice() {
        let dir = tempfile::tempdir().unwrap();
        let profile = dir.path().join("profile.ps1");
        let hook = dir.path().join("shared").join(HOOK_NAME);
        assert!(
            install_profile_hook(&profile, &hook)
                .unwrap()
                .installed_in_profile
        );
        let original = std::fs::read(&profile).unwrap();
        std::fs::remove_file(&hook).unwrap();
        assert!(
            install_profile_hook(&profile, &hook)
                .unwrap()
                .installed_in_profile
        );
        assert_eq!(std::fs::read(&profile).unwrap(), original);
        assert_eq!(std::fs::read(&hook).unwrap(), HOOK_BYTES);
    }

    #[test]
    fn install_appends_to_existing_profile() {
        let dir = tempfile::tempdir().unwrap();
        let profile = dir.path().join("p.ps1");
        let hook = PathBuf::from(r"C:\Program Files\devdock\shell\devdock-hook.ps1");
        std::fs::write(&profile, "Set-Alias g git").unwrap(); // 末尾无换行
        assert!(install_into_profile(&profile, &hook).unwrap());
        let text = std::fs::read_to_string(&profile).unwrap();
        assert!(text.starts_with("Set-Alias g git\r\n"));
        assert!(text
            .trim_end()
            .ends_with(r". 'C:\Program Files\devdock\shell\devdock-hook.ps1'"));

        // 大小写 / 斜杠不同也算已安装
        let hook2 = PathBuf::from("c:/program files/DEVDOCK/shell/devdock-hook.ps1");
        assert!(profile_has_hook(&profile, &hook2).unwrap());
        assert!(!install_into_profile(&profile, &hook2).unwrap());
    }

    /// 真机端到端：经 ConPTY 起交互式 `pwsh -NoProfile`，dot-source hook 两次后敲几条命令，
    /// 核对 JSONL 与 PTY 原始输出里的 OSC 7 / 9;9。需要 pwsh，较慢，手动跑：
    /// `cargo test hook_e2e -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn hook_e2e_in_real_pwsh() {
        use portable_pty::{native_pty_system, CommandBuilder, PtySize};
        use std::io::Read;
        use std::sync::{Arc, Mutex};
        use std::time::{Duration, Instant};

        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("history.jsonl");
        let zh = dir.path().join("中文 目录");
        std::fs::create_dir(&zh).unwrap();

        let pair = native_pty_system()
            .openpty(PtySize {
                rows: 40,
                cols: 160,
                pixel_width: 0,
                pixel_height: 0,
            })
            .unwrap();
        let mut cmd = CommandBuilder::new("pwsh.exe");
        cmd.args(["-NoLogo", "-NoProfile"]);
        cmd.cwd(dir.path());
        cmd.env(HISTORY_FILE_ENV, &file);
        let mut child = pair.slave.spawn_command(cmd).unwrap();
        drop(pair.slave);

        let out = Arc::new(Mutex::new(Vec::<u8>::new()));
        let mut reader = pair.master.try_clone_reader().unwrap();
        let sink = out.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 {
                    break;
                }
                sink.lock().unwrap().extend_from_slice(&buf[..n]);
            }
        });
        let mut w = pair.master.take_writer().unwrap();
        // 等输出里出现第 n 个提示符（"> "）再敲下一行
        // ConPTY 启动时发 ESC[6n 查光标位置并阻塞到收到应答（真终端由 xterm.js 应答）
        let mut dsr_answered = 0usize;
        let mut wait_prompts = |w: &mut Box<dyn std::io::Write + Send>, n: usize| {
            let t = Instant::now();
            while t.elapsed() < Duration::from_secs(20) {
                let s = String::from_utf8_lossy(&out.lock().unwrap()).into_owned();
                let dsr = s.matches("\u{1b}[6n").count();
                while dsr_answered < dsr {
                    w.write_all(b"\x1b[1;1R").unwrap();
                    w.flush().unwrap();
                    dsr_answered += 1;
                }
                if s.matches("> ").count() >= n {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            let s = String::from_utf8_lossy(&out.lock().unwrap()).into_owned();
            panic!("等不到第 {n} 个提示符，输出：{s:?}");
        };
        let hook = hook_script_path_dev().display().to_string();
        let lines: Vec<String> = vec![
            format!(". '{hook}'"),
            format!(". '{hook}'"),
            "echo hello".into(),
            "echo hello".into(),
            "Get-Date | Out-Null".into(),
            "echo hello".into(),
            "cd '中文 目录'".into(),
            "Get-Location".into(),
            "if ($true) {\r  \"多行\"\r}".into(),
            " echo secret".into(),
            " echo secret".into(),
            r#"echo 'a"b\c'"#.into(),
        ];
        let mut prompts = 1;
        wait_prompts(&mut w, prompts);
        for l in &lines {
            w.write_all(l.as_bytes()).unwrap();
            w.write_all(b"\r").unwrap();
            w.flush().unwrap();
            prompts += 1;
            std::thread::sleep(Duration::from_millis(300));
            wait_prompts(&mut w, prompts);
        }
        std::thread::sleep(Duration::from_millis(300));
        w.write_all(b"exit\r").unwrap();
        w.flush().unwrap();
        let _ = child.wait();

        let jsonl = std::fs::read_to_string(&file).unwrap();
        println!("===== history.jsonl =====\n{jsonl}");
        let raw = String::from_utf8_lossy(&out.lock().unwrap()).into_owned();
        let oscs: Vec<String> = raw
            .split('\u{1b}')
            .filter(|s| s.starts_with("]7;") || s.starts_with("]9;9;"))
            .map(|s| format!("ESC{s}ESC\\"))
            .collect();
        println!("===== PTY 原始输出里的 OSC（ESC 已转义） =====");
        for o in &oscs {
            println!("{o}");
        }

        let entries = parse_jsonl(jsonl.as_bytes());
        let cmds: Vec<_> = entries.iter().map(|e| e.cmd.as_str()).collect();
        // 连续两次 + 隔一条再一次 = 3：既不因重复挂钩多记，也不因 PSReadLine 去重少记
        assert_eq!(cmds.iter().filter(|c| **c == "echo hello").count(), 3);
        assert!(!jsonl.contains("secret"), "空格开头的命令不该记");
        assert!(
            cmds.contains(&"if ($true) {\n  \"多行\"\n}"),
            "多行命令应原样还原"
        );
        assert!(cmds.contains(&r#"echo 'a"b\c'"#));
        let gl = entries.iter().find(|e| e.cmd == "Get-Location").unwrap();
        assert!(gl.cwd.ends_with("中文 目录"), "cwd = {}", gl.cwd);
        let cd = entries.iter().find(|e| e.cmd.starts_with("cd ")).unwrap();
        assert_eq!(
            path_key(&cd.cwd),
            path_key(&dir.path().to_string_lossy()),
            "cd 记录的是执行前的目录"
        );
        assert!(oscs.iter().any(|o| o.starts_with("ESC]7;file://")
            && o.contains("/%E4%B8%AD%E6%96%87%20%E7%9B%AE%E5%BD%95")));
        assert!(oscs
            .iter()
            .any(|o| o.starts_with("ESC]9;9;\"") && o.contains("中文 目录\"")));
    }

    #[cfg(windows)]
    #[test]
    fn hook_skips_append_when_mutex_times_out() {
        let dir = tempfile::tempdir().unwrap();
        let history = dir.path().join("history.jsonl");
        let output = std::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                r#"$ErrorActionPreference = 'Stop'
                . $env:DEVDOCK_TEST_HOOK
                $mutex = [PSCustomObject]@{}
                $mutex | Add-Member ScriptMethod WaitOne { param($timeout) $false }
                $mutex | Add-Member ScriptMethod ReleaseMutex { throw 'mutex not acquired' }
                $global:__devdockHook.Mutex = $mutex
                __devdock_AppendLine 'must not be written without the lock'"#,
            ])
            .env("DEVDOCK_TEST_HOOK", hook_script_path_dev())
            .env(HISTORY_FILE_ENV, &history)
            .output()
            .unwrap();
        assert!(output.status.success(), "{:?}", output);
        assert!(
            !history.exists(),
            "hook appended without acquiring the mutex"
        );
    }

    #[test]
    fn install_respects_utf16_profile() {
        let dir = tempfile::tempdir().unwrap();
        let profile = dir.path().join("p.ps1");
        let hook = PathBuf::from(r"D:\x\devdock-hook.ps1");
        let mut bytes = vec![0xFF, 0xFE];
        bytes.extend(
            "Set-Alias g git\r\n"
                .encode_utf16()
                .flat_map(|u| u.to_le_bytes()),
        );
        std::fs::write(&profile, &bytes).unwrap();
        assert!(install_into_profile(&profile, &hook).unwrap());
        let (text, utf16) = read_text(&profile).unwrap().unwrap();
        assert!(utf16);
        assert!(text.starts_with("Set-Alias g git\r\n"));
        assert!(text.contains(r". 'D:\x\devdock-hook.ps1'"));
        assert!(profile_has_hook(&profile, &hook).unwrap());
    }
}
