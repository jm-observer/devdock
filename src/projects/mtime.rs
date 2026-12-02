//! 「最近修改时间」与 git 分支。
//!
//! git 仓库：`max(最后一次 commit 时间, 未提交改动文件的 mtime)`；非 git 目录（或 git 不可用）
//! 扫文件 mtime，跳过与扫描相同的目录，文件数有上限防卡死。

use super::scan::skip_dir;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

/// 非 git 目录最多 stat 这么多文件。
pub const MAX_FS_FILES: usize = 10_000;
/// `git status` 列出的改动最多 stat 这么多个。
pub const MAX_STATUS_FILES: usize = 2_000;

pub fn last_modified(dir: &Path) -> Option<i64> {
    if dir.join(".git").exists() {
        if let Some(t) = git_last_modified(dir) {
            return t;
        }
        // git 不可用 / 仓库读不了（如 safe.directory）→ 退回扫文件
    }
    fs_last_modified(dir, MAX_FS_FILES)
}

/// 外层 None = git 命令全都跑不起来（调用方退回扫文件）；内层 None = 跑了但没有时间可取。
fn git_last_modified(dir: &Path) -> Option<Option<i64>> {
    // 两个进程先都拉起来再等：Windows 上起进程本身就要一两百毫秒，串着等会翻倍
    let log = spawn_git(dir, &["log", "-1", "--format=%ct"]);
    let status = spawn_git(dir, &["status", "--porcelain=v1", "-z"]);
    let commit = log.and_then(wait_git);
    let status = status.and_then(wait_git);
    if commit.is_none() && status.is_none() {
        return None;
    }
    let commit_ms = commit
        .as_deref()
        .and_then(|s| s.trim().parse::<i64>().ok())
        .map(|secs| secs * 1000);
    let dirty_ms = status.as_deref().and_then(|out| {
        porcelain_z_paths(out)
            .into_iter()
            .take(MAX_STATUS_FILES)
            .filter_map(|p| mtime_ms(&dir.join(p)))
            .max()
    });
    Some(commit_ms.max(dirty_ms))
}

/// 成功（退出码 0）才返回 stdout。`--no-optional-locks`：只读查询不去抢 index.lock，
/// 免得和用户手上正在跑的 git 撞车。
fn spawn_git(dir: &Path, args: &[&str]) -> Option<Child> {
    let mut cmd = Command::new("git");
    cmd.arg("--no-optional-locks")
        .arg("-C")
        .arg(dir)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.spawn().ok()
}

fn wait_git(child: Child) -> Option<String> {
    let out = child.wait_with_output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// 解析 `git status --porcelain=v1 -z`：每条 `XY <path>`，NUL 分隔；
/// 重命名 / 复制（X 为 R 或 C）后面多跟一个原路径字段，要跳过。
pub fn porcelain_z_paths(out: &str) -> Vec<String> {
    let mut paths = Vec::new();
    let mut fields = out.split('\0');
    while let Some(rec) = fields.next() {
        if rec.len() < 4 {
            continue;
        }
        let x = rec.as_bytes()[0];
        paths.push(rec[3..].to_string());
        if x == b'R' || x == b'C' {
            fields.next();
        }
    }
    paths
}

pub fn fs_last_modified(dir: &Path, max_files: usize) -> Option<i64> {
    walkdir::WalkDir::new(dir)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| {
            e.depth() == 0 || !e.file_type().is_dir() || !skip_dir(&e.file_name().to_string_lossy())
        })
        .flatten()
        .filter(|e| e.file_type().is_file())
        .take(max_files)
        .filter_map(|e| e.metadata().ok()?.modified().ok().and_then(to_ms))
        .max()
}

fn mtime_ms(p: &Path) -> Option<i64> {
    fs::metadata(p).ok()?.modified().ok().and_then(to_ms)
}

fn to_ms(t: SystemTime) -> Option<i64> {
    t.duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_millis() as i64)
}

/// 直接读 HEAD，不起进程。`.git` 是文件时（worktree / submodule）按 `gitdir:` 找。
/// 分离头返回短 sha。
pub fn git_branch(dir: &Path) -> Option<String> {
    let head = fs::read_to_string(git_dir(dir)?.join("HEAD")).ok()?;
    let head = head.trim();
    if let Some(r) = head.strip_prefix("ref:") {
        let r = r.trim();
        Some(r.strip_prefix("refs/heads/").unwrap_or(r).to_string())
    } else if head.len() >= 7 && head.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(head[..7].to_string())
    } else {
        None
    }
}

fn git_dir(dir: &Path) -> Option<PathBuf> {
    let dot = dir.join(".git");
    let meta = fs::metadata(&dot).ok()?;
    if meta.is_dir() {
        return Some(dot);
    }
    let content = fs::read_to_string(&dot).ok()?;
    let gd = content
        .lines()
        .find_map(|l| l.strip_prefix("gitdir:"))?
        .trim();
    let p = PathBuf::from(gd);
    Some(if p.is_absolute() { p } else { dir.join(p) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn set_mtime(p: &Path, secs: u64) {
        let f = fs::OpenOptions::new().write(true).open(p).unwrap();
        f.set_modified(UNIX_EPOCH + Duration::from_secs(secs))
            .unwrap();
    }

    #[test]
    fn porcelain_rename_skips_original_path() {
        let out = " M src/a.rs\0R  new.rs\0old.rs\0?? dir/\0";
        assert_eq!(porcelain_z_paths(out), vec!["src/a.rs", "new.rs", "dir/"]);
    }

    #[test]
    fn fs_mtime_takes_max_and_skips_target() {
        let t = tempfile::tempdir().unwrap();
        fs::write(t.path().join("a.txt"), "a").unwrap();
        fs::create_dir_all(t.path().join("src")).unwrap();
        fs::write(t.path().join("src/b.rs"), "b").unwrap();
        fs::create_dir_all(t.path().join("target")).unwrap();
        fs::write(t.path().join("target/huge.bin"), "x").unwrap();
        set_mtime(&t.path().join("a.txt"), 1_000);
        set_mtime(&t.path().join("src/b.rs"), 2_000);
        set_mtime(&t.path().join("target/huge.bin"), 9_000);
        assert_eq!(fs_last_modified(t.path(), MAX_FS_FILES), Some(2_000_000));
    }

    #[test]
    fn branch_from_head_file_and_gitdir_file() {
        let t = tempfile::tempdir().unwrap();
        let repo = t.path().join("repo");
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::write(repo.join(".git/HEAD"), "ref: refs/heads/feat/x\n").unwrap();
        assert_eq!(git_branch(&repo).as_deref(), Some("feat/x"));

        let wt = t.path().join("wt");
        let wtgit = t.path().join("meta");
        fs::create_dir_all(&wt).unwrap();
        fs::create_dir_all(&wtgit).unwrap();
        fs::write(
            wtgit.join("HEAD"),
            "0123456789abcdef0123456789abcdef01234567\n",
        )
        .unwrap();
        fs::write(wt.join(".git"), format!("gitdir: {}\n", wtgit.display())).unwrap();
        assert_eq!(git_branch(&wt).as_deref(), Some("0123456"));
    }

    /// 真 git：commit 时间与未提交改动取较大者。机器上没有 git 就跳过。
    #[test]
    fn git_mtime_is_max_of_commit_and_dirty() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        let git = |args: &[&str]| {
            Command::new("git")
                .arg("-C")
                .arg(d)
                .args(args)
                .env("GIT_COMMITTER_DATE", "2001-01-01T00:00:00Z")
                .env("GIT_AUTHOR_DATE", "2001-01-01T00:00:00Z")
                .output()
        };
        if git(&["init", "-q"])
            .map(|o| !o.status.success())
            .unwrap_or(true)
        {
            eprintln!("no git, skipped");
            return;
        }
        fs::write(d.join("a.txt"), "a").unwrap();
        git(&["add", "."]).unwrap();
        let ok = git(&[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-qm",
            "x",
        ])
        .unwrap();
        assert!(
            ok.status.success(),
            "{}",
            String::from_utf8_lossy(&ok.stderr)
        );
        // 已提交文件的 mtime 再新也不算（不在 status 里）
        set_mtime(&d.join("a.txt"), 2_000_000_000);
        // 内容没变 git 视为干净 → 只取 commit 时间 2001-01-01 = 978307200
        assert_eq!(last_modified(d), Some(978_307_200_000));

        fs::write(d.join("new.txt"), "n").unwrap();
        set_mtime(&d.join("new.txt"), 1_500_000_000);
        fs::write(d.join("a.txt"), "changed").unwrap();
        set_mtime(&d.join("a.txt"), 1_200_000_000);
        assert_eq!(last_modified(d), Some(1_500_000_000_000));
    }
}
