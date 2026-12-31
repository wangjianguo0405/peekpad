//! 轻量单行输入框：支持系统输入法（中文/日文）与基本的退格/回车/Esc。
//!
//! 简化点：光标始终在末尾，不做选区与左右移动；IME 组合串（marked text）显示在末尾，
//! 提交时替换为最终文字。

use std::cell::Cell as StdCell;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    App, Bounds, ClipboardItem, Context, DispatchPhase, ElementInputHandler, EntityInputHandler,
    EventEmitter, FocusHandle, Font, HighlightStyle, Hsla, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Render, SharedString, StyledText,
    TextAlign, TextRun, UTF16Selection, Window, canvas, div, point, prelude::*, px, rgb,
};

use crate::theme::{self, TextTokens};

/// 单元格只读文字层的外观覆盖（字体/颜色/对齐/内容盒位置都来自单元格样式）。
#[derive(Clone, PartialEq)]
pub struct CellEditorSkin {
    pub font: Font,
    pub font_size: f32,
    pub line_height: f32,
    pub color: Hsla,
    pub align: TextAlign,
    pub text_left: f32,
    pub text_top: f32,
    pub text_width: f32,
    pub wrap: bool,
    /// `readingOrder="2"`：RTL 基方向（在文字前加零宽 RLM，同画布的 RTL 处理）。
    pub rtl: bool,
    /// 富文本 run 与会话按字符颜色的逐段着色（原文的字节范围 + 颜色，升序不重叠）。
    pub color_highlights: Vec<(Range<usize>, Hsla)>,
}

/// 输入框向父级发出的事件。
#[derive(Clone, Debug)]
pub enum TextFieldEvent {
    Submitted,
    Cancelled,
}

pub struct TextField {
    pub value: String,
    /// IME 组合中的临时文字（不并入 value，直到提交）。
    pub marked: String,
    pub placeholder: SharedString,
    pub focus_handle: FocusHandle,
    /// 输入框左侧的装饰性小图标（例如搜索放大镜）。
    pub leading_icon: Option<&'static str>,
    /// 右侧给外部叠加按钮（清除 ×、历史下拉箭头等）留出的内边距。
    pub trailing_pad: f32,
    /// 无边框、无底色的紧凑样式（放在侧栏等已有底色的区域里）。
    pub frameless: bool,
    /// 迷你工具栏字号框样式：h-7 w-11、3px 圆角、6px 左右内边距。
    pub mini_box: bool,
    /// 只读文字层（工作表标签双击名称、单元格只读文字层）：可选中/复制，不接受输入。
    pub read_only: bool,
    /// 只读选区的 UTF-16 范围（从 0 开始；None 表示没有选区）。
    pub selection: Option<Range<usize>>,
    /// 只读文字层的光标位置（UTF-16；None 表示末尾）。
    pub caret: Option<usize>,
    /// 鼠标拖选起点（UTF-16）；Some 表示正在按住左键拖选。
    drag_anchor: Option<usize>,
    /// 单元格文字层最近一次绘制的窗口坐标矩形（left, top, width, height），用于命中测试。
    skin_bounds: Rc<StdCell<(f32, f32, f32, f32)>>,
    /// 单元格只读文字层皮肤；None 使用输入框默认外观。
    pub cell_skin: Option<CellEditorSkin>,
}

impl EventEmitter<TextFieldEvent> for TextField {}

impl TextField {
    pub fn new(placeholder: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        Self {
            value: String::new(),
            marked: String::new(),
            placeholder: placeholder.into(),
            focus_handle: cx.focus_handle(),
            leading_icon: None,
            trailing_pad: 8.0,
            frameless: false,
            mini_box: false,
            read_only: false,
            selection: None,
            caret: None,
            drag_anchor: None,
            skin_bounds: Rc::new(StdCell::new((0.0, 0.0, 0.0, 0.0))),
            cell_skin: None,
        }
    }

    pub fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }

    /// 只读模式下把整段文本设为选区，方便 Ctrl+C 直接复制和按选区着色。
    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        if self.read_only {
            let end = utf16_len(&self.text());
            self.selection = Some(0..end);
            self.caret = Some(end);
            self.drag_anchor = None;
            cx.notify();
        }
    }


    pub fn with_leading_icon(mut self, icon: &'static str) -> Self {
        self.leading_icon = Some(icon);
        self
    }

    pub fn with_trailing_pad(mut self, px: f32) -> Self {
        self.trailing_pad = px;
        self
    }

    pub fn frameless(mut self) -> Self {
        self.frameless = true;
        self
    }

    pub fn mini_box(mut self) -> Self {
        self.mini_box = true;
        self
    }

    /// 当前完整文本（含 IME 组合串）。
    pub fn text(&self) -> String {
        let mut out = self.value.clone();
        out.push_str(&self.marked);
        out
    }

    /// 程序化设置内容（测试或外部回填用），光标落在末尾。
    pub fn set_value(&mut self, value: impl Into<String>, cx: &mut Context<Self>) {
        self.value = value.into();
        self.marked.clear();
        self.drag_anchor = None;
        self.caret = None;
        if self.read_only {
            let end = utf16_len(&self.value);
            self.selection = Some(0..end);
            self.caret = Some(end);
        }
        cx.notify();
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.set_value(String::new(), cx);
    }

    /// 当前选区对应的 UTF-8 字节范围（只读文字层用于按选区着色）。
    pub fn selected_byte_range(&self) -> Option<Range<usize>> {
        let range = self.selection.clone()?;
        let full = self.text();
        let utf8 = utf16_to_utf8(&full, &range);
        (utf8.start < utf8.end).then_some(utf8)
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.focus_handle, cx);
    }

    /// 单元格文字层：鼠标按下定位光标 / 双击选词 / 三击全选，并开始拖选。
    fn on_skin_mouse_down(
        &mut self,
        ev: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus_handle, cx);
        let Some(skin) = self.cell_skin.clone() else {
            return;
        };
        let raw = self.text();
        let bounds = self.skin_bounds.get();
        let Some((_, utf16)) = hit_test_skin_text(window, &skin, bounds, &raw, ev.position) else {
            cx.notify();
            return;
        };
        let end = utf16_len(&raw);
        let idx = utf16.min(end);
        match ev.click_count {
            2 => {
                let range = word_range_utf16(&raw, idx);
                if range.start < range.end {
                    self.selection = Some(range.clone());
                    self.caret = Some(range.end);
                    self.drag_anchor = Some(range.start);
                } else {
                    self.selection = None;
                    self.caret = Some(idx);
                    self.drag_anchor = Some(idx);
                }
            }
            count if count >= 3 => {
                self.selection = Some(0..end);
                self.caret = Some(end);
                self.drag_anchor = Some(0);
            }
            _ => {
                self.selection = None;
                self.caret = Some(idx);
                self.drag_anchor = Some(idx);
            }
        }
        cx.notify();
    }

    fn apply_drag_selection(&mut self, utf16: usize, cx: &mut Context<Self>) {
        let Some(anchor) = self.drag_anchor else {
            return;
        };
        let end = utf16_len(&self.text());
        let idx = utf16.min(end);
        self.caret = Some(idx);
        self.selection = if anchor == idx {
            None
        } else {
            Some(anchor.min(idx)..anchor.max(idx))
        };
        cx.notify();
    }

    fn commit_marked(&mut self) {
        if !self.marked.is_empty() {
            self.value.push_str(&self.marked);
            self.marked.clear();
        }
    }

    fn on_key_down(&mut self, ev: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        if self.read_only {
            let ctrl = ev.keystroke.modifiers.control || ev.keystroke.modifiers.platform;
            match key {
                "escape" => cx.emit(TextFieldEvent::Cancelled),
                "enter" => cx.emit(TextFieldEvent::Submitted),
                "a" if ctrl => {
                    let end = utf16_len(&self.text());
                    self.selection = Some(0..end);
                    self.caret = Some(end);
                    self.drag_anchor = None;
                    cx.notify();
                }
                "c" if ctrl => {
                    let full = self.text();
                    let range = self.selection.clone().unwrap_or_else(|| {
                        let end = utf16_len(&full);
                        0..end
                    });
                    let utf8 = utf16_to_utf8(&full, &range);
                    if let Some(text) = full.get(utf8) {
                        cx.write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
                    }
                }
                _ => {}
            }
            return;
        }
        match key {
            "backspace" => {
                if !self.marked.is_empty() {
                    self.marked.clear();
                } else {
                    self.value.pop();
                }
                cx.notify();
            }
            "enter" => {
                self.commit_marked();
                cx.emit(TextFieldEvent::Submitted);
                cx.notify();
            }
            "escape" => {
                cx.emit(TextFieldEvent::Cancelled);
                cx.notify();
            }
            _ => {}
        }
    }
}

fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

fn utf16_to_utf8(text: &str, range: &Range<usize>) -> Range<usize> {
    let mut utf8_start = text.len();
    let mut utf8_end = text.len();
    let mut utf16_pos = 0usize;
    for (byte_idx, ch) in text.char_indices() {
        if utf16_pos >= range.start && utf8_start == text.len() {
            utf8_start = byte_idx;
        }
        if utf16_pos >= range.end {
            utf8_end = byte_idx;
            break;
        }
        utf16_pos += ch.len_utf16();
    }
    if range.start >= utf16_pos {
        utf8_start = text.len();
        utf8_end = text.len();
    }
    utf8_start..utf8_end.max(utf8_start)
}

fn utf16_to_byte(text: &str, target: usize) -> usize {
    let mut acc = 0usize;
    for (idx, ch) in text.char_indices() {
        if acc >= target {
            return idx;
        }
        acc += ch.len_utf16();
        if acc > target {
            return idx;
        }
    }
    text.len()
}

/// 展平换行后的显示字节位置 → 原始文本字节位置。
fn display_byte_to_raw_byte(raw: &str, wrap: bool, display_byte: usize) -> usize {
    if wrap {
        return display_byte.min(raw.len());
    }
    let mut flat = 0usize;
    for (raw_idx, ch) in raw.char_indices() {
        if ch == '\n' {
            continue;
        }
        if flat >= display_byte {
            return raw_idx;
        }
        let next = flat + ch.len_utf8();
        if next > display_byte {
            return raw_idx;
        }
        flat = next;
    }
    raw.len()
}

/// 原始文本字节位置 → 展平换行后的显示字节位置。
fn raw_byte_to_display_byte(raw: &str, wrap: bool, raw_byte: usize) -> usize {
    if wrap {
        return raw_byte.min(raw.len());
    }
    let mut flat = 0usize;
    for (idx, ch) in raw.char_indices() {
        if idx >= raw_byte {
            break;
        }
        if ch != '\n' {
            flat += ch.len_utf8();
        }
    }
    flat
}

/// 鼠标位置 → 文字命中位置（原始字节, UTF-16）；指针按 SheetLens 的做法夹在文字内容盒内。
fn hit_test_skin_text(
    window: &Window,
    skin: &CellEditorSkin,
    bounds: (f32, f32, f32, f32),
    raw: &str,
    position: Point<Pixels>,
) -> Option<(usize, usize)> {
    let content = if skin.wrap {
        raw.to_owned()
    } else {
        raw.replace('\n', "")
    };
    if content.is_empty() {
        return Some((0, 0));
    }
    let runs = [TextRun {
        len: content.len(),
        font: skin.font.clone(),
        color: skin.color,
        ..Default::default()
    }];
    let wrap_width = skin.wrap.then(|| px(skin.text_width.max(0.0)));
    let shaped = window
        .text_system()
        .shape_text(
            content.clone().into(),
            px(skin.font_size),
            &runs,
            wrap_width,
            None,
        )
        .ok()?;
    let line = shaped.first()?;
    let total_h = line.size(px(skin.line_height)).height.as_f32();
    let (bx, by, _, _) = bounds;
    let content_x = bx + skin.text_left;
    let content_y = by + skin.text_top;
    let max_x = content_x + skin.text_width.max(0.0);
    let max_y = content_y + total_h.max(0.0);
    let px_pos = position.x.as_f32().clamp(content_x, max_x.max(content_x));
    let py_pos = position.y.as_f32().clamp(content_y, max_y.max(content_y));
    let mut local_x = px_pos - content_x;
    let local_y = (py_pos - content_y).clamp(0.0, (total_h - 0.01).max(0.0));
    if !skin.wrap {
        let line_w = line.width().as_f32();
        let offset = match skin.align {
            TextAlign::Center => (skin.text_width - line_w) / 2.0,
            TextAlign::Right => skin.text_width - line_w,
            _ => 0.0,
        };
        local_x -= offset;
    }
    let byte = line
        .closest_index_for_position(point(px(local_x), px(local_y)), px(skin.line_height))
        .unwrap_or_else(|index| index)
        .min(content.len());
    let raw_byte = display_byte_to_raw_byte(raw, skin.wrap, byte);
    let utf16 = raw[..raw_byte.min(raw.len())].encode_utf16().count();
    Some((raw_byte, utf16))
}

/// 双击选词：按字母数字/下划线/CJK 连续段扩展；标点只选自身。
fn word_range_utf16(raw: &str, utf16_idx: usize) -> Range<usize> {
    let chars: Vec<(usize, usize, char)> = raw
        .char_indices()
        .map(|(i, ch)| (i, i + ch.len_utf8(), ch))
        .collect();
    if chars.is_empty() {
        return 0..0;
    }
    let target_byte = utf16_to_byte(raw, utf16_idx);
    let is_word = |ch: char| ch.is_alphanumeric() || ch == '_';
    let pos = chars
        .iter()
        .position(|(start, _, _)| *start >= target_byte)
        .unwrap_or(chars.len());
    let (mut start_i, mut end_i) = if pos < chars.len() && is_word(chars[pos].2) {
        (pos, pos + 1)
    } else if pos > 0 && is_word(chars[pos - 1].2) {
        (pos - 1, pos)
    } else if pos < chars.len() {
        (pos, pos + 1)
    } else {
        (pos - 1, pos)
    };
    if is_word(chars[start_i].2) {
        while start_i > 0 && is_word(chars[start_i - 1].2) {
            start_i -= 1;
        }
        while end_i < chars.len() && is_word(chars[end_i].2) {
            end_i += 1;
        }
    }
    let b0 = chars[start_i].0;
    let b1 = chars[end_i - 1].1;
    let u0 = raw[..b0].encode_utf16().count();
    let u1 = raw[..b1].encode_utf16().count();
    u0..u1
}

fn cell_editor_selection_style() -> HighlightStyle {
    HighlightStyle {
        color: Some(rgb(0xffffff).into()),
        background_color: Some(rgb(0x0078d7).into()),
        ..Default::default()
    }
}

impl EntityInputHandler for TextField {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let full = self.text();
        let utf8 = utf16_to_utf8(&full, &range);
        actual_range.replace(range);
        Some(full.get(utf8)?.to_owned())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        if self.read_only {
            if let Some(range) = self.selection.clone() {
                return Some(UTF16Selection {
                    range,
                    reversed: false,
                });
            }
        }
        let end = utf16_len(&self.text());
        Some(UTF16Selection {
            range: end..end,
            reversed: false,
        })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        if self.read_only {
            return None;
        }
        if self.marked.is_empty() {
            None
        } else {
            let start = utf16_len(&self.value);
            let end = start + utf16_len(&self.marked);
            Some(start..end)
        }
    }

    fn unmark_text(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.commit_marked();
        cx.notify();
    }

    fn text_length_utf16(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> Option<usize> {
        Some(utf16_len(&self.text()))
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.read_only {
            return;
        }
        if !self.marked.is_empty() {
            // 提交 IME 组合串：丢弃临时串，写入最终文字
            self.marked.clear();
            self.value.push_str(text);
        } else if let Some(range) = range {
            let utf8 = utf16_to_utf8(&self.value, &range);
            let mut next = String::with_capacity(self.value.len() + text.len());
            next.push_str(&self.value[..utf8.start]);
            next.push_str(text);
            next.push_str(&self.value[utf8.end..]);
            self.value = next;
        } else {
            self.value.push_str(text);
        }
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _range: Option<Range<usize>>,
        new_text: &str,
        _new_selected_range: Option<Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.read_only {
            return;
        }
        if new_text.is_empty() {
            self.marked.clear();
        } else {
            self.marked = new_text.to_owned();
        }
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _range_utf16: Range<usize>,
        element_bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(element_bounds)
    }

    fn character_index_for_point(
        &mut self,
        _point: gpui::Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(utf16_len(&self.text()))
    }
}

impl Render for TextField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus_handle.is_focused(window);
        let entity = cx.entity();
        let focus = self.focus_handle.clone();
        let display = self.text();
        let empty = display.is_empty();
        let leading_icon = self.leading_icon;

        if let Some(skin) = self.cell_skin.clone() {
            let raw = self.text();
            let flattened;
            let content: &str = if skin.wrap {
                raw.as_str()
            } else if raw.contains('\n') {
                flattened = raw.replace('\n', "");
                flattened.as_str()
            } else {
                raw.as_str()
            };
            let rtl_shift = if skin.rtl { "\u{200F}".len() } else { 0 };
            let mut text = StyledText::new(if skin.rtl {
                format!("\u{200F}{content}")
            } else {
                content.to_owned()
            });
            // 选区与逐段着色（富文本 / 按字符字体颜色）一起切成有序不重叠的高亮段。
            let selection_range = self.selection.clone().and_then(|range| {
                let utf8 = utf16_to_utf8(&raw, &range);
                if utf8.start >= utf8.end {
                    return None;
                }
                let start =
                    raw_byte_to_display_byte(&raw, skin.wrap, utf8.start).min(content.len());
                let end = raw_byte_to_display_byte(&raw, skin.wrap, utf8.end).min(content.len());
                (start < end && content.is_char_boundary(start) && content.is_char_boundary(end))
                    .then(|| start..end)
            });
            let color_ranges: Vec<(Range<usize>, Hsla)> = skin
                .color_highlights
                .iter()
                .filter_map(|(range, color)| {
                    let start = raw_byte_to_display_byte(
                        &raw,
                        skin.wrap,
                        range.start.min(raw.len()),
                    )
                    .min(content.len());
                    let end =
                        raw_byte_to_display_byte(&raw, skin.wrap, range.end.min(raw.len()))
                            .min(content.len());
                    (start < end
                        && content.is_char_boundary(start)
                        && content.is_char_boundary(end))
                    .then(|| (start..end, *color))
                })
                .collect();
            if !color_ranges.is_empty() || selection_range.is_some() {
                let mut cuts = vec![0usize, content.len()];
                for (range, _) in &color_ranges {
                    cuts.push(range.start);
                    cuts.push(range.end);
                }
                if let Some(range) = &selection_range {
                    cuts.push(range.start);
                    cuts.push(range.end);
                }
                cuts.sort_unstable();
                cuts.dedup();
                let mut highlights: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
                for pair in cuts.windows(2) {
                    let (start, end) = (pair[0], pair[1]);
                    if start >= end
                        || !content.is_char_boundary(start)
                        || !content.is_char_boundary(end)
                    {
                        continue;
                    }
                    if selection_range
                        .as_ref()
                        .is_some_and(|range| range.start <= start && range.end >= end)
                    {
                        highlights.push((
                            start + rtl_shift..end + rtl_shift,
                            cell_editor_selection_style(),
                        ));
                        continue;
                    }
                    if let Some((_, color)) = color_ranges
                        .iter()
                        .rev()
                        .find(|(range, _)| range.start <= start && range.end >= end)
                    {
                        highlights.push((
                            start + rtl_shift..end + rtl_shift,
                            HighlightStyle {
                                color: Some(*color),
                                ..Default::default()
                            },
                        ));
                    }
                }
                if !highlights.is_empty() {
                    text = text.with_highlights(highlights);
                }
            }
            let caret_geom = if self.selection.is_none() && focused && !skin.wrap && !content.is_empty() {
                let raw_byte =
                    utf16_to_byte(&raw, self.caret.unwrap_or_else(|| utf16_len(&raw)));
                let display_byte = raw_byte_to_display_byte(&raw, skin.wrap, raw_byte)
                    .min(content.len());
                let runs = [TextRun {
                    len: content.len(),
                    font: skin.font.clone(),
                    color: skin.color,
                    ..Default::default()
                }];
                let shaped = window.text_system().shape_line(
                    content.to_owned().into(),
                    px(skin.font_size),
                    &runs,
                    None,
                );
                let line_w = shaped.width().as_f32();
                let align_offset = match skin.align {
                    TextAlign::Center => (skin.text_width - line_w) / 2.0,
                    TextAlign::Right => skin.text_width - line_w,
                    _ => 0.0,
                };
                let glyph_x = shaped.x_for_index(display_byte).as_f32();
                let ascent = shaped.ascent.as_f32();
                let descent = shaped.descent.as_f32();
                let top = skin.text_top + (skin.line_height - ascent - descent) / 2.0;
                Some((
                    skin.text_left + align_offset + glyph_x,
                    top,
                    (ascent + descent).max(skin.font_size),
                ))
            } else {
                None
            };

            let bounds_store = self.skin_bounds.clone();
            let bounds_proto = self.skin_bounds.clone();
            let entity_proto = entity.clone();
            let focus_proto = focus.clone();
            let skin_input = canvas(
                move |_, _, _| {},
                move |bounds, _, window, cx| {
                    bounds_store.set((
                        bounds.origin.x.as_f32(),
                        bounds.origin.y.as_f32(),
                        bounds.size.width.as_f32(),
                        bounds.size.height.as_f32(),
                    ));
                    window.handle_input(
                        &focus_proto,
                        ElementInputHandler::new(bounds, entity_proto.clone()),
                        cx,
                    );
                    let move_entity = entity_proto.clone();
                    let move_bounds = bounds_proto.clone();
                    window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble {
                            return;
                        }
                        let dragging = move_entity.read_with(&*cx, |field, _| {
                            field.cell_skin.is_some() && field.drag_anchor.is_some()
                        });
                        if !dragging {
                            return;
                        }
                        if ev.pressed_button != Some(MouseButton::Left) {
                            move_entity.update(cx, |field, cx| {
                                field.drag_anchor = None;
                                cx.notify();
                            });
                            return;
                        }
                        let Some(skin) =
                            move_entity.read_with(&*cx, |field, _| field.cell_skin.clone())
                        else {
                            return;
                        };
                        let raw = move_entity.read_with(&*cx, |field, _| field.text());
                        if let Some((_, utf16)) =
                            hit_test_skin_text(window, &skin, move_bounds.get(), &raw, ev.position)
                        {
                            move_entity.update(cx, |field, cx| {
                                field.apply_drag_selection(utf16, cx)
                            });
                        }
                    });
                    let up_entity = entity_proto.clone();
                    window.on_mouse_event(move |ev: &MouseUpEvent, phase, _window, cx| {
                        if phase != DispatchPhase::Bubble || ev.button != MouseButton::Left {
                            return;
                        }
                        let dragging =
                            up_entity.read_with(&*cx, |field, _| field.drag_anchor.is_some());
                        if dragging {
                            up_entity.update(cx, |field, cx| {
                                field.drag_anchor = None;
                                cx.notify();
                            });
                        }
                    });
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full();

            let mut wrap = div()
                .absolute()
                .left(px(skin.text_left))
                .top(px(skin.text_top))
                .w(px(skin.text_width))
                .font(skin.font.clone())
                .text_size(px(skin.font_size))
                .line_height(px(skin.line_height))
                .text_color(skin.color)
                .text_align(skin.align);
            wrap = if skin.wrap {
                wrap.whitespace_normal()
            } else {
                wrap.whitespace_nowrap()
            };
            let mut field = div()
                .relative()
                .w_full()
                .h_full()
                .overflow_hidden()
                .track_focus(&self.focus_handle)
                .on_key_down(cx.listener(Self::on_key_down))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(Self::on_skin_mouse_down),
                )
                .child(skin_input)
                .child(wrap.child(text));
            if let Some((caret_x, caret_y, caret_h)) = caret_geom {
                field = field.child(
                    div()
                        .absolute()
                        .left(px(caret_x))
                        .top(px(caret_y))
                        .w(px(1.5))
                        .h(px(caret_h))
                        .bg(theme::foreground()),
                );
            }
            return field;
        }

        let input = canvas(
            move |_, _, _| {},
            move |bounds, _, window, cx| {
                window.handle_input(
                    &focus,
                    ElementInputHandler::new(bounds, entity.clone()),
                    cx,
                );
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();

        let mut field = div()
            .relative()
            .flex()
            .items_center()
            .w_full()
            .h(px(if self.frameless { 24.0 } else { 28.0 }))
            .pr(px(if self.mini_box {
                6.0
            } else if self.frameless {
                0.0
            } else {
                self.trailing_pad
            }))
            .pl(px(if self.mini_box {
                6.0
            } else if self.frameless {
                0.0
            } else if leading_icon.is_some() {
                24.0
            } else {
                10.0
            }))
            .rounded(px(if self.mini_box {
                3.0
            } else if self.frameless {
                0.0
            } else {
                theme::RADIUS_LG
            }))
            .bg(if self.frameless {
                theme::background().alpha(0.0)
            } else {
                theme::background()
            })
            .ui_body()
            .overflow_hidden()
            .whitespace_nowrap()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, window, cx| {
                    window.focus(&this.focus_handle, cx);
                    cx.notify();
                }),
            )
            .child(input);
        if self.frameless {
            field = field.border_0();
        } else {
            field = field
                .border_1()
                .border_color(if focused { theme::ring() } else { theme::input() });
        }
        if let Some(name) = leading_icon {
            field = field.child(
                div()
                    .absolute()
                    .left(px(6.0))
                    .top_0()
                    .h_full()
                    .flex()
                    .items_center()
                    .child(crate::ui::icons::icon(
                        name,
                        12.0,
                        theme::muted_foreground(),
                    )),
            );
        }
        field.child(if empty {
            div()
                .text_color(theme::muted_foreground())
                .child(self.placeholder.clone())
        } else if self.read_only {
            let mut text = StyledText::new(display.clone());
            if let Some(range) = self.selection.clone() {
                let utf8 = utf16_to_utf8(&display, &range);
                if utf8.start < utf8.end {
                    text = text.with_highlights([(
                        utf8,
                        HighlightStyle {
                            background_color: Some(theme::text_selection().into()),
                            ..Default::default()
                        },
                    )]);
                }
            }
            let mut wrap = div().min_w_0().flex_1().overflow_hidden();
            if let Some(range) = self.selection.clone() {
                let end = utf16_len(&display);
                if range.start == 0 && range.end == end && end > 0 {
                    wrap = wrap.bg(theme::text_selection());
                }
            }
            wrap.text_color(theme::foreground()).child(text)
        } else {
            div()
                .text_color(theme::foreground())
                .child(display)
        })
    }
}
