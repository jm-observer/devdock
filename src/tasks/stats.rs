//! 从 PowerShell 历史统计每个 cargo-make 任务的执行时间与次数（纯函数，便于单测）。

use std::collections::HashMap;

use crate::model::{CargoTask, HistoryEntry};

/// 带值的 cargo-make 选项（`cargo make --help`，cargo-make 0.37）。不在表里的 `-x`/`--xxx` 视为开关。
const VALUE_FLAGS: &[&str] = &[
    "--makefile",
    "--profile",
    "-p",
    "--cwd",
    "--skip-tasks",
    "--env-file",
    "--env",
    "-e",
    "--loglevel",
    "-l",
    "--output-format",
    "--output-file",
    "--list-category-steps",
];

/// 一条命令若是 `cargo make [选项…] <name> [任务参数…]`，返回 `<name>`。
///
/// 按空白切词后比较整词，所以 `dev` 不会命中 `dev-no`（名字后必须是空白或行尾）。
/// 也认 cargo-make 的另外两种入口 `makers` / `cargo-make make`，以及 `-t/--task <name>`、
/// `--opt=value`、`--` 分隔符。没给任务名（`cargo make`、`cargo make --list-all-steps`）返回 None。
pub fn invoked_task(cmd: &str) -> Option<&str> {
    let mut toks = cmd.split_whitespace();
    match toks.next()? {
        "cargo" | "cargo.exe" => {
            if toks.next()? != "make" {
                return None;
            }
        }
        "cargo-make" | "cargo-make.exe" => {
            if toks.next()? != "make" {
                return None;
            }
        }
        "makers" | "makers.exe" => {}
        _ => return None,
    }

    while let Some(tok) = toks.next() {
        if tok == "--" {
            return toks.next();
        }
        if !tok.starts_with('-') {
            return Some(tok);
        }
        let (flag, inline_value) = match tok.split_once('=') {
            Some((f, v)) => (f, Some(v)),
            None => (tok, None),
        };
        if flag == "-t" || flag == "--task" {
            return match inline_value {
                Some(v) if !v.is_empty() => Some(v),
                Some(_) => None,
                None => toks.next(),
            };
        }
        if inline_value.is_none() && VALUE_FLAGS.contains(&flag) {
            toks.next()?; // 吞掉选项值
        }
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RunStat {
    pub last_run: i64,
    pub count: u32,
}

/// 任务名 → (最大 ts, 次数)。别名任务只按它自己的名字统计。
pub fn run_stats(entries: &[HistoryEntry]) -> HashMap<String, RunStat> {
    let mut out: HashMap<String, RunStat> = HashMap::new();
    for e in entries {
        let Some(name) = invoked_task(e.cmd.trim()) else {
            continue;
        };
        let stat = out.entry(name.to_owned()).or_insert(RunStat {
            last_run: e.ts,
            count: 0,
        });
        stat.last_run = stat.last_run.max(e.ts);
        stat.count = stat.count.saturating_add(1);
    }
    out
}

/// 有 last_run 的按时间倒序在前；没执行过的保持原（文件内）顺序。稳定排序保证同时间不乱跳。
pub fn sort_tasks(tasks: &mut [CargoTask]) {
    tasks.sort_by_key(|t| match t.last_run {
        Some(ts) => (0u8, std::cmp::Reverse(ts)),
        None => (1u8, std::cmp::Reverse(0)),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(ts: i64, cmd: &str) -> HistoryEntry {
        HistoryEntry {
            run_id: None,
            project_path: None,
            ts,
            cwd: r"D:\git\p".into(),
            cmd: cmd.into(),
        }
    }

    #[test]
    fn matches_plain_and_with_task_args() {
        assert_eq!(invoked_task("cargo make dev"), Some("dev"));
        assert_eq!(invoked_task("cargo   make\tdev"), Some("dev"));
        assert_eq!(
            invoked_task("cargo make battle --arena snow_01"),
            Some("battle")
        );
        assert_eq!(invoked_task("makers build"), Some("build"));
        assert_eq!(invoked_task("cargo-make make build"), Some("build"));
    }

    #[test]
    fn matches_with_leading_options() {
        assert_eq!(invoked_task("cargo make --no-workspace dev"), Some("dev"));
        assert_eq!(invoked_task("cargo make --profile prod dev"), Some("dev"));
        assert_eq!(invoked_task("cargo make -p prod dev"), Some("dev"));
        assert_eq!(invoked_task("cargo make --profile=prod dev"), Some("dev"));
        assert_eq!(
            invoked_task("cargo make -e A=1 --loglevel error --quiet dev"),
            Some("dev")
        );
        assert_eq!(
            invoked_task("cargo make --makefile x.toml dev"),
            Some("dev")
        );
        assert_eq!(invoked_task("cargo make -t dev"), Some("dev"));
        assert_eq!(invoked_task("cargo make --task=dev"), Some("dev"));
        assert_eq!(invoked_task("cargo make -- dev"), Some("dev"));
    }

    #[test]
    fn rejects_non_invocations() {
        assert_eq!(invoked_task("cargo make"), None);
        assert_eq!(invoked_task("cargo make --list-all-steps"), None);
        assert_eq!(invoked_task("cargo make --profile"), None);
        assert_eq!(invoked_task("cargo build"), None);
        assert_eq!(invoked_task("echo cargo make dev"), None);
        assert_eq!(invoked_task("cargomake dev"), None);
        assert_eq!(invoked_task(""), None);
    }

    #[test]
    fn name_prefix_does_not_collide() {
        let entries = [
            e(100, "cargo make dev-no"),
            e(200, "cargo make dev-no"),
            e(50, "cargo make dev"),
            e(10, "cargo make devx"),
        ];
        let s = run_stats(&entries);
        assert_eq!(
            s.get("dev"),
            Some(&RunStat {
                last_run: 50,
                count: 1
            })
        );
        assert_eq!(
            s.get("dev-no"),
            Some(&RunStat {
                last_run: 200,
                count: 2
            })
        );
        assert_eq!(s.get("devx").map(|r| r.count), Some(1));
    }

    #[test]
    fn stats_take_max_ts_regardless_of_order_and_trim() {
        let entries = [
            e(300, "  cargo make build  "),
            e(100, "cargo make --profile release build"),
            e(200, "cargo build"),
        ];
        let s = run_stats(&entries);
        assert_eq!(
            s.get("build"),
            Some(&RunStat {
                last_run: 300,
                count: 2
            })
        );
        assert_eq!(s.len(), 1);
    }

    fn task(name: &str, last_run: Option<i64>) -> CargoTask {
        CargoTask {
            name: name.into(),
            description: None,
            category: None,
            alias_of: None,
            last_run,
            run_count: 0,
            source: String::new(),
            source_line: 1,
        }
    }

    #[test]
    fn sort_recent_first_then_file_order() {
        let mut v = vec![
            task("a", None),
            task("b", Some(10)),
            task("c", None),
            task("d", Some(30)),
            task("e", Some(20)),
            task("f", None),
        ];
        sort_tasks(&mut v);
        let names: Vec<_> = v.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["d", "e", "b", "a", "c", "f"]);
    }
}
