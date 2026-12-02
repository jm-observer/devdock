//! 终端输出里的路径识别 / 打开。归属：links 子任务。契约见 docs/design.md §links。

use crate::model::ResolvedLink;

/// 前端正则找出的候选文本（可能带 `:行:列` / `(行,列)`）按 `cwd` 解析并校验存在。
/// 返回与 `candidates` 等长，不存在的位置为 None。
#[tauri::command]
pub async fn links_resolve(cwd: String, candidates: Vec<String>) -> Result<Vec<Option<ResolvedLink>>, String> {
    let _ = cwd;
    Ok(candidates.iter().map(|_| None).collect())
}

/// 用默认程序打开；源码文件带 line 时交给外部编辑器跳行。
#[tauri::command]
pub async fn links_open(path: String, line: Option<u32>, col: Option<u32>) -> Result<(), String> {
    let _ = (path, line, col);
    Err("links_open: not implemented".into())
}

/// 资源管理器里打开所在目录并选中该文件（目录则直接打开）。
#[tauri::command]
pub async fn links_reveal(path: String) -> Result<(), String> {
    let _ = path;
    Err("links_reveal: not implemented".into())
}
