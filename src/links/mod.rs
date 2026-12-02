//! 终端输出里的路径识别 / 打开。归属：links 子任务。契约见 docs/design.md §links。
//!
//! 前端只做「宽进」的正则提取，这里负责：剥掉 `:行:列` / `(行,列)` 后缀 → 相对路径按 cwd 拼接
//! → 存在性校验 → 按扩展名定 kind。打开 / 定位交给 VS Code 与资源管理器。

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::{bail, Context, Result};
use regex::Regex;

use crate::model::{LinkKind, ResolvedLink};

/// 前端正则找出的候选文本（可能带 `:行:列` / `(行,列)`）按 `cwd` 解析并校验存在。
/// 返回与 `candidates` 等长，不存在的位置为 None。
#[tauri::command]
pub async fn links_resolve(
    cwd: String,
    candidates: Vec<String>,
) -> Result<Vec<Option<ResolvedLink>>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        candidates
            .iter()
            .map(|c| resolve_one(&cwd, c))
            .collect::<Vec<_>>()
    })
    .await
    .map_err(|e| e.to_string())
}

/// 用默认程序打开；源码文件带 line 时交给外部编辑器跳行。
#[tauri::command]
pub async fn links_open(path: String, line: Option<u32>, col: Option<u32>) -> Result<(), String> {
    open(&path, line, col).map_err(|e| format!("{e:#}"))
}

/// 资源管理器里打开所在目录并选中该文件（目录则直接打开）。
#[tauri::command]
pub async fn links_reveal(path: String) -> Result<(), String> {
    reveal(&path).map_err(|e| format!("{e:#}"))
}

// ---------------------------------------------------------------------------
// 解析

/// 拆出路径与行列后缀。没有后缀时 line/col 为 None。
/// 支持 `p:12`、`p:12:5`、`p(12)`、`p(12,5)`、`p(12, 5)`；盘符的 `D:` 不会被误当后缀
/// （后缀要求冒号后是数字）。
pub(crate) fn split_suffix(text: &str) -> (&str, Option<u32>, Option<u32>) {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(
            r"^(?P<p>.+?)(?::(?P<l1>\d+)(?::(?P<c1>\d+))?|\((?P<l2>\d+)(?:,\s*(?P<c2>\d+))?\))$",
        )
        .unwrap()
    });
    let text = text.trim();
    let Some(m) = re.captures(text) else {
        return (text, None, None);
    };
    let p = m.name("p").unwrap().as_str();
    // `D:12` 这种「整串只有盘符」的不算后缀（实际上是盘符相对路径，终端里不会这么输出）
    if p.len() == 1 && p.as_bytes()[0].is_ascii_alphabetic() {
        return (text, None, None);
    }
    let num = |n: &str| m.name(n).and_then(|x| x.as_str().parse::<u32>().ok());
    let line = num("l1").or_else(|| num("l2"));
    let col = num("c1").or_else(|| num("c2"));
    (p, line, col)
}

pub(crate) fn kind_for(path: &Path, is_dir: bool) -> LinkKind {
    if is_dir {
        return LinkKind::Dir;
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "exe" | "bat" | "cmd" | "ps1" | "com" => LinkKind::Executable,
        "md" | "markdown" => LinkKind::Markdown,
        _ => LinkKind::File,
    }
}

/// `\\?\D:\x` → `D:\x`，`\\?\UNC\srv\share` → `\\srv\share`；其余原样。盘符统一大写。
pub(crate) fn display_path(p: &Path) -> String {
    let s = p.to_string_lossy();
    let s = if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        s.into_owned()
    };
    let mut s = s.replace('/', "\\");
    let b = s.as_bytes();
    if b.len() >= 2 && b[1] == b':' && b[0].is_ascii_lowercase() {
        s.replace_range(0..1, &(b[0] as char).to_ascii_uppercase().to_string());
    }
    // 去掉尾部分隔符（盘符根 `D:\` 除外）
    while s.len() > 3 && s.ends_with('\\') {
        s.pop();
    }
    s
}

fn locate(cwd: &str, raw: &str) -> Option<PathBuf> {
    if raw.is_empty() {
        return None;
    }
    let p = Path::new(raw);
    let full = if p.is_absolute() || raw.starts_with('\\') || raw.starts_with('/') {
        // `\foo` 在 Windows 上是「当前盘根下」，is_absolute 为 false；按 cwd 的盘符补齐
        if p.is_absolute() {
            p.to_path_buf()
        } else if cwd.is_empty() {
            return None;
        } else {
            let root: PathBuf = Path::new(cwd).components().take(1).collect();
            root.join(p)
        }
    } else {
        if cwd.is_empty() {
            return None;
        }
        Path::new(cwd).join(p)
    };
    std::fs::metadata(&full).ok()?;
    Some(std::fs::canonicalize(&full).unwrap_or(full))
}

pub(crate) fn resolve_one(cwd: &str, text: &str) -> Option<ResolvedLink> {
    let (raw, line, col) = split_suffix(text);
    let (full, line, col) = match locate(cwd, raw) {
        Some(f) => (f, line, col),
        // 文件名本身就长得像后缀（`a(1).txt` 不会到这，但 `x(2)` 这种会）：整串再试一次
        None if line.is_some() => (locate(cwd, text.trim())?, None, None),
        None => return None,
    };
    let is_dir = full.is_dir();
    Some(ResolvedLink {
        path: display_path(&full),
        kind: kind_for(&full, is_dir),
        // 目录带行号没有意义
        line: if is_dir { None } else { line },
        col: if is_dir { None } else { col },
    })
}

// ---------------------------------------------------------------------------
// 打开 / 定位

/// 带行号时交给 VS Code 的文本类扩展名。不在表里的（图片、可执行、压缩包…）走默认程序。
fn is_source(path: &Path) -> bool {
    const BINARY: &[&str] = &[
        "exe", "dll", "com", "bat", "cmd", "msi", "pdb", "lib", "obj", "o", "a", "so", "rlib",
        "zip", "7z", "gz", "tar", "png", "jpg", "jpeg", "gif", "bmp", "ico", "webp", "pdf", "mp3",
        "mp4", "wav", "flac", "mkv", "docx", "xlsx", "pptx",
    ];
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    !BINARY.contains(&ext.as_str())
}

/// PATH 里找 `code.cmd`，找不到再看用户级默认安装位置。
fn find_vscode() -> Option<PathBuf> {
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let c = dir.join("code.cmd");
            if c.is_file() {
                return Some(c);
            }
        }
    }
    let local = dirs::data_local_dir()?.join(r"Programs\Microsoft VS Code\bin\code.cmd");
    local.is_file().then_some(local)
}

fn open(path: &str, line: Option<u32>, col: Option<u32>) -> Result<()> {
    let p = Path::new(path);
    if !p.exists() {
        bail!("文件不存在：{path}");
    }
    if let (Some(line), true) = (line, is_source(p)) {
        if let Some(code) = find_vscode() {
            let target = match col {
                Some(c) => format!("{path}:{line}:{c}"),
                None => format!("{path}:{line}"),
            };
            match spawn_hidden(&code, &["-g", &target]) {
                Ok(()) => return Ok(()),
                // 例如路径里有 cmd 不接受的字符，Rust 会拒绝拼 .cmd 参数——退回默认程序
                Err(e) => eprintln!("[links] code -g 失败，退回默认程序：{e:#}"),
            }
        }
    }
    open_default(path)
}

#[cfg(windows)]
fn spawn_hidden(exe: &Path, args: &[&str]) -> Result<()> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    std::process::Command::new(exe)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .with_context(|| format!("启动 {} 失败", exe.display()))?;
    Ok(())
}

/// 默认程序打开：`explorer <path>` 按文件关联打开（目录则开文件夹），不经 cmd，
/// 避免 `start` 对 `&`、`^`、`%` 的转义问题。explorer 的退出码不可信（成功也常是 1），不看。
#[cfg(windows)]
fn open_default(path: &str) -> Result<()> {
    use std::os::windows::process::CommandExt;
    std::process::Command::new("explorer.exe")
        .raw_arg(format!("\"{}\"", path.replace('/', "\\")))
        .spawn()
        .context("启动 explorer 失败")?;
    Ok(())
}

/// `explorer /select,"<path>"`：引号必须在逗号后面，所以用 raw_arg 自己拼（Windows 路径不可能含 `"`）。
#[cfg(windows)]
fn reveal(path: &str) -> Result<()> {
    use std::os::windows::process::CommandExt;
    let p = Path::new(path);
    if !p.exists() {
        bail!("路径不存在：{path}");
    }
    let path = path.replace('/', "\\");
    let arg = if p.is_dir() {
        format!("\"{path}\"")
    } else {
        format!("/select,\"{path}\"")
    };
    std::process::Command::new("explorer.exe")
        .raw_arg(arg)
        .spawn()
        .context("启动 explorer 失败")?;
    Ok(())
}

#[cfg(not(windows))]
fn spawn_hidden(exe: &Path, args: &[&str]) -> Result<()> {
    std::process::Command::new(exe)
        .args(args)
        .spawn()
        .with_context(|| format!("启动 {} 失败", exe.display()))?;
    Ok(())
}

#[cfg(not(windows))]
fn open_default(_path: &str) -> Result<()> {
    bail!("仅支持 Windows")
}

#[cfg(not(windows))]
fn reveal(_path: &str) -> Result<()> {
    bail!("仅支持 Windows")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suffix_variants() {
        assert_eq!(
            split_suffix("src/lib.rs:42:5"),
            ("src/lib.rs", Some(42), Some(5))
        );
        assert_eq!(
            split_suffix("src/lib.rs:42"),
            ("src/lib.rs", Some(42), None)
        );
        assert_eq!(
            split_suffix(r"src\a.cpp(12,5)"),
            (r"src\a.cpp", Some(12), Some(5))
        );
        assert_eq!(
            split_suffix(r"src\a.cpp(12, 5)"),
            (r"src\a.cpp", Some(12), Some(5))
        );
        assert_eq!(split_suffix("src/a.cs(7)"), ("src/a.cs", Some(7), None));
        assert_eq!(
            split_suffix(r"D:\x\a.rs:3:1"),
            (r"D:\x\a.rs", Some(3), Some(1))
        );
        assert_eq!(
            split_suffix(r"D:\x\a.ps1:3"),
            (r"D:\x\a.ps1", Some(3), None)
        );
    }

    #[test]
    fn suffix_absent_or_not_numeric() {
        assert_eq!(split_suffix(r"D:\x\a.rs"), (r"D:\x\a.rs", None, None));
        assert_eq!(split_suffix(r"D:\"), (r"D:\", None, None));
        assert_eq!(split_suffix("a.rs:x"), ("a.rs:x", None, None));
        assert_eq!(split_suffix("a(b)"), ("a(b)", None, None));
        // 只有盘符时 `D:12` 不拆
        assert_eq!(split_suffix("D:12"), ("D:12", None, None));
        assert_eq!(
            split_suffix(r"文档\会议纪要.md:3"),
            (r"文档\会议纪要.md", Some(3), None)
        );
    }

    #[test]
    fn kinds() {
        assert_eq!(kind_for(Path::new("a.exe"), false), LinkKind::Executable);
        assert_eq!(kind_for(Path::new("a.BAT"), false), LinkKind::Executable);
        assert_eq!(kind_for(Path::new("a.cmd"), false), LinkKind::Executable);
        assert_eq!(kind_for(Path::new("a.Ps1"), false), LinkKind::Executable);
        assert_eq!(kind_for(Path::new("README.md"), false), LinkKind::Markdown);
        assert_eq!(kind_for(Path::new("a.rs"), false), LinkKind::File);
        assert_eq!(kind_for(Path::new("Makefile"), false), LinkKind::File);
        assert_eq!(kind_for(Path::new("x.exe"), true), LinkKind::Dir);
    }

    #[test]
    fn display_path_normalizes() {
        assert_eq!(display_path(Path::new(r"\\?\D:\git\x")), r"D:\git\x");
        assert_eq!(
            display_path(Path::new(r"\\?\UNC\srv\share\a")),
            r"\\srv\share\a"
        );
        assert_eq!(display_path(Path::new("d:/git/x/")), r"D:\git\x");
        assert_eq!(display_path(Path::new(r"D:\")), r"D:\");
    }

    #[test]
    fn source_vs_binary() {
        assert!(is_source(Path::new("a.rs")));
        assert!(is_source(Path::new("Makefile")));
        assert!(is_source(Path::new("会议纪要.md")));
        assert!(!is_source(Path::new("a.exe")));
        assert!(!is_source(Path::new("a.PNG")));
    }

    #[test]
    fn resolve_against_filesystem() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join(r"target\release")).unwrap();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::create_dir_all(root.join("文档")).unwrap();
        std::fs::write(root.join(r"target\release\app.exe"), b"").unwrap();
        std::fs::write(root.join(r"src\lib.rs"), b"").unwrap();
        std::fs::write(root.join(r"文档\会议纪要.md"), b"").unwrap();
        std::fs::write(root.join("x(2)"), b"").unwrap();
        let cwd = root.to_string_lossy().to_string();
        let canon = |rel: &str| display_path(&std::fs::canonicalize(root.join(rel)).unwrap());

        let r = resolve_one(&cwd, r"target\release\app.exe").unwrap();
        assert_eq!(
            (r.kind, r.path.clone()),
            (LinkKind::Executable, canon(r"target\release\app.exe"))
        );
        assert!(!r.path.starts_with(r"\\?\"));

        let r = resolve_one(&cwd, "src/lib.rs:42:5").unwrap();
        assert_eq!((r.kind, r.line, r.col), (LinkKind::File, Some(42), Some(5)));
        assert_eq!(r.path, canon(r"src\lib.rs"));

        let r = resolve_one(&cwd, r"./src\lib.rs(3,1)").unwrap();
        assert_eq!((r.line, r.col), (Some(3), Some(1)));

        let r = resolve_one(&cwd, "文档/会议纪要.md:7").unwrap();
        assert_eq!((r.kind, r.line), (LinkKind::Markdown, Some(7)));

        let r = resolve_one(&cwd, "src/").unwrap();
        assert_eq!((r.kind, r.line), (LinkKind::Dir, None));

        // 绝对路径不看 cwd
        let abs = format!(r"{}\src\lib.rs:1", root.display());
        assert_eq!(resolve_one("", &abs).unwrap().line, Some(1));

        // 文件名本身像后缀
        let r = resolve_one(&cwd, "x(2)").unwrap();
        assert_eq!((r.kind, r.line), (LinkKind::File, None));

        // 不存在 / 没 cwd 的相对路径 / 日期
        assert!(resolve_one(&cwd, "src/nope.rs:1:1").is_none());
        assert!(resolve_one("", "src/lib.rs").is_none());
        assert!(resolve_one(&cwd, "2026/12/02").is_none());
        assert!(resolve_one(&cwd, "").is_none());
    }

    #[test]
    fn root_relative_uses_cwd_drive() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("f.txt"), b"").unwrap();
        let cwd = dir.path().to_string_lossy().to_string();
        // `\Users\...\f.txt`：去掉盘符的写法
        let no_drive = &cwd[2..];
        let r = resolve_one(&cwd, &format!(r"{no_drive}\f.txt")).unwrap();
        assert_eq!(r.kind, LinkKind::File);
    }
}
