//! 工作表标签与侧栏的会话操作：多选、隐藏/取消隐藏、标签颜色、固定工作表。

use std::collections::HashSet;

use gpui::Context;
use peekpad_core::Document;

use crate::app::{OpenDoc, Peekpad};
use crate::theme;

impl Peekpad {
    /// 标签条上的一次点击（SheetLens `handleSheetClick`）：Ctrl 增/减组，Shift 取范围，
    /// 普通点击只选一个；被点击的表总是成为当前表。
    pub fn sheet_tab_click(&mut self, name: &str, ctrl: bool, shift: bool, cx: &mut Context<Self>) {
        let Some(doc) = self.active_doc_mut() else {
            return;
        };
        let OpenDoc { doc, excel, .. } = doc;
        let (Document::Excel(book), Some(state)) = (&mut *doc, excel.as_mut()) else {
            return;
        };
        let book_guard = book.borrow();
        let book = &*book_guard;
        let order = state.visible_sheet_names(book);
        let Some(at) = order.iter().position(|one| one == name) else {
            return;
        };
        if shift {
            let anchor = state
                .sheet_group
                .as_ref()
                .map(|(_, anchor)| anchor.clone())
                .filter(|anchor| order.contains(anchor))
                .unwrap_or_else(|| state.sheet.clone());
            let Some(from) = order.iter().position(|one| one == &anchor) else {
                return;
            };
            let (lo, hi) = if from <= at { (from, at) } else { (at, from) };
            state.sheet_group = Some((order[lo..=hi].to_vec(), anchor));
            state.select_sheet(name);
        } else if ctrl {
            let current: Vec<String> = state
                .sheet_group
                .as_ref()
                .map(|(names, _)| names.clone())
                .unwrap_or_else(|| vec![state.sheet.clone()]);
            let mut names: HashSet<String> = current
                .into_iter()
                .filter(|one| order.contains(one))
                .collect();
            if names.contains(name) {
                if names.len() == 1 {
                    return;
                }
                names.remove(name);
            } else {
                names.insert(name.to_owned());
            }
            let kept: Vec<String> = order
                .iter()
                .filter(|one| names.contains(*one))
                .cloned()
                .collect();
            let anchor = state
                .sheet_group
                .as_ref()
                .map(|(_, anchor)| anchor.clone())
                .filter(|anchor| kept.contains(anchor))
                .unwrap_or_else(|| name.to_owned());
            let next = if names.contains(name) {
                name.to_owned()
            } else {
                kept.last().cloned().unwrap_or_else(|| state.sheet.clone())
            };
            state.sheet_group = Some((kept, anchor));
            state.select_sheet(&next);
        } else {
            state.sheet_group = None;
            state.select_sheet(name);
        }
        cx.notify();
    }

    /// 隐藏给定的可见工作表；不会把标签条清空。当前表被隐藏时移到相邻的可见表。
    pub fn hide_sheets(&mut self, names: &[String], cx: &mut Context<Self>) {
        let Some(doc) = self.active_doc_mut() else {
            return;
        };
        let OpenDoc { doc, excel, .. } = doc;
        let (Document::Excel(book), Some(state)) = (&mut *doc, excel.as_mut()) else {
            return;
        };
        let book_guard = book.borrow();
        let book = &*book_guard;
        let visible: Vec<String> = state.visible_sheet_names(book);
        let hiding: HashSet<String> = names
            .iter()
            .filter(|name| visible.contains(name))
            .cloned()
            .collect();
        if hiding.is_empty() || hiding.len() >= visible.len() {
            state.sheet_group = None;
            cx.notify();
            return;
        }
        drop(book_guard);
        self.record_session_edit();
        let Some(doc) = self.active_doc_mut() else {
            return;
        };
        let OpenDoc { doc, excel, .. } = doc;
        let (Document::Excel(book), Some(state)) = (&mut *doc, excel.as_mut()) else {
            return;
        };
        let book_guard = book.borrow();
        let book = &*book_guard;
        for name in &hiding {
            state
                .sheet_hidden_overrides
                .insert(name.clone(), true);
        }
        let current = state.sheet.clone();
        if hiding.contains(&current) {
            let at = book
                .info
                .sheets
                .iter()
                .position(|sheet| sheet.name == current)
                .unwrap_or(0);
            let next = book
                .info
                .sheets
                .iter()
                .skip(at + 1)
                .find(|sheet| !state.is_sheet_hidden(sheet))
                .map(|sheet| sheet.name.clone())
                .or_else(|| {
                    book.info
                        .sheets
                        .iter()
                        .take(at)
                        .rev()
                        .find(|sheet| !state.is_sheet_hidden(sheet))
                        .map(|sheet| sheet.name.clone())
                });
            if let Some(next) = next {
                state.select_sheet(&next);
            }
        }
        state.sheet_group = None;
        cx.notify();
    }

    /// 从标签菜单或侧栏菜单执行“隐藏”：标签菜单在右键表属于多选组时隐藏整组，
    /// 侧栏只隐藏那一张（同 SheetLens 的 handleHideSheet / applySheetHidden）。
    pub fn hide_sheet_action(&mut self, sheet: &str, group_aware: bool, cx: &mut Context<Self>) {
        let names = if group_aware {
            self.active_doc()
                .and_then(|doc| doc.excel.as_ref())
                .and_then(|state| {
                    state.sheet_group.as_ref().and_then(|(names, _)| {
                        names
                            .iter()
                            .any(|one| one == sheet)
                            .then(|| names.clone())
                    })
                })
                .unwrap_or_else(|| vec![sheet.to_owned()])
        } else {
            vec![sheet.to_owned()]
        };
        self.hide_sheets(&names, cx);
    }

    /// 取消隐藏工作表；最后选中的一张成为当前表（同 SheetLens UnhideDialog）。
    pub fn unhide_sheets(&mut self, names: &[String], cx: &mut Context<Self>) {
        let is_excel = self.active_doc().is_some_and(|doc| {
            matches!(
                (&doc.doc, doc.excel.as_ref()),
                (Document::Excel(_), Some(_))
            )
        });
        if !is_excel {
            return;
        }
        self.record_session_edit();
        let Some(doc) = self.active_doc_mut() else {
            return;
        };
        let OpenDoc { doc, excel, .. } = doc;
        let (Document::Excel(_), Some(state)) = (&mut *doc, excel.as_mut()) else {
            return;
        };
        for name in names {
            state.sheet_hidden_overrides.insert(name.clone(), false);
        }
        state.sheet_group = None;
        if let Some(last) = names.last() {
            state.select_sheet(last);
        }
        cx.notify();
    }

    /// 标签拖动排序（SheetLens handleReorderSheets）：只重排可见工作表；
    /// 隐藏工作表保持原位，可见工作表按新顺序依次填回，不改动文件。
    pub fn reorder_sheets_visible(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        let Some(doc) = self.active_doc_mut() else {
            return;
        };
        let OpenDoc { doc, excel, .. } = doc;
        let (Document::Excel(book), Some(state)) = (&mut *doc, excel.as_mut()) else {
            return;
        };
        let mut book_guard = book.borrow_mut();
        let book = &mut *book_guard;
        let mut order: Vec<String> = state.visible_sheet_names(book);
        if from >= order.len() || to >= order.len() || from == to {
            return;
        }
        let moved = order.remove(from);
        order.insert(to, moved);
        let mut next = 0usize;
        let mut sheets = Vec::with_capacity(book.info.sheets.len());
        for sheet in &book.info.sheets {
            if state.is_sheet_hidden(sheet) {
                sheets.push(sheet.clone());
            } else {
                let name = &order[next];
                next += 1;
                if let Some(found) = book.info.sheets.iter().find(|one| &one.name == name) {
                    sheets.push(found.clone());
                } else {
                    sheets.push(sheet.clone());
                }
            }
        }
        book.info.sheets = sheets;
        state.sheet_group = None;
        cx.notify();
    }

    /// 设置标签颜色；`None` 移除会话颜色，回到文件里的 tabColor。
    pub fn apply_tab_color(
        &mut self,
        sheet: &str,
        color: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if let Some(value) = &color {
            if theme::parse_hex(value).is_some() {
                self.remember_recent_color(value);
            }
        }
        if self
            .active_doc()
            .and_then(|doc| doc.excel.as_ref())
            .is_some()
        {
            self.record_session_edit();
        }
        if let Some(doc) = self.active_doc_mut() {
            if let Some(state) = doc.excel.as_mut() {
                match color {
                    Some(value) => {
                        state.sheet_colors.insert(sheet.to_owned(), value);
                    }
                    None => {
                        state.sheet_colors.remove(sheet);
                    }
                }
            }
        }
        cx.notify();
    }

    /// 固定/取消固定侧栏工作表列表里的某张表（按工作簿路径记住）。
    pub fn toggle_sheet_pin(&mut self, sheet: &str, cx: &mut Context<Self>) {
        let Some(path) = self.active_doc().map(|doc| doc.path.clone()) else {
            return;
        };
        self.toggle_sheet_pin_for(&path, sheet);
        cx.notify();
    }

    pub fn toggle_sheet_pin_for(&mut self, path: &std::path::Path, sheet: &str) {
        let key = workbook_key(path);
        let pins = self.sheet_pins.entry(key).or_default();
        if let Some(index) = pins.iter().position(|one| one == sheet) {
            pins.remove(index);
        } else {
            pins.insert(0, sheet.to_owned());
        }
        if pins.is_empty() {
            self.sheet_pins.remove(&workbook_key(path));
        }
        self.save_session();
    }

    pub fn pinned_sheets_for(&self, path: &std::path::Path) -> Vec<String> {
        self.sheet_pins
            .get(&workbook_key(path))
            .cloned()
            .unwrap_or_default()
    }

    pub fn set_pinned_sheets_for(&mut self, path: &std::path::Path, names: Vec<String>) {
        if names.is_empty() {
            self.sheet_pins.remove(&workbook_key(path));
        } else {
            self.sheet_pins.insert(workbook_key(path), names);
        }
        self.save_session();
    }
}

/// 工作簿路径的键：Windows 路径大小写不敏感（同 SheetLens folderKey）。
pub fn workbook_key(path: &std::path::Path) -> String {
    let text = path.to_string_lossy().replace('/', "\\");
    let trimmed = text.trim_end_matches('\\');
    if cfg!(windows) {
        trimmed.to_lowercase()
    } else {
        trimmed.to_owned()
    }
}

/// 某路径相对树根目录的形式；不在任何根目录下时返回 None（同 SheetLens relativeUnderRoots）。
pub fn relative_under_roots(roots: &[std::path::PathBuf], path: &std::path::Path) -> Option<String> {
    let path_text = path.to_string_lossy().replace('/', "\\");
    let key = if cfg!(windows) {
        path_text.to_lowercase()
    } else {
        path_text.clone()
    };
    let mut best: Option<String> = None;
    for root in roots {
        let root_text = root.to_string_lossy().replace('/', "\\");
        let trimmed = root_text.trim_end_matches('\\').to_owned();
        if trimmed.is_empty() {
            continue;
        }
        let root_key = if cfg!(windows) {
            trimmed.to_lowercase()
        } else {
            trimmed.clone()
        };
        if key == root_key {
            return path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned());
        }
        let under = key.starts_with(&root_key)
            && key
                .as_bytes()
                .get(root_key.len())
                .is_some_and(|byte| *byte == b'\\');
        if under && best.as_ref().is_none_or(|current| trimmed.len() > current.len()) {
            best = Some(trimmed);
        }
    }
    best.map(|best| {
        let rest = &path_text[best.len()..];
        rest.trim_start_matches(['\\', '/']).to_owned()
    })
}
