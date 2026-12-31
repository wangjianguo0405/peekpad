use gpui::{
    Anchor, AnyElement, ClickEvent, Context, MouseButton, MouseDownEvent, MouseMoveEvent, canvas,
    div, prelude::*, px, rgb,
};
use gpui_component::Side;
use gpui_component::button::{Button as GpuiButton, ButtonVariants as _};
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::separator::Separator;
use gpui_component::status_bar::StatusBar;
use gpui_component::Sizable as _;
use peekpad_core::Document;

use crate::app::{Peekpad, WelcomeView};
use crate::i18n::{t, t_fmt};
use crate::theme;
use crate::ui::icons::icon;
use crate::ui::tooltip::hint;
use crate::views::excel::{MAX_ZOOM, MIN_ZOOM, ViewMode, ZOOM_STEP};

fn sep() -> AnyElement {
    Separator::vertical().h(px(12.0)).into_any_element()
}

/// 底部状态栏（gpui-component StatusBar）：左侧文件信息、右侧选区/视图与缩放；首页右侧为个数与视图切换。
pub fn render(app: &Peekpad, cx: &mut Context<Peekpad>) -> AnyElement {
    let mut left_row = div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .whitespace_nowrap();

    let mut home_tail: Option<AnyElement> = None;
    match app.active_doc() {
        Some(doc) => {
            left_row = left_row.child(div().truncate().child(doc.name.clone()));
            match &doc.doc {
                Document::Excel(book) => {
                    let book = book.borrow();
                    left_row = left_row
                        .child(sep())
                        .child(t_fmt("sheets.count_other", &[&book.info.sheets.len().to_string()]));
                    if let Some(excel) = &doc.excel {
                        left_row = left_row.child(sep()).child(excel.sheet.clone());
                        if let Some(metrics) = &excel.metrics {
                            left_row = left_row
                                .child(sep())
                                .child(t_fmt("app.extent", &[&metrics.layout.rows.to_string(), &metrics.layout.cols.to_string()]));
                            if let Some(filter) = excel.effective_auto_filter(metrics) {
                                if !filter.applied.is_empty() || !filter.custom.is_empty() {
                                    let first = filter.row + 1;
                                    let last = filter
                                        .row
                                        .saturating_add(filter.rows.saturating_sub(1));
                                    let total = filter.rows.saturating_sub(1);
                                    let shown = (first..=last)
                                        .filter(|row| !metrics.hidden_rows.contains(row))
                                        .count();
                                    if total > 0 {
                                        left_row = left_row.child(sep()).child(t_fmt(
                                            "filter.showing",
                                            &[&total.to_string(), &shown.to_string()],
                                        ));
                                    }
                                }
                            }
                        }
                    }
                }
                Document::Pdf(pdf) => {
                    left_row = left_row.child(sep()).child("PDF");
                    let (page, zoom) = doc
                        .pdf
                        .as_ref()
                        .map(|state| (state.page, state.zoom))
                        .unwrap_or((0, 1.0));
                    left_row = left_row
                        .child(sep())
                        .child(t_fmt("status.pageOfTotal", &[&(page + 1).to_string(), &pdf.page_count().max(1).to_string()]))
                        .child(sep())
                        .child(format!("{}%", (zoom * 100.0).round() as i32));
                }
                Document::Image(image) => {
                    left_row = left_row.child(sep()).child(t("ribbon.picture"));
                    if let (Some(width), Some(height)) = (image.width, image.height) {
                        left_row = left_row.child(sep()).child(t_fmt("status.pixels", &[&width.to_string(), &height.to_string()]));
                    }
                    if let Some(zoom) = doc.image.as_ref().and_then(|state| state.zoom) {
                        left_row = left_row.child(sep()).child(format!("{}%", (zoom * 100.0).round() as i32));
                    }
                }
                Document::Text(_) => {
                    left_row = left_row.child(sep()).child(t("status.plainText"));
                }
                Document::Markdown(_) => {
                    left_row = left_row.child(sep()).child("Markdown");
                }
                Document::Html(_) => {
                    left_row = left_row.child(sep()).child("HTML");
                }
                Document::Binary(binary) => {
                    left_row = left_row
                        .child(sep())
                        .child(t("status.binary"))
                        .child(sep())
                        .child(t_fmt("status.bytes", &[&binary.total_len.to_string()]));
                }
            }
        }
        None => {
            // 首页：左侧文件/项目个数，右侧视图显示方式切换（原首页工具栏里的两项移到底部状态栏）。
            let count = app.welcome_visible_paths.borrow().len();
            let count_label = if app.welcome_folder.is_some() {
                t_fmt("welcome.itemCount_other", &[&count.to_string()])
            } else {
                t_fmt("welcome.fileCount_other", &[&count.to_string()])
            };

            let weak = cx.entity().downgrade();
            let view_icon = match app.welcome_view {
                WelcomeView::Details => "rows-3",
                WelcomeView::List => "list",
                WelcomeView::Tiles => "grid-2x2",
            };
            // 视图切换菜单：gpui-component DropdownMenu（Popover + PopupMenu），
            // 锚定触发按钮右下角向上弹出，勾选项在右侧（与旧菜单一致）。
            let weak_menu = weak.clone();
            let view = app.welcome_view;
            let scale = app.welcome_scale;
            let weak_open = weak.clone();
            let view_button = GpuiButton::new("welcome-view-toggle")
                .ghost()
                .with_size(gpui_component::Size::XSmall)
                .w(px(22.0))
                .h(px(22.0))
                .p_0()
                .child(icon(view_icon, 14.0, theme::muted_foreground()))
                .dropdown_menu_with_anchor(Anchor::BottomRight, move |menu, _, _| {
                    let mut menu = menu.min_w(px(128.0)).check_side(Side::Right);
                    for (label, target_view, target_scale) in [
                        ("welcome.viewDetails", WelcomeView::Details, 1u8),
                        ("welcome.viewList", WelcomeView::List, 1),
                        ("welcome.viewSmall", WelcomeView::Tiles, 0),
                        ("welcome.viewMedium", WelcomeView::Tiles, 1),
                        ("welcome.viewLarge", WelcomeView::Tiles, 2),
                    ] {
                        let checked = view == target_view
                            && (target_view != WelcomeView::Tiles || scale == target_scale);
                        let weak_item = weak_menu.clone();
                        menu = menu.item(
                            PopupMenuItem::new(t(label))
                                .checked(checked)
                                .on_click(move |_, _, cx| {
                                    let _ = weak_item.update(cx, |this, cx| {
                                        this.welcome_set_view(target_view, target_scale, cx)
                                    });
                                }),
                        );
                    }
                    menu
                })
                .on_open_change(move |open, _, cx| {
                    let _ = weak_open.update(cx, |this, cx| {
                        this.welcome_view_menu_open = *open;
                        cx.notify();
                    });
                });
            home_tail = Some(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(div().truncate().child(count_label))
                    .child(view_button)
                    .into_any_element(),
            );
        }
    }

    let (span, zoom) = match app.active_doc().and_then(|doc| doc.excel.as_ref()) {
        Some(state) => {
            let span = state
                .metrics
                .as_ref()
                .and_then(|m| state.selection.span_text(m.rows(), m.cols()));
            (span, Some(state.zoom))
        }
        None => (None, None),
    };

    let mut right = div().flex().flex_shrink_0().items_center().gap(px(6.0));
    if let Some(span) = span {
        right = right.child(div().mr(px(6.0)).child(span));
    }
    let view_mode = app.active_view_mode();
    let mut normal = div()
        .id("status-view-normal")
        .flex()
        .items_center()
        .justify_center()
        .size(px(18.0))
        .rounded(px(theme::RADIUS_SM))
        .tooltip(hint(t("status.viewNormal")))
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            this.set_view_mode(ViewMode::Normal, cx)
        }));
    normal = if view_mode == ViewMode::Normal {
        normal
            .bg(theme::accent())
            .child(icon("view-normal", 14.0, theme::foreground()))
    } else {
        normal
            .hover(|style| style.bg(theme::accent()))
            .child(icon("view-normal", 14.0, theme::muted_foreground()))
    };
    let mut page_break = div()
        .id("status-view-pagebreak")
        .flex()
        .items_center()
        .justify_center()
        .size(px(18.0))
        .rounded(px(theme::RADIUS_SM))
        .tooltip(hint(t("ribbon.pageBreakView")))
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            this.set_view_mode(ViewMode::PageBreak, cx)
        }));
    page_break = if view_mode == ViewMode::PageBreak {
        page_break
            .bg(theme::accent())
            .child(icon("table-cells-split", 14.0, theme::foreground()))
    } else {
        page_break
            .hover(|style| style.bg(theme::accent()))
            .child(icon("table-cells-split", 14.0, theme::muted_foreground()))
    };
    // 视图模式（普通/分页预览）只属于工作簿：首页、文本、PDF、图片等不显示。
    if zoom.is_some() {
        right = right.child(normal).child(page_break);
    }

    if let Some(zoom) = zoom {
        let pct = (zoom * 100.0).round() as i32;
        let ratio = ((zoom - MIN_ZOOM) / (MAX_ZOOM - MIN_ZOOM)).clamp(0.0, 1.0) as f32;
        let can_zoom_out = zoom > MIN_ZOOM + 1e-6;
        let can_zoom_in = zoom < MAX_ZOOM - 1e-6;
        let mut zoom_out = div()
            .id("zoom-out")
            .flex()
            .items_center()
            .justify_center()
            .size(px(18.0))
            .rounded(px(theme::RADIUS_SM))
            .tooltip(hint(t("status.zoomOut")))
            .child(icon("minus", 12.0, theme::muted_foreground()));
        zoom_out = if can_zoom_out {
            zoom_out
                .hover(|style| style.bg(theme::accent()))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.zoom_by(-ZOOM_STEP, cx)
                }))
        } else {
            zoom_out.opacity(0.4)
        };
        let mut zoom_in = div()
            .id("zoom-in")
            .flex()
            .items_center()
            .justify_center()
            .size(px(18.0))
            .rounded(px(theme::RADIUS_SM))
            .tooltip(hint(t("status.zoomIn")))
            .child(icon("plus", 12.0, theme::muted_foreground()));
        zoom_in = if can_zoom_in {
            zoom_in
                .hover(|style| style.bg(theme::accent()))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.zoom_by(ZOOM_STEP, cx)
                }))
        } else {
            zoom_in.opacity(0.4)
        };
        right = right
            .child(sep())
            .child(zoom_out)
            .child({
                let rect = app.zoom_track_rect.clone();
                let capture = canvas(
                    move |bounds, _window, _cx| {
                        rect.set((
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
                .size_full();
                div()
                    .id("zoom-slider")
                    .relative()
                    .flex()
                    .items_center()
                    .w(px(96.0))
                    .h(px(16.0))
                    .child(capture)
                    .child(div().w_full().h(px(4.0)).rounded_full().bg(theme::border()))
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .h(px(4.0))
                            .w(px(96.0 * ratio))
                            .rounded_full()
                            .bg(theme::excel_green()),
                    )
                    .child(
                        div()
                            .absolute()
                            .top(px(1.0))
                            .left(px((96.0 - 14.0) * ratio))
                            .size(px(14.0))
                            .rounded_full()
                            .bg(theme::excel_green())
                            .border_2()
                            .border_color(rgb(0xffffff)),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.zoom_slider_to(ev.position.x.as_f32(), cx);
                        }),
                    )
                    .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                        if ev.pressed_button == Some(MouseButton::Left) {
                            this.zoom_slider_to(ev.position.x.as_f32(), cx);
                        }
                    }))
            })
            .child(zoom_in)
            .child(
                div()
                    .id("zoom-reset")
                    .w(px(36.0))
                    .flex()
                    .justify_end()
                    .text_color(theme::foreground())
                    .tooltip(hint(t("status.resetZoom")))
                    .hover(|style| style.underline())
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.zoom_reset(cx)))
                    .child(format!("{pct}%")),
            );
    }

    let status = StatusBar::new()
        .flex_shrink_0()
        .h(px(24.0))
        .py(px(0.0))
        .px(px(12.0))
        .text_size(theme::ui_px(theme::BODY_SIZE))
        .line_height(theme::ui_px(theme::BODY_LINE))
        .whitespace_nowrap();
    if let Some(tail) = home_tail {
        status.right(tail).into_any_element()
    } else {
        status.left(left_row).right(right).into_any_element()
    }
}
