//! 按目录的 PowerShell 历史。归属：history 子任务。契约见 docs/design.md §history。
//!
//! 数据源：`shell/devdock-hook.ps1` 追加写的 JSONL（`history_file()`）。

use std::path::{Path, PathBuf};

use crate::model::{HistoryEntry, HistoryItem};

/// JSONL 位置：`%LOCALAPPDATA%\devdock\history.jsonl`。hook 脚本与此处必须一致。
pub fn history_file() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("devdock")
        .join("history.jsonl")
}

/// hook 脚本路径（terminal 起 pwsh 时 dot-source 它）。
/// 开发态 = 仓库里的 `shell/devdock-hook.ps1`；打包后由 resources 带上。
pub fn hook_script_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("shell")
        .join("devdock-hook.ps1")
}

/// `root` 及其子目录下执行过的全部原始记录，按 ts 升序。供 tasks 统计 `cargo make` 执行时间。
pub fn entries_under(root: &Path) -> Vec<HistoryEntry> {
    let _ = root;
    vec![]
}

/// 面板用：同一命令合并，按 last_run 倒序，最多 `limit` 条。
#[tauri::command]
pub async fn history_list(project_path: String, limit: Option<usize>) -> Result<Vec<HistoryItem>, String> {
    let _ = (project_path, limit);
    Ok(vec![])
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HookStatus {
    /// 用户 $PROFILE 里是否已 dot-source hook（决定 Windows Terminal 等外部终端是否也会记录）
    pub installed_in_profile: bool,
    pub history_file: String,
    pub hook_script: String,
}

#[tauri::command]
pub async fn history_hook_status() -> Result<HookStatus, String> {
    Ok(HookStatus {
        installed_in_profile: false,
        history_file: history_file().display().to_string(),
        hook_script: hook_script_path().display().to_string(),
    })
}

/// 只由用户在界面上点按钮触发：往 $PROFILE 追加一行 dot-source。
#[tauri::command]
pub async fn history_install_hook() -> Result<HookStatus, String> {
    Err("history_install_hook: not implemented".into())
}
