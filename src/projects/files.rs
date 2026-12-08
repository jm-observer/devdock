use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use anyhow::{bail, Context};
use serde::Serialize;
use walkdir::WalkDir;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileMatch {
    project_path: String,
    path: String,
    relative_path: String,
}

#[tauri::command]
pub async fn project_find_files(
    roots: Vec<String>,
    query: String,
) -> Result<Vec<FileMatch>, String> {
    super::blocking(move || Ok(find_files(&roots, &query))).await
}

fn find_files(roots: &[String], query: &str) -> Vec<FileMatch> {
    const LIMIT: usize = 100;
    let query = query.trim().trim_matches('"').replace('\\', "/");
    let query = query.trim_start_matches("./");
    if query.is_empty() {
        return Vec::new();
    }
    if !query.contains('/') {
        return find_by_name(roots, &query.to_lowercase(), LIMIT);
    }
    let mut exact = Vec::new();
    for root in roots {
        let path = Path::new(query);
        let mut relative = path.components();
        if path.is_absolute()
            && !Path::new(root).components().all(|component| {
                relative.next().is_some_and(|part| {
                    part.as_os_str().to_string_lossy().to_lowercase()
                        == component.as_os_str().to_string_lossy().to_lowercase()
                })
            })
        {
            continue;
        }
        let relative = relative.as_path();
        if relative
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
        {
            let path = Path::new(root).join(relative);
            if path.is_file() {
                exact.push(file_match(root, &path, relative));
            }
        }
        if exact.len() == LIMIT {
            break;
        }
    }
    exact
}

const INDEX_TTL: Duration = Duration::from_secs(30);
const INDEX_FILE_LIMIT: usize = 150_000;

struct IndexedFile {
    name: String,
    relative: PathBuf,
}

struct ProjectIndex {
    scanned_at: Instant,
    files: Arc<Vec<IndexedFile>>,
}

static FILE_INDEXES: LazyLock<Mutex<HashMap<String, ProjectIndex>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn indexed_files(root: &str, refresh: bool) -> (Arc<Vec<IndexedFile>>, bool) {
    if !refresh {
        let indexes = FILE_INDEXES.lock().unwrap();
        if let Some(index) = indexes
            .get(root)
            .filter(|index| index.scanned_at.elapsed() < INDEX_TTL)
        {
            return (Arc::clone(&index.files), true);
        }
    }

    let files: Vec<_> = WalkDir::new(root)
        .min_depth(1)
        .into_iter()
        .filter_entry(|entry| {
            entry.depth() == 0
                || !entry.file_type().is_dir()
                || !super::scan::skip_dir(&entry.file_name().to_string_lossy())
        })
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file())
        .filter_map(|entry| {
            Some(IndexedFile {
                name: entry.file_name().to_string_lossy().to_lowercase(),
                relative: entry.path().strip_prefix(root).ok()?.to_path_buf(),
            })
        })
        .collect();
    let files = Arc::new(files);
    let mut indexes = FILE_INDEXES.lock().unwrap();
    indexes.retain(|key, index| key != root && index.scanned_at.elapsed() < INDEX_TTL);
    let cached_files: usize = indexes.values().map(|index| index.files.len()).sum();
    if cached_files + files.len() <= INDEX_FILE_LIMIT && indexes.len() < 128 {
        indexes.insert(
            root.to_owned(),
            ProjectIndex {
                scanned_at: Instant::now(),
                files: Arc::clone(&files),
            },
        );
    }
    (files, false)
}

fn name_matches(
    root: &str,
    files: &[IndexedFile],
    query: &str,
    limit: usize,
) -> (Vec<FileMatch>, Vec<FileMatch>) {
    let mut exact = Vec::new();
    let mut partial = Vec::new();
    for file in files {
        let results = if file.name == query {
            &mut exact
        } else if file.name.contains(query) && partial.len() < limit {
            &mut partial
        } else {
            continue;
        };
        let path = Path::new(root).join(&file.relative);
        if path.is_file() {
            results.push(file_match(root, &path, &file.relative));
        }
        if exact.len() == limit {
            break;
        }
    }
    (exact, partial)
}

fn find_by_name(roots: &[String], query: &str, limit: usize) -> Vec<FileMatch> {
    let mut results = super::par_map(roots.to_vec(), |root| {
        let (files, cached) = indexed_files(&root, false);
        let (exact, partial) = name_matches(&root, &files, query, limit);
        (root, cached, exact, partial)
    });
    // 新文件可能还不在缓存中。整词或部分文件名都没有命中时，只重扫缓存命中的目录。
    if results
        .iter()
        .all(|(_, _, exact, partial)| exact.is_empty() && partial.is_empty())
    {
        let cached_roots = results
            .into_iter()
            .filter_map(|(root, cached, _, _)| cached.then_some(root))
            .collect();
        results = super::par_map(cached_roots, |root| {
            let (files, _) = indexed_files(&root, true);
            let (exact, partial) = name_matches(&root, &files, query, limit);
            (root, false, exact, partial)
        });
    }

    let mut exact = Vec::new();
    let mut partial = Vec::new();
    for (_, _, project_exact, project_partial) in results {
        exact.extend(project_exact);
        partial.extend(project_partial);
    }
    exact.extend(partial);
    exact.truncate(limit);
    exact
}

fn file_match(root: &str, path: &Path, relative: &Path) -> FileMatch {
    FileMatch {
        project_path: root.to_owned(),
        path: super::path::normalize_abs(&path.to_string_lossy()),
        relative_path: relative.to_string_lossy().into_owned(),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    name: String,
    path: String,
    is_dir: bool,
}

#[tauri::command]
pub async fn project_files(path: String) -> Result<Vec<FileEntry>, String> {
    super::blocking(move || {
        let mut entries = Vec::new();
        for entry in fs::read_dir(&path).with_context(|| format!("无法读取目录 {path}"))? {
            let entry = entry?;
            entries.push(FileEntry {
                is_dir: entry.path().is_dir(),
                path: entry.path().to_string_lossy().into_owned(),
                name: entry.file_name().to_string_lossy().into_owned(),
            });
        }
        entries.sort_by_cached_key(|e| (!e.is_dir, e.name.to_lowercase()));
        Ok(entries)
    })
    .await
}

#[tauri::command]
pub async fn project_read_file(path: String) -> Result<String, String> {
    super::blocking(move || {
        let bytes = read_preview(&path)?;
        if bytes.contains(&0) {
            bail!("无法预览二进制文件");
        }
        String::from_utf8(bytes).context("无法预览非 UTF-8 文本")
    })
    .await
}

#[tauri::command]
pub async fn project_read_image(path: String) -> Result<tauri::ipc::Response, String> {
    super::blocking(move || {
        let extension = std::path::Path::new(&path)
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("");
        if !matches!(
            extension.to_ascii_lowercase().as_str(),
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "avif"
        ) {
            bail!("无法预览此图片格式");
        }
        let bytes = read_preview(&path)?;
        Ok(tauri::ipc::Response::new(bytes))
    })
    .await
}

fn read_preview(path: &str) -> anyhow::Result<Vec<u8>> {
    const MAX_BYTES: u64 = 4 * 1024 * 1024;
    let file = fs::File::open(path).with_context(|| format!("无法打开 {path}"))?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        bail!("文件超过 4 MiB，无法预览");
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_ignored_directories_only_when_indexing_file_names() {
        let temp = tempfile::tempdir().unwrap();
        let roots = [temp.path().to_string_lossy().into_owned()];
        for folder in ["target", "node_modules", ".git", "docs"] {
            fs::create_dir(temp.path().join(folder)).unwrap();
            fs::write(temp.path().join(folder).join("notes.md"), "").unwrap();
        }
        let results = find_files(&roots, "notes.md");
        assert_eq!(results.len(), 1);
        assert_eq!(
            Path::new(&results[0].relative_path),
            Path::new("docs/notes.md")
        );
        assert_eq!(find_files(&roots, "target/notes.md").len(), 1);
    }

    #[test]
    fn reuses_file_index_and_refreshes_it_on_a_miss() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().to_string_lossy().into_owned();
        let original = temp.path().join("original.md");
        fs::write(&original, "").unwrap();
        let (first, cached) = indexed_files(&root, false);
        assert!(!cached);
        let (second, cached) = indexed_files(&root, false);
        assert!(cached && Arc::ptr_eq(&first, &second));

        fs::remove_file(original).unwrap();
        fs::write(temp.path().join("new.md"), "").unwrap();
        assert!(find_files(std::slice::from_ref(&root), "original.md").is_empty());
        let found = find_files(&[root], "new.md");
        assert_eq!(found[0].relative_path, "new.md");
    }

    #[test]
    fn finds_another_projects_file_by_name_relative_path_and_absolute_path() {
        let temp = tempfile::tempdir().unwrap();
        let first = temp.path().join("devdock");
        let second = temp.path().join("zero");
        let docs = second.join("docs").join("2026-12-08-g10-direct-agent");
        fs::create_dir(&first).unwrap();
        fs::create_dir_all(&docs).unwrap();
        let file = docs.join("g10-direct-agent.md");
        fs::write(&file, "test").unwrap();
        let roots = [
            first.to_string_lossy().into_owned(),
            second.to_string_lossy().into_owned(),
        ];

        for query in [
            "g10-direct-agent.md",
            "docs/2026-12-08-g10-direct-agent/g10-direct-agent.md",
            &file.to_string_lossy(),
        ] {
            let results = find_files(&roots, query);
            assert_eq!(results.len(), 1, "{query}");
            assert_eq!(results[0].project_path, roots[1]);
            assert_eq!(
                results[0].path,
                super::super::path::normalize_abs(&file.to_string_lossy())
            );
        }
    }
}
