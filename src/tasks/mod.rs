//! Makefile.toml（cargo-make）任务解析。归属：tasks 子任务。契约见 docs/design.md §tasks。

mod parse;
mod source;
mod stats;

use std::path::Path;

use anyhow::{Context, Result};

use crate::model::CargoTask;

use parse::{parse_makefile, TaskDef};
use stats::{run_stats, sort_tasks, RunStat};

/// 读 `<project_path>/Makefile.toml`，没有则返回空列表（不是错误）。
/// 排序：last_run 倒序，没执行过的按文件内顺序排在后面。
#[tauri::command]
pub async fn tasks_list(project_path: String) -> Result<Vec<CargoTask>, String> {
    tauri::async_runtime::spawn_blocking(move || list_tasks(Path::new(&project_path)))
        .await
        .map_err(|e| format!("tasks_list 任务异常退出: {e}"))?
        .map_err(|e| format!("{e:#}"))
}

/// 同步实现：读文件 + 解析 + 合并历史统计 + 排序。
pub fn list_tasks(project_root: &Path) -> Result<Vec<CargoTask>> {
    let Some(defs) = read_makefile(project_root)? else {
        return Ok(vec![]);
    };
    if defs.is_empty() {
        return Ok(vec![]);
    }
    let stats = run_stats(&crate::history::entries_under(project_root));
    Ok(merge(defs, &stats))
}

/// 没有 Makefile.toml → `Ok(None)`。
fn read_makefile(project_root: &Path) -> Result<Option<Vec<TaskDef>>> {
    let path = project_root.join("Makefile.toml");
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("读取 {} 失败", path.display())),
    };
    let defs = parse_makefile(&text).with_context(|| format!("解析 {} 失败", path.display()))?;
    Ok(Some(defs))
}

fn merge(defs: Vec<TaskDef>, stats: &std::collections::HashMap<String, RunStat>) -> Vec<CargoTask> {
    let mut tasks: Vec<CargoTask> = defs
        .into_iter()
        .map(|d| {
            let s = stats.get(&d.name);
            CargoTask {
                last_run: s.map(|s| s.last_run),
                run_count: s.map_or(0, |s| s.count),
                name: d.name,
                description: d.description,
                category: d.category,
                alias_of: d.alias_of,
                source: d.source,
                source_line: d.source_line,
            }
        })
        .collect();
    sort_tasks(&mut tasks);
    tasks
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::HistoryEntry;

    #[test]
    fn missing_makefile_is_empty_list() {
        let dir = tempfile::tempdir().unwrap();
        assert!(list_tasks(dir.path()).unwrap().is_empty());
    }

    #[test]
    fn broken_makefile_is_error_with_path() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("Makefile.toml"), "[tasks.x\n").unwrap();
        let msg = format!("{:#}", list_tasks(dir.path()).unwrap_err());
        assert!(msg.contains("Makefile.toml"), "{msg}");
        assert!(msg.contains("解析"), "{msg}");
    }

    #[test]
    fn merge_fills_stats_and_sorts() {
        let text = r#"
[tasks.default]
alias = "game"
[tasks.game]
description = "g"
[tasks.test]
[tasks.dev]
"#;
        let defs = parse_makefile(text).unwrap();
        let entries = [
            HistoryEntry {
                run_id: None,
                project_path: None,
                ts: 5,
                cwd: "x".into(),
                cmd: "cargo make dev".into(),
            },
            HistoryEntry {
                run_id: None,
                project_path: None,
                ts: 9,
                cwd: "x".into(),
                cmd: "cargo make default".into(),
            },
            HistoryEntry {
                run_id: None,
                project_path: None,
                ts: 7,
                cwd: "x".into(),
                cmd: "cargo make dev".into(),
            },
        ];
        let out = merge(defs, &run_stats(&entries));
        let names: Vec<_> = out.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["default", "dev", "game", "test"]);
        assert_eq!((out[1].last_run, out[1].run_count), (Some(7), 2));
        // 别名任务只算它自己的名字，不把 game 的统计算进来，也不反过来
        assert_eq!((out[0].last_run, out[0].run_count), (Some(9), 1));
        assert_eq!((out[2].last_run, out[2].run_count), (None, 0));
        assert_eq!(out[0].source, "[tasks.default]\nalias = \"game\"");
    }

    /// 拿本机真实的 Makefile.toml 跑一遍：`cargo test -- --ignored real_makefiles --nocapture`
    #[test]
    #[ignore]
    fn real_makefiles() {
        let root = Path::new(r"D:\git");
        let mut dirs: Vec<_> = std::fs::read_dir(root)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.join("Makefile.toml").is_file())
            .collect();
        dirs.sort();
        let mut failed = vec![];
        for d in dirs {
            match list_tasks(&d) {
                Ok(v) => {
                    let cats = v.iter().filter(|t| t.category.is_some()).count();
                    let descs = v.iter().filter(|t| t.description.is_some()).count();
                    let aliases: Vec<_> = v
                        .iter()
                        .filter_map(|t| t.alias_of.as_ref().map(|a| format!("{}→{a}", t.name)))
                        .collect();
                    let first: Vec<_> = v.iter().take(4).map(|t| t.name.as_str()).collect();
                    let empty: Vec<_> = v
                        .iter()
                        .filter(|t| t.source.is_empty())
                        .map(|t| t.name.as_str())
                        .collect();
                    assert!(empty.is_empty(), "{} 取不到原文: {empty:?}", d.display());
                    println!(
                        "{:<28} tasks={:<3} desc={:<3} cat={:<3} alias={:?} first={:?}",
                        d.file_name().unwrap().to_string_lossy(),
                        v.len(),
                        descs,
                        cats,
                        aliases,
                        first
                    );
                }
                Err(e) => {
                    println!("{} ERR {e:#}", d.display());
                    failed.push(d);
                }
            }
        }
        assert!(failed.is_empty(), "{failed:?}");
    }

    /// `cargo test -- --ignored print_net_policy_sources --nocapture`
    #[test]
    #[ignore]
    fn print_net_policy_sources() {
        let v = list_tasks(Path::new(r"D:\git\net-policy")).unwrap();
        for name in ["build", "install"] {
            let t = v.iter().find(|t| t.name == name).unwrap();
            println!("===== {name} =====\n{}\n", t.source);
        }
    }
}
