//! 多窗口共享的工作簿 Store（对应 SheetLens `state.rs` 的 `Store` / `Held` / `release_window`）。
//!
//! 按路径保存已解析的工作簿共享句柄，并记录还开着它标签的窗口集合（所有者）：
//! 同一工作簿在各窗口读到的是同一份解析结果，最后一个所有者放手时才释放。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use gpui::{App, Global, Subscription, WindowId};
use peekpad_core::{Document, SharedBook};

/// 一个打开的工作簿和还持有它标签的窗口（同 SheetLens `Held`）。
pub struct Held {
    pub book: SharedBook,
    pub owners: HashSet<WindowId>,
}

/// 打开的工作簿，按路径索引（同 SheetLens `Store`）。
#[derive(Default)]
pub struct SharedStore {
    held: HashMap<PathBuf, Held>,
    /// 窗口关闭时释放所有权的观察者订阅（必须保活，释放即反注册）。
    _window_closed: Option<Subscription>,
}

impl Global for SharedStore {}

impl SharedStore {
    /// 打开文件：同名工作簿已在 Store 里就直接共用同一份解析结果并登记本窗口为所有者
    /// （不重复解析）；否则解析新文档，工作簿放入 Store（其它类型文档不进 Store）。
    pub fn open(&mut self, path: &Path, window: WindowId) -> Result<Document, String> {
        if let Some(held) = self.held.get_mut(path) {
            held.owners.insert(window);
            return Ok(Document::Excel(held.book.clone()));
        }
        let doc = peekpad_core::open(path).map_err(|err| err.to_string())?;
        if let Document::Excel(book) = &doc {
            self.held.insert(
                path.to_path_buf(),
                Held {
                    book: book.clone(),
                    owners: HashSet::from([window]),
                },
            );
        }
        Ok(doc)
    }

    /// 重新读取：用磁盘上的新解析结果替换 Store 里的工作簿，并把 `window` 登记为所有者
    /// （同 SheetLens `open_workbook` 对已打开路径的替换）。
    pub fn replace(&mut self, path: &Path, window: WindowId, book: SharedBook) {
        match self.held.get_mut(path) {
            Some(held) => {
                held.book = book;
                held.owners.insert(window);
            }
            None => {
                self.held.insert(
                    path.to_path_buf(),
                    Held {
                        book,
                        owners: HashSet::from([window]),
                    },
                );
            }
        }
    }

    /// 关闭标签：去掉该窗口的所有权，没有所有者时释放工作簿（同 SheetLens `close_workbook`）。
    pub fn close(&mut self, path: &Path, window: WindowId) {
        let Some(held) = self.held.get_mut(path) else {
            return;
        };
        held.owners.remove(&window);
        if held.owners.is_empty() {
            self.held.remove(path);
        }
    }

    /// 窗口关闭（没逐个关标签）：释放它对这些工作簿的所有权（同 SheetLens `release_window`）。
    pub fn release_window(&mut self, window: WindowId) {
        self.held.retain(|_, held| {
            held.owners.remove(&window);
            !held.owners.is_empty()
        });
    }

    pub fn book(&self, path: &Path) -> Option<&SharedBook> {
        self.held.get(path).map(|held| &held.book)
    }

    pub fn owners(&self, path: &Path) -> Option<&HashSet<WindowId>> {
        self.held.get(path).map(|held| &held.owners)
    }

    pub fn len(&self) -> usize {
        self.held.len()
    }

    pub fn is_empty(&self) -> bool {
        self.held.is_empty()
    }
}

/// 确保 App 有共享 Store，并注册窗口关闭时释放所有权的观察者。
pub fn ensure_store(cx: &mut App) {
    if cx.has_global::<SharedStore>() {
        return;
    }
    cx.set_global(SharedStore::default());
    let subscription = cx.on_window_closed(|cx, window_id| {
        if cx.has_global::<SharedStore>() {
            cx.global_mut::<SharedStore>().release_window(window_id);
        }
    });
    cx.global_mut::<SharedStore>()._window_closed = Some(subscription);
}
