//! 项目发现与排序。归属：projects 子任务。契约见 docs/design.md §projects。
//!
//! - `scan`：特征文件识别 + 目录遍历（命中即不再往下钻）
//! - `mtime`：最近修改时间与 git 分支
//! - `config`：`%APPDATA%\devdock\projects.json` 读写与增删规则
//! - `path`：路径规范化（项目唯一键）
//!
//! 命令层只做「加锁 → 读配置 → 改 → 存 → 更新内存缓存」，重活放到阻塞线程池。

mod config;
pub mod files;
mod mtime;
pub mod path;
mod scan;

use crate::model::{Project, ProjectKind, ProjectsConfig};
use anyhow::Result;
use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// 内存缓存。None = 还没扫过。锁同时串行化所有配置读写，避免两次 add 互相覆盖。
static CACHE: Mutex<Option<Vec<Project>>> = Mutex::new(None);

/// 当前已知项目，按 last_modified 倒序（可用缓存，不强制重扫）。
#[tauri::command]
pub async fn projects_list() -> Result<Vec<Project>, String> {
    blocking(|| {
        let mut cache = lock();
        if let Some(list) = cache.as_ref() {
            return Ok(list.clone());
        }
        let list = build(&config::load(&config::default_path()?)?);
        *cache = Some(list.clone());
        Ok(list)
    })
    .await
}

/// 重新扫描所有根目录 + 手动项目，返回排好序的结果。
#[tauri::command]
pub async fn projects_rescan() -> Result<Vec<Project>, String> {
    blocking(|| {
        let mut cache = lock();
        let list = build(&config::load(&config::default_path()?)?);
        *cache = Some(list.clone());
        Ok(list)
    })
    .await
}

#[tauri::command]
pub async fn projects_config() -> Result<ProjectsConfig, String> {
    blocking(|| {
        let _guard = lock();
        config::load(&config::default_path()?)
    })
    .await
}

#[tauri::command]
pub async fn projects_add_root(path: String) -> Result<Vec<Project>, String> {
    blocking(move || {
        let mut cache = lock();
        let file = config::default_path()?;
        let mut cfg = config::load(&file)?;
        config::add_root(&mut cfg, &path)?;
        config::save(&file, &cfg)?;
        // 新根下有多少项目不知道，直接整体重扫
        let list = build(&cfg);
        *cache = Some(list.clone());
        Ok(list)
    })
    .await
}

#[tauri::command]
pub async fn projects_add_manual(path: String) -> Result<Vec<Project>, String> {
    blocking(move || {
        let mut cache = lock();
        let file = config::default_path()?;
        let mut cfg = config::load(&file)?;
        let p = config::add_manual(&mut cfg, &path)?;
        config::save(&file, &cfg)?;
        let list = match cache.take() {
            Some(mut list) => {
                let k = path::key(&p);
                list.retain(|x| path::key(&x.path) != k);
                list.push(compute(p, ProjectKind::Manual));
                sort(&mut list);
                list
            }
            None => build(&cfg),
        };
        *cache = Some(list.clone());
        Ok(list)
    })
    .await
}

/// 手动项目 → 从 manual 删除；扫描出的项目 → 加入 hidden。
#[tauri::command]
pub async fn projects_remove(path: String) -> Result<Vec<Project>, String> {
    blocking(move || {
        let mut cache = lock();
        let file = config::default_path()?;
        let mut cfg = config::load(&file)?;
        let p = config::remove(&mut cfg, &path)?;
        config::save(&file, &cfg)?;
        let list = match cache.take() {
            Some(mut list) => {
                let k = path::key(&p);
                list.retain(|x| path::key(&x.path) != k);
                list
            }
            None => build(&cfg),
        };
        *cache = Some(list.clone());
        Ok(list)
    })
    .await
}

fn lock() -> std::sync::MutexGuard<'static, Option<Vec<Project>>> {
    // 某次扫描 panic 过也别让整个模块从此不可用：缓存本身总是完整替换的
    CACHE.lock().unwrap_or_else(|e| e.into_inner())
}

async fn blocking<T, F>(f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| format!("projects 任务异常：{e}"))?
        .map_err(|e| format!("{e:#}"))
}

/// 按配置得到完整、排好序的项目列表。
pub(crate) fn build(cfg: &ProjectsConfig) -> Vec<Project> {
    let hidden: HashSet<String> = cfg
        .hidden
        .iter()
        .filter_map(|h| path::normalize(h).ok())
        .map(|h| path::key(&h))
        .collect();

    let mut found: Vec<(String, ProjectKind)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    // 手动项目优先占位：同一目录既是手动又能被扫到时，以手动为准（kind = manual）。
    // 目录不存在也照样列出来，好让用户能在界面上把它删掉。
    for m in &cfg.manual {
        if let Ok(p) = path::normalize(m) {
            if seen.insert(path::key(&p)) {
                found.push((p, ProjectKind::Manual));
            }
        }
    }
    for r in &cfg.roots {
        let Ok(r) = path::normalize(r) else { continue };
        if !Path::new(&r).is_dir() {
            continue;
        }
        for (p, kind) in scan::discover(&r, &hidden) {
            // 根目录互相嵌套时同一项目只算一次
            if seen.insert(path::key(&p)) {
                found.push((p, kind));
            }
        }
    }

    let mut list = par_map(found, |(p, kind)| compute(p, kind));
    sort(&mut list);
    list
}

fn compute(path: String, kind: ProjectKind) -> Project {
    let dir = Path::new(&path);
    Project {
        name: path::file_name(&path),
        last_modified: mtime::last_modified(dir),
        git_branch: mtime::git_branch(dir),
        has_makefile: dir.join("Makefile.toml").is_file(),
        kind,
        path,
    }
}

/// 最近修改倒序，取不到时间的排最后；同时间按名字、再按路径，保证稳定。
pub(crate) fn sort(list: &mut [Project]) {
    list.sort_by(|a, b| {
        b.last_modified
            .cmp(&a.last_modified)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| path::key(&a.path).cmp(&path::key(&b.path)))
    });
}

/// 有界并行 map，结果保持输入顺序。每个项目要起两个 git 进程 + stat，时间几乎全花在
/// 等进程启动 / IO 上，所以线程数不跟 CPU 数走，固定封顶 16（= 同时最多 32 个 git），
/// 免得一次拉起上百个进程。D:\git 46 个项目实测见交付说明。
const MAX_WORKERS: usize = 16;

fn par_map<T, R, F>(items: Vec<T>, f: F) -> Vec<R>
where
    T: Send,
    R: Send,
    F: Fn(T) -> R + Sync,
{
    let n = items.len();
    if n <= 1 {
        return items.into_iter().map(f).collect();
    }
    let workers = MAX_WORKERS.min(n);
    let inputs: Vec<Mutex<Option<T>>> = items.into_iter().map(|t| Mutex::new(Some(t))).collect();
    let outputs: Vec<Mutex<Option<R>>> = (0..n).map(|_| Mutex::new(None)).collect();
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= n {
                    break;
                }
                let item = inputs[i].lock().unwrap().take().unwrap();
                let r = f(item);
                *outputs[i].lock().unwrap() = Some(r);
            });
        }
    });
    outputs
        .into_iter()
        .map(|m| m.into_inner().unwrap().unwrap())
        .collect()
}

#[cfg(test)]
mod tests;
