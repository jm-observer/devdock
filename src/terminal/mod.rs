//! 内置终端（ConPTY）。归属：terminal 子任务。契约见 docs/design.md §terminal。

use tauri::ipc::Channel;

/// 所有 PTY 会话（id → 会话）。实现时换成真正的结构。
#[derive(Default)]
pub struct TermState {}

/// 推给前端的事件。`data` 为原始字节（前端 `Uint8Array` 喂给 xterm.write）。
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum TermEvent {
    Data { bytes: Vec<u8> },
    Exit { code: Option<i32> },
}

/// 在 `cwd` 起一个 pwsh（dot-source hook），返回会话 id。
#[tauri::command]
pub async fn term_spawn(
    state: tauri::State<'_, TermState>,
    cwd: String,
    cols: u16,
    rows: u16,
    on_event: Channel<TermEvent>,
) -> Result<u32, String> {
    let _ = (state, cwd, cols, rows, on_event);
    Err("term_spawn: not implemented".into())
}

#[tauri::command]
pub async fn term_write(state: tauri::State<'_, TermState>, id: u32, data: String) -> Result<(), String> {
    let _ = (state, id, data);
    Err("term_write: not implemented".into())
}

#[tauri::command]
pub async fn term_resize(state: tauri::State<'_, TermState>, id: u32, cols: u16, rows: u16) -> Result<(), String> {
    let _ = (state, id, cols, rows);
    Err("term_resize: not implemented".into())
}

#[tauri::command]
pub async fn term_kill(state: tauri::State<'_, TermState>, id: u32) -> Result<(), String> {
    let _ = (state, id);
    Err("term_kill: not implemented".into())
}
