//! 项目识别与目录遍历（只认特征文件，不碰 git / mtime）。

use super::path;
use crate::model::ProjectKind;
use std::collections::HashSet;
use std::fs;
use std::path::Path;

/// 根目录算第 0 层；第 4 层仍会识别，但不再往下钻。
pub const MAX_DEPTH: usize = 4;

/// 识别规则：Cargo.toml > Makefile.toml > .git。
pub fn detect_kind(dir: &Path) -> Option<ProjectKind> {
    if dir.join("Cargo.toml").is_file() {
        Some(ProjectKind::Cargo)
    } else if dir.join("Makefile.toml").is_file() {
        Some(ProjectKind::CargoMake)
    } else if dir.join(".git").exists() {
        // .git 可能是目录，也可能是 worktree / submodule 的 `gitdir:` 文件
        Some(ProjectKind::Git)
    } else {
        None
    }
}

/// 遍历时跳过的目录名（扫描 + 非 git 目录算 mtime 共用）。
pub fn skip_dir(name: &str) -> bool {
    name.starts_with('.')
        || name.starts_with('$') // $RECYCLE.BIN 等
        || name.eq_ignore_ascii_case("target")
        || name.eq_ignore_ascii_case("node_modules")
        || name.eq_ignore_ascii_case("System Volume Information")
}

/// 从 `root`（已规范化）往下找项目。命中即不再往下钻；`hidden` 里的命中项不输出，
/// 但同样截断下钻（否则隐藏 toolkit 后它的 crates 会冒出来）。
pub fn discover(root: &str, hidden: &HashSet<String>) -> Vec<(String, ProjectKind)> {
    let mut out = Vec::new();
    walk(root, 0, hidden, &mut out);
    out
}

fn walk(dir: &str, depth: usize, hidden: &HashSet<String>, out: &mut Vec<(String, ProjectKind)>) {
    if let Some(kind) = detect_kind(Path::new(dir)) {
        if !hidden.contains(&path::key(dir)) {
            out.push((dir.to_string(), kind));
        }
        return;
    }
    if depth >= MAX_DEPTH {
        return;
    }
    for child in child_dirs(dir) {
        walk(&child, depth + 1, hidden, out);
    }
}

/// 不跟随符号链接 / junction（`file_type()` 不解链接，链接不算目录），避免环。
fn child_dirs(dir: &str) -> Vec<String> {
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut subs: Vec<String> = rd
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            (!skip_dir(&name)).then(|| path::normalize_abs(&format!(r"{dir}\{name}")))
        })
        .collect();
    subs.sort_by_key(|s| path::key(s));
    subs
}

/// `target` 是否会被从 `root` 扫出来（不看 hidden）。用于「移除」时判断要不要记进 hidden：
/// 逐级检查路径上的每一段——不能有被跳过的目录名、不能有祖先先命中、深度不超限。
pub fn would_discover(root: &str, target: &str) -> bool {
    let (rk, tk) = (path::key(root), path::key(target));
    let rest = if rk == tk {
        ""
    } else {
        let prefix = if rk.ends_with('\\') {
            rk.clone()
        } else {
            format!(r"{rk}\")
        };
        match tk.strip_prefix(&prefix) {
            Some(r) => r,
            None => return false,
        }
    };
    // 用原始大小写的 target 切段
    let segs: Vec<&str> = if rest.is_empty() {
        Vec::new()
    } else {
        target[target.len() - rest.len()..].split('\\').collect()
    };
    if segs.len() > MAX_DEPTH || segs.iter().any(|s| skip_dir(s)) {
        return false;
    }
    let mut cur = root.trim_end_matches('\\').to_string();
    if detect_kind(Path::new(root)).is_some() {
        return segs.is_empty();
    }
    for (i, seg) in segs.iter().enumerate() {
        cur = format!(r"{cur}\{seg}");
        let hit = detect_kind(Path::new(&cur)).is_some();
        if i + 1 == segs.len() {
            return hit;
        }
        if hit {
            return false;
        }
    }
    false
}
