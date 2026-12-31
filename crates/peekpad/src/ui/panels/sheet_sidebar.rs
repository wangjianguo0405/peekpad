use gpui::{
    canvas,
    AnyElement, App, ClickEvent, Context, Div, FontWeight, MouseButton, MouseDownEvent, Window,
    div, prelude::*, px,
};
use peekpad_core::Document;

use crate::app::{Peekpad, SidebarTab};
use crate::i18n::{t, t_fmt};
use crate::theme::{self, TextTokens};
use crate::ui::icons::icon;
use crate::views::excel;

/// 左侧面板，对应 SheetLens SheetSidebar：上方“工作表 / 批注”切换，
/// 工作表页是筛选框 + 工作表列表，批注页是当前表的批注列表（点击跳转）。
pub fn render(app: &Peekpad, cx: &mut Context<Peekpad>) -> Div {
    let mut col = div()
        .flex()
        .flex_col()
        .w(px(240.0))
        .h_full()
        .flex_shrink_0()
        .bg(theme::sidebar())
        .border_r_1()
        .border_color(theme::border());

    col = col.child(
        div()
            .flex()
            .flex_row()
            .flex_shrink_0()
            .border_b_1()
            .border_color(theme::border())
            .child(tab_button(
                "sidebar-sheets",
                "sheets.list",
                app.sidebar_tab == SidebarTab::Sheets,
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.set_sidebar_tab(SidebarTab::Sheets, cx)
                }),
            ))
            .child(tab_button(
                "sidebar-notes",
                "notes.title",
                app.sidebar_tab == SidebarTab::Notes,
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.set_sidebar_tab(SidebarTab::Notes, cx)
                }),
            )),
    );

    match app.sidebar_tab {
        SidebarTab::Sheets => col.child(render_sheets(app, cx)),
        SidebarTab::Notes => col.child(render_notes(app, cx)),
    }
}

fn tab_button(
    id: &'static str,
    label: &'static str,
    active: bool,
    listener: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let mut tab = div()
        .id(id)
        .flex()
        .flex_1()
        .justify_center()
        .border_b_2()
        .px(px(8.0))
        .py(px(4.0))
        .text_size(theme::ui_px(11.0))
        .on_click(listener);
    if active {
        tab = tab
            .border_color(theme::excel_green())
            .text_color(theme::foreground())
            .font_weight(FontWeight::MEDIUM);
    } else {
        tab = tab
            .border_color(gpui::transparent_black())
            .text_color(theme::muted_foreground())
            .hover(|style| style.text_color(theme::foreground()));
    }
    tab.child(t(label)).into_any_element()
}

fn render_sheets(app: &Peekpad, cx: &mut Context<Peekpad>) -> Div {
    app.pinned_sheet_rects.borrow_mut().clear();
    let query = app.sheet_filter.read(cx).text();
    let needle = query.trim().to_lowercase();

    let mut search_row = div()
        .flex()
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .gap(px(6.0))
        .px(px(8.0))
        .py(px(6.0))
        .border_b_1()
        .border_color(theme::border())
        .type_xs()
        .child(icon("search", 14.0, theme::muted_foreground()))
        .child(div().flex_1().min_w_0().child(app.sheet_filter.clone()));
    if !query.is_empty() {
        search_row = search_row.child(
            div()
                .id("sheet-filter-clear")
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .size(px(20.0))
                .rounded(px(theme::RADIUS_SM))
                .hover(|style| style.bg(theme::accent()))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.sheet_filter.update(cx, |field, cx| field.clear(cx));
                }))
                .child(icon("x", 12.0, theme::muted_foreground())),
        );
    }
    let mut col = div().flex().flex_col().flex_1().min_h_0().child(search_row);

    let mut list = div()
        .id("sheet-list")
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .p(px(4.0))
        .gap(px(1.0));

    if let Some(doc) = app.active_doc() {
        if let Document::Excel(book) = &doc.doc {
            let book = book.borrow();
            let state = doc.excel.as_ref();
            let active_sheet = state
                .map(|state| state.sheet.clone())
                .unwrap_or_default();
            let pins = app.pinned_sheets_for(&doc.path);
            let matched: Vec<&peekpad_core::excel::SheetInfo> = book
                .info
                .sheets
                .iter()
                .filter(|sheet| needle.is_empty() || sheet.name.to_lowercase().contains(&needle))
                .collect();
            let fixed: Vec<&peekpad_core::excel::SheetInfo> = pins
                .iter()
                .filter_map(|name| matched.iter().copied().find(|sheet| &sheet.name == name))
                .collect();
            let heading = |label: String, mt: bool| {
                let mut el = div()
                    .px(px(8.0))
                    .py(px(4.0))
                    .text_size(theme::ui_px(10.0))
                    .line_height(theme::ui_px(14.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::muted_foreground())
                    .child(label);
                if mt {
                    el = el.mt(px(16.0));
                }
                el
            };
            if !fixed.is_empty() {
                list = list.child(heading(t("sheets.pinned"), false));
                for (index, sheet) in fixed.iter().enumerate() {
                    list = list.child(sheet_list_row(
                        app,
                        cx,
                        sheet,
                        index,
                        "fixed",
                        &active_sheet,
                        true,
                    ));
                }
            }
            list = list.child(heading(
                t_fmt("sheets.count_other", &[&book.info.sheets.len().to_string()]),
                !fixed.is_empty(),
            ));
            if matched.is_empty() && fixed.is_empty() {
                list = list.child(empty_hint("sheets.none"));
            }
            for (index, sheet) in matched.into_iter().enumerate() {
                let is_pinned = pins.iter().any(|name| name == &sheet.name);
                list = list.child(sheet_list_row(
                    app,
                    cx,
                    sheet,
                    index,
                    "list",
                    &active_sheet,
                    is_pinned,
                ));
            }
        }
    }

    col = col.child(list);
    col
}

fn sheet_list_row(
    app: &Peekpad,
    cx: &mut Context<Peekpad>,
    sheet: &peekpad_core::excel::SheetInfo,
    index: usize,
    placed: &'static str,
    active_sheet: &str,
    pinned: bool,
) -> AnyElement {
    let state = app.active_doc().and_then(|doc| doc.excel.as_ref());
    let is_hidden = state
        .map(|state| state.is_sheet_hidden(sheet))
        .unwrap_or(sheet.hidden);
    let is_active = sheet.name == active_sheet && !is_hidden;
    let row_index = index + if placed == "fixed" { 1000 } else { 0 };
    let name = sheet.name.clone();
    let name_click = sheet.name.clone();
    let name_pin = sheet.name.clone();
    let name_menu = sheet.name.clone();
    let mut row = div()
        .id(("sheet-row", row_index))
        .group("sheet-row")
        .relative()
        .flex()
        .items_center()
        .rounded(px(theme::RADIUS_SM))
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                let vp = window.viewport_size();
                this.open_sheet_sidebar_menu(
                    &name_menu,
                    ev.position.x.as_f32(),
                    ev.position.y.as_f32(),
                    (vp.width.as_f32(), vp.height.as_f32()),
                    cx,
                );
            }),
        );
    if is_active {
        row = row.bg(theme::accent());
    } else if !is_hidden {
        row = row.hover(|style| style.bg(theme::accent().alpha(0.5)));
    }
    if placed == "fixed" {
        let rects = app.pinned_sheet_rects.clone();
        let capture_name = sheet.name.clone();
        row = row.child(
            canvas(
                move |bounds, _, _| {
                    rects.borrow_mut().push((
                        capture_name.clone(),
                        bounds.origin.x.as_f32(),
                        bounds.origin.y.as_f32(),
                        bounds.size.width.as_f32(),
                        bounds.size.height.as_f32(),
                    ));
                },
                |_, _, _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        );
        if app
            .pinned_sheet_drag
            .as_ref()
            .is_some_and(|(dragged, _)| dragged == &sheet.name)
        {
            row = row.opacity(0.6);
        }
    }
    let mut main = div()
        .id(("sheet-row-main", row_index))
        .flex()
        .flex_1()
        .min_w_0()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .px(px(8.0))
        .py(px(6.0))
        .rounded(px(theme::RADIUS_SM))
        .text_size(theme::ui_px(12.0))
        .line_height(theme::ui_px(16.0))
        .child(div().min_w_0().truncate().child(name));
    if is_active {
        main = main
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme::accent_foreground());
    } else if is_hidden {
        main = main.text_color(theme::muted_foreground().alpha(0.6));
    } else {
        main = main.text_color(theme::foreground().alpha(0.8));
    }
    if !is_hidden {
        main = main.on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                window.focus(&this.focus_handle, cx);
                if placed == "fixed" {
                    this.pinned_sheet_drag =
                        Some((name_click.clone(), ev.position.y.as_f32()));
                }
                this.select_sheet(&name_click, cx);
            }),
        );
    }
    let count_label = if is_hidden {
        t("sheets.hidden")
    } else {
        format!("{}×{}", sheet.rows, sheet.cols)
    };
    main = main.child(
        div()
            .flex_shrink_0()
            .text_size(theme::ui_px(10.0))
            .text_color(theme::muted_foreground())
            .child(count_label),
    );
    row = row.child(main);
    if !is_hidden {
        let mut pin = div()
            .id(("sheet-pin", row_index))
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .size(px(20.0))
            .mr(px(2.0))
            .rounded(px(theme::RADIUS_SM))
            .hover(|style| style.bg(theme::accent()).opacity(1.0))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.toggle_sheet_pin(&name_pin, cx);
                }),
            )
            .child(icon(
                if pinned { "pin-off" } else { "pin" },
                12.0,
                theme::muted_foreground(),
            ));
        pin = if pinned {
            pin.opacity(0.6)
        } else {
            pin.opacity(0.0)
                .group_hover("sheet-row", |style| style.opacity(0.6))
        };
        row = row.child(pin);
    }
    row.into_any_element()
}

fn render_notes(app: &Peekpad, cx: &mut Context<Peekpad>) -> AnyElement {
    let mut list = div()
        .id("note-list")
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .p(px(4.0))
        .gap(px(2.0))
        .type_xs();

    let Some(doc) = app.active_doc() else {
        return list.child(empty_hint("sheetList.noWorkbook")).into_any_element();
    };
    let Some(state) = doc.excel.as_ref() else {
        return list
            .child(empty_hint("grid.notExcelTab"))
            .into_any_element();
    };
    let Some(metrics) = state.metrics.as_ref() else {
        return list.child(empty_hint("grid.sheetLoading")).into_any_element();
    };
    let sheet = state.sheet.clone();
    let notes: Vec<(u32, u32, String)> = metrics
        .layout
        .notes
        .iter()
        .map(|note| (note.row, note.col, note.text.trim().to_owned()))
        .collect();
    list = list.child(
        div()
            .px(px(8.0))
            .py(px(4.0))
            .text_size(theme::ui_px(11.0))
            .text_color(theme::muted_foreground())
            .child(t_fmt("notes.countOther", &[&notes.len().to_string()])),
    );
    if notes.is_empty() {
        return list.child(empty_hint("notes.empty")).into_any_element();
    }
    for (index, (row, col, text)) in notes.into_iter().enumerate() {
        let reference = excel::cell_reference(row, col);
        let text = if text.is_empty() {
            t("notes.emptyNote")
        } else {
            text
        };
        let target_sheet = sheet.clone();
        let hover_sheet = sheet.clone();
        list = list.child(
            div()
                .id(("note-row", index))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .px(px(8.0))
                .py(px(6.0))
                .rounded(px(theme::RADIUS_SM))
                .hover(|style| style.bg(theme::accent().alpha(0.5)))
                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                    if *hovered {
                        this.hover_tip = Some(excel::HoverTip::Note {
                            sheet: hover_sheet.clone(),
                            row,
                            col,
                        });
                    } else if matches!(
                        this.hover_tip.as_ref(),
                        Some(excel::HoverTip::Note { sheet, row: r, col: c })
                            if sheet == &hover_sheet && *r == row && *c == col
                    ) {
                        this.hover_tip = None;
                    }
                    cx.notify();
                }))
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.jump_to(&target_sheet, row, col, cx);
                    window.focus(&this.focus_handle, cx);
                }))
                .child(
                    div()
                        .text_size(theme::ui_px(11.0))
                        .text_color(theme::muted_foreground())
                        .child(reference),
                )
                .child(div().text_color(theme::foreground()).child(text)),
        );
    }
    list.into_any_element()
}

fn empty_hint(text: &'static str) -> Div {
    div()
        .px(px(8.0))
        .py(px(16.0))
        .type_xs()
        .text_color(theme::muted_foreground())
        .child(t(text))
}
