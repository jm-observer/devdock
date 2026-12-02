//! `%APPDATA%\devdock\projects.json` 的读写与增删规则（纯逻辑，文件路径由调用方给）。

use super::{path, scan};
use crate::model::ProjectsConfig;
use anyhow::{ensure, Context, Result};
use std::fs;
use std::path::{Path, PathBuf};

pub fn default_path() -> Result<PathBuf> {
    Ok(dirs::config_dir()
        .context("找不到 %APPDATA%")?
        .join("devdock")
        .join("projects.json"))
}

/// 文件不存在 → 空配置；内容坏了 → 报错（不静默覆盖用户的配置）。
pub fn load(file: &Path) -> Result<ProjectsConfig> {
    match fs::read_to_string(file) {
        Ok(s) => serde_json::from_str(&s).with_context(|| format!("解析 {} 失败", file.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(ProjectsConfig::default()),
        Err(e) => Err(e).with_context(|| format!("读取 {} 失败", file.display())),
    }
}

/// 先写临时文件再 rename，写一半崩了不至于留下半截 JSON。
pub fn save(file: &Path, cfg: &ProjectsConfig) -> Result<()> {
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir).with_context(|| format!("创建 {} 失败", dir.display()))?;
    }
    let tmp = file.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_string_pretty(cfg)?)
        .with_context(|| format!("写入 {} 失败", tmp.display()))?;
    fs::rename(&tmp, file).with_context(|| format!("替换 {} 失败", file.display()))
}

fn contains(list: &[String], key: &str) -> bool {
    list.iter().any(|p| path::key(p) == key)
}

fn existing_dir(input: &str) -> Result<String> {
    let p = path::normalize(input)?;
    ensure!(Path::new(&p).is_dir(), "不是目录或不存在：{p}");
    Ok(p)
}

/// 返回规范化后的根目录。已存在则不重复加。
pub fn add_root(cfg: &mut ProjectsConfig, input: &str) -> Result<String> {
    let p = existing_dir(input)?;
    if !contains(&cfg.roots, &path::key(&p)) {
        cfg.roots.push(p.clone());
    }
    Ok(p)
}

/// 返回规范化后的项目路径。顺带从 hidden 里拿掉（用户显式要它）。
pub fn add_manual(cfg: &mut ProjectsConfig, input: &str) -> Result<String> {
    let p = existing_dir(input)?;
    let k = path::key(&p);
    if !contains(&cfg.manual, &k) {
        cfg.manual.push(p.clone());
    }
    cfg.hidden.retain(|h| path::key(h) != k);
    Ok(p)
}

/// 手动项目 → 从 manual 删除；扫描出的项目 → 加入 hidden。两者都是（手动加了一个本来
/// 就会被扫到的目录）则两件都做，否则删完它又从扫描里冒出来。返回规范化后的路径。
pub fn remove(cfg: &mut ProjectsConfig, input: &str) -> Result<String> {
    let p = path::normalize(input)?;
    let k = path::key(&p);
    let before = cfg.manual.len();
    cfg.manual.retain(|m| path::key(m) != k);
    let was_manual = cfg.manual.len() != before;
    let scanned = cfg.roots.iter().any(|r| {
        path::normalize(r)
            .map(|r| scan::would_discover(&r, &p))
            .unwrap_or(false)
    });
    if (scanned || !was_manual) && !contains(&cfg.hidden, &k) {
        cfg.hidden.push(p.clone());
    }
    Ok(p)
}
