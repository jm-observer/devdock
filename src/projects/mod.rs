//! 项目发现与排序。归属：projects 子任务。契约见 docs/design.md §projects。

use crate::model::{Project, ProjectsConfig};

/// 当前已知项目，按 last_modified 倒序（可用缓存，不强制重扫）。
#[tauri::command]
pub async fn projects_list() -> Result<Vec<Project>, String> {
    Ok(vec![])
}

/// 重新扫描所有根目录 + 手动项目，返回排好序的结果。
#[tauri::command]
pub async fn projects_rescan() -> Result<Vec<Project>, String> {
    Ok(vec![])
}

#[tauri::command]
pub async fn projects_config() -> Result<ProjectsConfig, String> {
    Ok(ProjectsConfig::default())
}

#[tauri::command]
pub async fn projects_add_root(path: String) -> Result<Vec<Project>, String> {
    let _ = path;
    Err("projects_add_root: not implemented".into())
}

#[tauri::command]
pub async fn projects_add_manual(path: String) -> Result<Vec<Project>, String> {
    let _ = path;
    Err("projects_add_manual: not implemented".into())
}

/// 手动项目 → 从 manual 删除；扫描出的项目 → 加入 hidden。
#[tauri::command]
pub async fn projects_remove(path: String) -> Result<Vec<Project>, String> {
    let _ = path;
    Err("projects_remove: not implemented".into())
}
