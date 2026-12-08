//! 跨模块共享的线格式类型。前端镜像在 `ui/src/api/types.ts`，**两边必须逐字段一致**
//! （serde 统一 camelCase）。改这里 = 改契约，先改 `docs/design.md`。

use serde::{Deserialize, Serialize};

/// 时间一律用 Unix 毫秒（i64）。

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProjectKind {
    /// 有 Cargo.toml
    Cargo,
    /// 没有 Cargo.toml，但有 Makefile.toml
    CargoMake,
    /// 只有 .git
    Git,
    /// 用户手动添加的目录（不看特征）
    Manual,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    /// 绝对路径，规范化后的 Windows 形式（`D:\git\toolkit`），作为项目的唯一键
    pub path: String,
    /// 目录名
    pub name: String,
    pub kind: ProjectKind,
    /// 最近修改时间（ms），排序依据；取不到为 None（排最后）
    pub last_modified: Option<i64>,
    pub git_branch: Option<String>,
    pub has_makefile: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectsConfig {
    /// 扫描根目录
    pub roots: Vec<String>,
    /// 手动添加的项目目录
    pub manual: Vec<String>,
    /// 用户从列表里移除的扫描结果（扫描时跳过）
    pub hidden: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CargoTask {
    pub name: String,
    pub description: Option<String>,
    pub category: Option<String>,
    /// `alias = "package"` 时为 Some("package")
    pub alias_of: Option<String>,
    /// 最近一次执行（来自该项目 PowerShell 历史里的 `cargo make <name>`）
    pub last_run: Option<i64>,
    pub run_count: u32,
    /// 该任务在 Makefile.toml 里的原文（含紧邻上方的注释行与 [tasks.<name>.*] 子表）
    pub source: String,
    pub source_line: usize,
}

/// 历史里的一条原始记录（hook 写的 JSONL 一行）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    #[serde(default)]
    pub run_id: Option<String>,
    #[serde(default)]
    pub project_path: Option<String>,
    pub ts: i64,
    pub cwd: String,
    pub cmd: String,
}

/// 面板上展示的一条（同一命令合并）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryItem {
    pub run_id: Option<String>,
    pub cmd: String,
    pub last_run: i64,
    pub count: u32,
    /// 最近一次执行时所在目录（可能是项目子目录）
    pub last_cwd: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LinkKind {
    /// exe / bat / cmd / ps1
    Executable,
    Markdown,
    File,
    Dir,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedLink {
    /// 规范化后的绝对路径
    pub path: String,
    pub kind: LinkKind,
    pub line: Option<u32>,
    pub col: Option<u32>,
}
