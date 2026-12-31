//! 文件树数据模型：目录读取、异步节点状态、展开行收集、递归搜索与搜索树归并（非 UI 层）。

use std::path::{Path, PathBuf};

pub(crate) fn tree_root_label(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// 文件树搜索、首页文件夹搜索的预算（同 SheetLens `MAX_SEARCH_DIRS` / `MAX_SEARCH_RESULTS` /
/// `MAX_SEARCH_DEPTH`，`command.rs`）。
pub(crate) const TREE_SEARCH_MAX_DIRS: usize = 5_000;
pub(crate) const TREE_SEARCH_MAX_RESULTS: usize = 200;
pub(crate) const TREE_SEARCH_MAX_DEPTH: usize = 12;

/// 文件树里一个文件夹的一项（同 SheetLens `DirEntry`）。
#[derive(Clone, Debug)]
pub struct TreeEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
}

/// 文件树一个文件夹的读取状态（同 SheetLens FileTreeModel `Node`）：
/// 正在读取 / 读取失败 / 已读到的列表。
#[derive(Clone, Debug)]
pub enum TreeNode {
    Loading,
    Error,
    Ready(Vec<TreeEntry>),
}

/// 文件树搜索命中的工作簿（同 SheetLens `FoundFile`）：路径、所属根、相对根的文件夹与文件名。
#[derive(Clone, Debug)]
pub struct TreeSearchHit {
    pub path: PathBuf,
    pub root: PathBuf,
    pub folder: String,
    pub name: String,
}

/// 搜索结果按树形归并的一个节点（对应 SheetLens `SearchNode`）：经过的文件夹与命中的工作簿。
#[derive(Default)]
pub(crate) struct SearchNode {
    pub folders: Vec<(String, SearchNode)>,
    pub files: Vec<TreeSearchHit>,
}

/// 列出文件夹一层：列出全部文件夹与文件，按 Explorer 顺序（文件夹在前，各自按名称大小写不敏感排序；
/// 与 SheetLens `list_directory` 的排序一致，但不按扩展名过滤）。
pub fn list_tree_directory(path: &Path) -> Result<Vec<TreeEntry>, String> {
    let read = std::fs::read_dir(path).map_err(|error| error.to_string())?;
    let mut out: Vec<TreeEntry> = Vec::new();
    for entry in read.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let is_dir = meta.is_dir();
        out.push(TreeEntry {
            path: entry.path(),
            name,
            is_dir,
        });
    }
    out.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(out)
}

/// 在后台线程读取一个文件夹（`TreeNode::Ready` / `TreeNode::Error`）。
pub fn read_tree_node(path: &Path) -> TreeNode {
    match list_tree_directory(path) {
        Ok(entries) => TreeNode::Ready(entries),
        Err(_) => TreeNode::Error,
    }
}

/// 文件树搜索（同 SheetLens `search_tree`）：命中名称包含关键字的文件，按所在文件夹、再按名称排序。
pub(crate) fn tree_search_results(roots: &[PathBuf], query: &str) -> Vec<TreeSearchHit> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }
    let mut results = Vec::new();
    let mut budget = TREE_SEARCH_MAX_DIRS;
    for root in roots {
        walk_for_files(root, root, &needle, 0, &mut budget, &mut results);
        if budget == 0 || results.len() >= TREE_SEARCH_MAX_RESULTS {
            break;
        }
    }
    results.sort_by(|a, b| {
        a.folder
            .to_lowercase()
            .cmp(&b.folder.to_lowercase())
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    results.truncate(TREE_SEARCH_MAX_RESULTS);
    results
}

fn walk_for_files(
    root: &Path,
    dir: &Path,
    needle: &str,
    depth: usize,
    budget: &mut usize,
    out: &mut Vec<TreeSearchHit>,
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
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        entries.push((meta.is_dir(), name, entry.path()));
    }
    entries.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
    for (is_dir, name, path) in entries {
        if *budget == 0 || out.len() >= TREE_SEARCH_MAX_RESULTS {
            break;
        }
        if is_dir {
            // 隐藏目录（.git 等）不递归：会占满搜索预算。
            if name.starts_with('.') {
                continue;
            }
            walk_for_files(root, &path, needle, depth + 1, budget, out);
        } else if name.to_lowercase().contains(needle) {
            let folder = path
                .parent()
                .map(|parent| {
                    let text = parent
                        .strip_prefix(root)
                        .ok()
                        .map(|rel| rel.display().to_string())
                        .unwrap_or_else(|| parent.display().to_string());
                    text.trim_start_matches(['\\', '/']).to_owned()
                })
                .unwrap_or_default();
            out.push(TreeSearchHit {
                path,
                root: root.to_path_buf(),
                folder,
                name,
            });
        }
    }
}

/// 把扁平的搜索命中还原成“根 → 文件夹 → 工作簿”的树（对应 SheetLens `pruneToTree`），
/// 保留命中列表里的顺序。
pub(crate) fn prune_search_tree(
    results: &[TreeSearchHit],
) -> std::collections::BTreeMap<PathBuf, SearchNode> {
    let mut by_root: std::collections::BTreeMap<PathBuf, SearchNode> =
        std::collections::BTreeMap::new();
    for file in results {
        let mut node = by_root.entry(file.root.clone()).or_default();
        for part in file.folder.split(['\\', '/']).filter(|part| !part.is_empty()) {
            let at = match node.folders.iter().position(|(name, _)| name == part) {
                Some(at) => at,
                None => {
                    node.folders.push((part.to_owned(), SearchNode::default()));
                    node.folders.len() - 1
                }
            };
            node = &mut node.folders[at].1;
        }
        node.files.push(file.clone());
    }
    by_root
}

/// 搜索结果树里一个文件夹的完整路径（与根/上级名称拼出；同 SheetLens `childKey`）。
pub(crate) fn tree_child_key(base: &Path, name: &str) -> PathBuf {
    let text = base.to_string_lossy();
    let sep = if text.ends_with('\\') || text.ends_with('/') {
        ""
    } else if text.contains('\\') {
        "\\"
    } else {
        "/"
    };
    PathBuf::from(format!("{text}{sep}{name}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("peekpad-welcome-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("alpha").join("beta")).unwrap();
        std::fs::create_dir_all(dir.join("Gamma")).unwrap();
        std::fs::write(dir.join("top.txt"), "x").unwrap();
        std::fs::write(dir.join("alpha").join("notes.txt"), "x").unwrap();
        std::fs::write(dir.join("alpha").join("beta").join("deep.xlsx"), "x").unwrap();
        dir
    }

    #[test]
    fn tree_search_finds_files_under_roots_with_relative_folder() {
        let root = fixture("search");
        // 文件树搜索命中任意扩展名的文件（不再局限于工作簿）
        let results = tree_search_results(std::slice::from_ref(&root), "NOTES");
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].name, "notes.txt");
        assert_eq!(results[0].folder, "alpha");
        let top = tree_search_results(std::slice::from_ref(&root), "top");
        assert_eq!(top.len(), 1);
        assert_eq!(top[0].folder, "");

        let deep = tree_search_results(std::slice::from_ref(&root), "deep");
        assert_eq!(deep.len(), 1);
        assert_eq!(deep[0].path, root.join("alpha").join("beta").join("deep.xlsx"));
        assert_eq!(deep[0].root, root);
        assert_eq!(deep[0].folder, "alpha\\beta");
        assert_eq!(deep[0].name, "deep.xlsx");

        assert!(tree_search_results(std::slice::from_ref(&root), "  ").is_empty());
        assert!(tree_search_results(std::slice::from_ref(&root), "zzz").is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn search_tree_prunes_hits_into_folders() {
        let root = PathBuf::from("/work");
        let hit = |folder: &str, name: &str| TreeSearchHit {
            path: root.join(folder).join(name),
            root: root.clone(),
            folder: folder.to_owned(),
            name: name.to_owned(),
        };
        let hits = vec![hit("a\\b", "one.xlsx"), hit("a", "two.xlsx"), hit("c", "three.xlsx")];
        let tree = prune_search_tree(&hits);
        let node = tree.get(&root).expect("root node");
        let names: Vec<&str> = node.folders.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, vec!["a", "c"]);
        let a = &node.folders[0].1;
        // a 自己的命中在前，a/b 里的一层
        assert_eq!(a.files.len(), 1);
        assert_eq!(a.files[0].name, "two.xlsx");
        assert_eq!(a.folders[0].0, "b");
        assert_eq!(a.folders[0].1.files[0].name, "one.xlsx");
        assert_eq!(tree_child_key(&root, "a"), PathBuf::from("/work/a"));
    }
}
