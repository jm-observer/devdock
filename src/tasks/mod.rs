//! Makefile.toml（cargo-make）任务解析。归属：tasks 子任务。契约见 docs/design.md §tasks。

use crate::model::CargoTask;

/// 读 `<project_path>/Makefile.toml`，没有则返回空列表（不是错误）。
/// 排序：last_run 倒序，没执行过的按文件内顺序排在后面。
#[tauri::command]
pub async fn tasks_list(project_path: String) -> Result<Vec<CargoTask>, String> {
    let _ = project_path;
    Ok(vec![])
}
