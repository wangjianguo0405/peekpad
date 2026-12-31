//! 首页数据：文件条目收集、分类过滤、排序与显示的标签/单位格式化（非 UI 层）。

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use chrono::Datelike;

use crate::app::{HomeSortKey, Peekpad, WelcomeCategory, WelcomeList};
use crate::i18n::{t, t_fmt};
use super::tree::{TREE_SEARCH_MAX_DEPTH, TREE_SEARCH_MAX_RESULTS};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct EntryRow {
    pub(crate) path: PathBuf,
    pub(crate) name: String,
    pub(crate) is_dir: bool,
    pub(crate) missing: bool,
    pub(crate) kind: String,
    pub(crate) modified: String,
    pub(crate) size: String,
    pub(crate) modified_ts: Option<SystemTime>,
    pub(crate) size_bytes: Option<u64>,
}

pub(crate) fn collect_entries(app: &Peekpad, query: &str) -> Vec<EntryRow> {
    app.welcome_entries_error.set(false);
    let mut rows = if let Some(folder) = &app.welcome_folder {
        let mut dirs: Vec<EntryRow> = Vec::new();
        let mut files: Vec<EntryRow> = Vec::new();
        let trimmed = query.trim();
        let mut paths: Vec<PathBuf> = Vec::new();
        if trimmed.is_empty() {
            match std::fs::read_dir(folder) {
                Ok(read) => {
                    for entry in read.flatten() {
                        let path = entry.path();
                        let name = entry.file_name().to_string_lossy().into_owned();
                        let meta = entry.metadata().ok();
                        let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
                        if !is_dir && !is_home_file(&name) {
                            continue;
                        }
                        paths.push(path);
                    }
                }
                Err(_) => app.welcome_entries_error.set(true),
            }
        } else {
            // 首页搜索：在文件夹下方递归查找匹配的文件夹与工作簿（同 SheetLens search_directory）。
            let mut budget = 4096usize;
            walk_entries(
                folder,
                folder,
                &trimmed.to_lowercase(),
                0,
                &mut budget,
                &mut paths,
            );
            paths.sort_by(|a, b| {
                let a_dir = a.is_dir();
                let b_dir = b.is_dir();
                b_dir.cmp(&a_dir).then_with(|| {
                    let an = a.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
                    let bn = b.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
                    an.cmp(&bn)
                })
            });
        }
        for path in paths {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string());
            let meta = std::fs::metadata(&path).ok();
            let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
            let modified_ts = meta.as_ref().and_then(|m| m.modified().ok());
            let size_bytes = if is_dir { None } else { meta.as_ref().map(|m| m.len()) };
            let row = EntryRow {
                kind: kind_label(&name, is_dir),
                modified: modified_label(modified_ts),
                size: size_label(size_bytes),
                path,
                name,
                is_dir,
                missing: false,
                modified_ts,
                size_bytes,
            };
            if is_dir {
                dirs.push(row);
            } else {
                files.push(row);
            }
        }
        dirs.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        files.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        dirs.extend(files);
        dirs
    } else {
        let source = match app.welcome_list {
            WelcomeList::Recent => &app.recents,
            WelcomeList::Pinned => &app.pinned_files,
        };
        source
            .iter()
            .map(|path| {
                let meta = std::fs::metadata(path).ok();
                let name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.display().to_string());
                let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
                let modified_ts = meta.as_ref().and_then(|m| m.modified().ok());
                let size_bytes = if is_dir { None } else { meta.as_ref().map(|m| m.len()) };
                EntryRow {
                    kind: kind_label(&name, is_dir),
                    name,
                    is_dir,
                    missing: meta.is_none(),
                    modified: modified_label(modified_ts),
                    size: size_label(size_bytes),
                    path: path.clone(),
                    modified_ts,
                    size_bytes,
                }
            })
            .collect()
    };

    let category = app.welcome_category;
    let query = query.trim().to_lowercase();
    rows.retain(|row| {
        if !row.is_dir {
            let keep = match category {
                WelcomeCategory::All => true,
                WelcomeCategory::Sheets => is_sheet_name(&row.name),
                WelcomeCategory::Markdown => is_markdown_name(&row.name),
                WelcomeCategory::Html => is_html_name(&row.name),
            };
            if !keep {
                return false;
            }
        }
        if !query.is_empty() && !row.name.to_lowercase().contains(&query) {
            return false;
        }
        true
    });
    // Recent and pinned lists keep their own order: recents are newest-opened
    // first and pinned files most-recently-pinned first. Only a browsed folder
    // is sorted by the clicked column.
    if app.welcome_folder.is_some() {
        rows.sort_by(|a, b| compare_entries(a, b, app.home_sort_key, app.home_sort_desc));
    }
    rows
}

fn compare_entries(a: &EntryRow, b: &EntryRow, key: HomeSortKey, desc: bool) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    if a.is_dir != b.is_dir {
        return if a.is_dir { Ordering::Less } else { Ordering::Greater };
    }
    let name_asc = || a.name.to_lowercase().cmp(&b.name.to_lowercase());
    let primary = match key {
        HomeSortKey::Name => {
            let ord = name_asc();
            if desc { ord.reverse() } else { ord }
        }
        HomeSortKey::Kind => {
            let ord = a.kind.to_lowercase().cmp(&b.kind.to_lowercase());
            if desc { ord.reverse() } else { ord }
        }
        HomeSortKey::Modified => match (a.modified_ts, b.modified_ts) {
            (Some(x), Some(y)) => {
                let ord = x.cmp(&y);
                if desc { ord.reverse() } else { ord }
            }
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        },
        HomeSortKey::Size => match (a.size_bytes, b.size_bytes) {
            (Some(x), Some(y)) => {
                let ord = x.cmp(&y);
                if desc { ord.reverse() } else { ord }
            }
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        },
    };
    primary.then_with(name_asc)
}

pub(crate) fn is_sheet_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    [".xlsx", ".xlsm", ".xlsb", ".xls", ".ods"]
        .iter()
        .any(|ext| lower.ends_with(ext))
}

/// 与 peekpad-core 的 Markdown 扩展名识别一致（md / markdown / mdown / mkd / mkdn）。
pub(crate) fn is_markdown_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    [".md", ".markdown", ".mdown", ".mkd", ".mkdn"]
        .iter()
        .any(|ext| lower.ends_with(ext))
}

/// HTML 文件扩展名（html / htm / xhtml）。
pub(crate) fn is_html_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    [".html", ".htm", ".xhtml"]
        .iter()
        .any(|ext| lower.ends_with(ext))
}

/// 文件夹浏览和递归搜索里列出的可查看文件：工作簿、Markdown、HTML。
pub(crate) fn is_home_file(name: &str) -> bool {
    is_sheet_name(name) || is_markdown_name(name) || is_html_name(name)
}

/// 首页详情表“种类”列：文件夹与各查看格式的显示名。
fn kind_label(name: &str, is_dir: bool) -> String {
    if is_dir {
        return t("welcome.folderLabel");
    }
    if is_sheet_name(name) {
        return t("welcome.kindWorkbook");
    }
    if is_markdown_name(name) {
        return t("welcome.kindMarkdown");
    }
    if is_html_name(name) {
        return t("welcome.kindHtml");
    }
    let lower = name.to_lowercase();
    if lower.ends_with(".pdf") {
        return t("welcome.kindPdf");
    }
    if [".png", ".jpg", ".jpeg", ".gif", ".webp", ".bmp"]
        .iter()
        .any(|ext| lower.ends_with(ext))
    {
        return t("welcome.kindImage");
    }
    t("welcome.kindFile")
}

fn modified_label(time: Option<SystemTime>) -> String {
    let Some(time) = time else {
        return "—".to_owned();
    };
    let dt: chrono::DateTime<chrono::Local> = time.into();
    t_fmt(
        "welcome.date",
        &[&dt.year().to_string(), &dt.month().to_string(), &dt.day().to_string()],
    )
}

fn size_label(bytes: Option<u64>) -> String {
    let Some(bytes) = bytes else {
        return "—".to_owned();
    };
    if bytes >= 1_000_000 {
        format!("{:.1} MB", bytes as f64 / 1_000_000.0)
    } else if bytes >= 1_000 {
        format!("{:.1} KB", bytes as f64 / 1_000.0)
    } else {
        format!("{bytes} B")
    }
}

/// 递归查找匹配名称的文件夹与工作簿（预算与深度上限同 SheetLens `search_directory`）。
fn walk_entries(
    dir: &Path,
    _root: &Path,
    needle: &str,
    depth: usize,
    budget: &mut usize,
    out: &mut Vec<PathBuf>,
) {
    if *budget == 0 || depth > TREE_SEARCH_MAX_DEPTH || out.len() >= TREE_SEARCH_MAX_RESULTS {
        return;
    }
    *budget -= 1;
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<(bool, String, PathBuf)> = Vec::new();
    for entry in read.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        entries.push((meta.is_dir(), name, entry.path()));
    }
    entries.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
    for (is_dir, name, path) in entries {
        if out.len() >= TREE_SEARCH_MAX_RESULTS {
            break;
        }
        if is_dir {
            if name.to_lowercase().contains(needle) {
                out.push(path.clone());
            }
            walk_entries(&path, _root, needle, depth + 1, budget, out);
        } else if is_sheet_name(&name) && name.to_lowercase().contains(needle) {
            out.push(path);
        }
    }
}
