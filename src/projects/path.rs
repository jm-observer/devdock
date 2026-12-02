//! 路径规范化：项目的唯一键（与 history / terminal 一致）。
//!
//! 规则：绝对路径、反斜杠、盘符大写、去掉尾部分隔符（盘符根 `D:\` 保留，`D:` 意思是
//! 「D 盘当前目录」，不等价）。**不**做 canonicalize：那会解开 junction / 符号链接并加
//! `\\?\` 前缀，用户看到的路径就不是他输入的那个了。比较时大小写不敏感，见 [`key`]。

use anyhow::{ensure, Context, Result};
use std::path::Path;

/// 把用户输入 / 文件系统给的路径规范化成项目键。相对路径按进程当前目录补全。
pub fn normalize(input: &str) -> Result<String> {
    let s = input.trim().trim_matches('"').trim();
    ensure!(!s.is_empty(), "路径为空");
    let s = s
        .strip_prefix(r"\\?\")
        .or_else(|| s.strip_prefix("//?/"))
        .unwrap_or(s);
    let abs =
        std::path::absolute(Path::new(s)).with_context(|| format!("无法转成绝对路径：{s}"))?;
    Ok(normalize_abs(&abs.to_string_lossy()))
}

/// 已知是绝对路径时的纯字符串规范化（扫描时用，不碰文件系统）。
pub fn normalize_abs(s: &str) -> String {
    let unc = s.starts_with(r"\\") || s.starts_with("//");
    let mut out = String::with_capacity(s.len());
    let mut prev_sep = false;
    for ch in s.chars() {
        let ch = if ch == '/' { '\\' } else { ch };
        if ch == '\\' {
            // 合并连续分隔符（UNC 开头的 `\\` 例外）
            if prev_sep && !(unc && out.len() == 1) {
                continue;
            }
            prev_sep = true;
        } else {
            prev_sep = false;
        }
        out.push(ch);
    }
    // 盘符大写
    let b = out.as_bytes();
    if b.len() >= 2 && b[1] == b':' && b[0].is_ascii_lowercase() {
        let upper = (b[0] as char).to_ascii_uppercase();
        out.replace_range(0..1, &upper.to_string());
    }
    // 去尾部分隔符，但保留 `D:\` 与 UNC 前缀
    while out.ends_with('\\') && !is_drive_root(&out) && out.len() > 2 {
        out.pop();
    }
    out
}

fn is_drive_root(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\'
}

/// 比较用的键：规范化路径再转小写（Windows 文件系统大小写不敏感）。
pub fn key(normalized: &str) -> String {
    normalized.to_lowercase()
}

/// 路径最后一段作为显示名；盘符根退回整串。
pub fn file_name(normalized: &str) -> String {
    normalized
        .rsplit('\\')
        .find(|s| !s.is_empty())
        .filter(|s| !s.ends_with(':'))
        .unwrap_or(normalized)
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slashes_drive_and_trailing_separator() {
        assert_eq!(normalize("d:/git/toolkit/").unwrap(), r"D:\git\toolkit");
        assert_eq!(normalize(r"D:\git\toolkit\\").unwrap(), r"D:\git\toolkit");
        assert_eq!(normalize(r"d:\git//toolkit").unwrap(), r"D:\git\toolkit");
        assert_eq!(
            normalize(r#"  "D:\git\toolkit"  "#).unwrap(),
            r"D:\git\toolkit"
        );
    }

    #[test]
    fn dots_are_resolved_without_touching_the_fs() {
        assert_eq!(
            normalize(r"D:\git\toolkit\crates\..").unwrap(),
            r"D:\git\toolkit"
        );
        assert_eq!(normalize(r"D:\git\.\toolkit").unwrap(), r"D:\git\toolkit");
    }

    #[test]
    fn verbatim_prefix_is_stripped() {
        assert_eq!(normalize(r"\\?\d:\git\toolkit").unwrap(), r"D:\git\toolkit");
    }

    #[test]
    fn drive_root_keeps_its_separator() {
        assert_eq!(normalize("d:/").unwrap(), r"D:\");
        assert_eq!(normalize_abs(r"D:\\"), r"D:\");
    }

    #[test]
    fn relative_is_made_absolute() {
        let n = normalize("some/rel").unwrap();
        let cwd = normalize(&std::env::current_dir().unwrap().to_string_lossy()).unwrap();
        assert_eq!(n, format!(r"{cwd}\some\rel"));
    }

    #[test]
    fn unc_prefix_survives() {
        assert_eq!(normalize_abs(r"\\server\share\dir\"), r"\\server\share\dir");
        assert_eq!(normalize_abs("//server/share"), r"\\server\share");
    }

    #[test]
    fn empty_is_error() {
        assert!(normalize("   ").is_err());
    }

    #[test]
    fn key_is_case_insensitive_and_names() {
        assert_eq!(key(r"D:\Git\Toolkit"), key(r"D:\GIT\toolkit"));
        assert_eq!(file_name(r"D:\git\toolkit"), "toolkit");
        assert_eq!(file_name(r"D:\"), r"D:\");
    }
}
