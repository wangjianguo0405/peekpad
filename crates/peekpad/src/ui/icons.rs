//! 图标：统一用官方 Lucide 图标集（与 sheet-lens 的 lucide-react 同源），
//! 由 GPUI 的 SVG 渲染器光栅化成 alpha 蒙版后按传入颜色着色。

use gpui::{AnyElement, Rgba, div, prelude::*, px, svg};
use lucide_static_svg::Icon as Lucide;

use crate::theme;

/// 用自有 Lucide 图标名构造 gpui-component 的 Icon/Button 图标（走 `icons/<name>.svg` 资产路径）。
pub(crate) struct LucideIcon(pub(crate) &'static str);

impl gpui_component::IconNamed for LucideIcon {
    fn path(self) -> gpui::SharedString {
        format!("icons/{}.svg", self.0).into()
    }
}

/// 项目内图标名 → Lucide 图标。别名、以及少数换了近似 Lucide 图标的
/// 自定义图标（冻结窗格、分页预览等）集中在这里对应。
fn alias(name: &str) -> Option<Lucide> {
    Some(match name {
        "menu" => Lucide::Menu,
        "home" => Lucide::House,
        "plus" => Lucide::Plus,
        "x" => Lucide::X,
        "minus" => Lucide::Minus,
        "chevron-left" => Lucide::ChevronLeft,
        "chevron-right" => Lucide::ChevronRight,
        "chevron-down" => Lucide::ChevronDown,
        "chevron-up" => Lucide::ChevronUp,
        "undo" => Lucide::Undo2,
        "redo" => Lucide::Redo2,
        "search" => Lucide::Search,
        "clipboard" => Lucide::Clipboard,
        "clipboard-paste" => Lucide::ClipboardPaste,
        "scissors" => Lucide::Scissors,
        "copy" => Lucide::Copy,
        "brush" => Lucide::Paintbrush,
        "align-left" => Lucide::TextAlignStart,
        "align-center" => Lucide::TextAlignCenter,
        "align-right" => Lucide::TextAlignEnd,
        "align-top" => Lucide::AlignStartVertical,
        "align-middle" => Lucide::AlignCenterVertical,
        "align-bottom" => Lucide::AlignEndVertical,
        "wrap-text" => Lucide::TextWrap,
        "merge-cells" => Lucide::TableCellsMerge,
        "borders" => Lucide::TableCellsSplit,
        "fill" => Lucide::PaintBucket,
        "eraser" => Lucide::Eraser,
        "fill-down" => Lucide::SquareArrowDown,
        "sigma" => Lucide::Sigma,
        "sort" => Lucide::ArrowUpDown,
        "sort-az" => Lucide::ArrowDownAZ,
        "percent" => Lucide::Percent,
        "currency" => Lucide::CircleDollarSign,
        "table-cells-split" => Lucide::TableCellsSplit,
        "sparkle" => Lucide::Sparkles,
        "table" => Lucide::Table,
        "layout-grid" => Lucide::LayoutGrid,
        "grid-plus" => Lucide::Grid2x2Plus,
        "grid-x" => Lucide::Grid2x2X,
        "sliders" => Lucide::SlidersHorizontal,
        "zoom-in" => Lucide::ZoomIn,
        "zoom-out" => Lucide::ZoomOut,
        "fit-100" => Lucide::Percent,
        "zoom-selection" => Lucide::Maximize,
        "freeze" => Lucide::Snowflake,
        "view-normal" => Lucide::Grid3x3,
        "view-pagebreak" => Lucide::SquareDashed,
        "view-layout" => Lucide::File,
        "ellipsis-vertical" => Lucide::EllipsisVertical,
        "ellipsis" => Lucide::Ellipsis,
        "file-spreadsheet" => Lucide::FileSpreadsheet,
        "clock" => Lucide::Clock,
        "star" => Lucide::Star,
        "panel-left-close" => Lucide::PanelLeftClose,
        "panel-left-open" => Lucide::PanelLeftOpen,
        "settings" => Lucide::Settings,
        "folder" => Lucide::Folder,
        "folder-open" => Lucide::FolderOpen,
        "rows-3" => Lucide::Rows3,
        "list" => Lucide::List,
        "grid-2x2" => Lucide::Grid2x2,
        "trash" => Lucide::Trash,
        "arrow-left" => Lucide::ArrowLeft,
        "arrow-right" => Lucide::ArrowRight,
        "refresh" => Lucide::RefreshCw,
        "table-2" => Lucide::Table2,
        "table-properties" => Lucide::TableProperties,
        "image" => Lucide::Image,
        "shapes" => Lucide::Shapes,
        "scan" => Lucide::Scan,
        "square-check" => Lucide::SquareCheck,
        "chart-column" => Lucide::ChartColumn,
        "chart-spline" => Lucide::ChartSpline,
        "activity" => Lucide::Activity,
        "calendar-days" => Lucide::CalendarDays,
        "link" => Lucide::Link,
        "message-square-plus" => Lucide::MessageSquarePlus,
        "message-square" => Lucide::MessageSquare,
        "type" => Lucide::TypeIcon,
        "panel-top" => Lucide::PanelTop,
        "text-cursor-input" => Lucide::TextCursorInput,
        "square-function" => Lucide::SquareFunction,
        "omega" => Lucide::Omega,
        "pen" => Lucide::Pen,
        "lasso-select" => Lucide::LassoSelect,
        "mouse-pointer-2" => Lucide::MousePointer2,
        "highlighter" => Lucide::Highlighter,
        "pen-tool" => Lucide::PenTool,
        "spell-check" => Lucide::SpellCheck,
        "book-open" => Lucide::BookOpen,
        "lock" => Lucide::Lock,
        "shield" => Lucide::Shield,
        "languages" => Lucide::Languages,
        "palette" => Lucide::Palette,
        "paintbrush" => Lucide::Paintbrush,
        "ruler" => Lucide::Ruler,
        "rectangle-horizontal" => Lucide::RectangleHorizontal,
        "file" => Lucide::File,
        "printer" => Lucide::Printer,
        "between-horizontal-start" => Lucide::BetweenHorizontalStart,
        "list-ordered" => Lucide::ListOrdered,
        "move-horizontal" => Lucide::MoveHorizontal,
        "move-vertical" => Lucide::MoveVertical,
        "scaling" => Lucide::Scaling,
        "book-bookmark" => Lucide::BookBookmark,
        "bookmark" => Lucide::Bookmark,
        "tag" => Lucide::Tag,
        "arrow-up" => Lucide::ArrowUp,
        "arrow-down" => Lucide::ArrowDown,
        "circle-exclamation" => Lucide::CircleExclamationPoint,
        "calculator" => Lucide::Calculator,
        "arrow-down-up" => Lucide::ArrowDownUp,
        "funnel" => Lucide::Funnel,
        "rotate-cw" => Lucide::RotateCw,
        "split" => Lucide::Split,
        // 视图→拆分窗格：四象限的田字形窗格图标（比 Lucide Split 的分叉箭头更像 Excel 的拆分图标）。
        "split-panes" => Lucide::Grid2x2,
        "zap" => Lucide::Zap,
        "copy-x" => Lucide::CopyX,
        "shield-check" => Lucide::ShieldCheck,
        "chart-line" => Lucide::ChartLine,
        "columns-3" => Lucide::Columns3,
        "list-plus" => Lucide::ListPlus,
        "list-minus" => Lucide::ListMinus,
        "ungroup" => Lucide::Ungroup,
        "merge" => Lucide::Merge,
        "file-text" => Lucide::FileText,
        "chevrons-up-down" => Lucide::ChevronsUpDown,
        "info" => Lucide::Info,
        "download" => Lucide::Download,
        "external-link" => Lucide::ExternalLink,
        "hash" => Lucide::Hash,
        "eye" => Lucide::Eye,
        "eye-off" => Lucide::EyeOff,
        "history" => Lucide::RotateCcw,
        "message-square-text" => Lucide::MessageSquareText,
        "check" => Lucide::Check,
        "italic" => Lucide::Italic,
        "underline" => Lucide::Underline,
        "ban" => Lucide::Ban,
        "panel-bottom" => Lucide::PanelBottom,
        "panel-left" => Lucide::PanelLeft,
        "keyboard" => Lucide::Keyboard,
        "circle-help" => Lucide::CircleQuestionMark,
        "folder-tree" => Lucide::FolderTree,
        "panel-right-close" => Lucide::PanelRightClose,
        "pencil" => Lucide::Pencil,
        "collapse-subtree" => Lucide::ChevronsDownUp,
        "expand-subtree" => Lucide::ChevronsUpDown,
        "pin-off" => Lucide::PinOff,
        "pin" => Lucide::Pin,
        "app-window" => Lucide::AppWindow,
        "close-circle" => Lucide::CircleX,
        "close-square" => Lucide::SquareX,
        "open-new-window" => Lucide::SquareArrowUpRight,
        "locate" => Lucide::LocateFixed,
        _ => return None,
    })
}

fn resolve(name: &str) -> Lucide {
    alias(name).unwrap_or_else(|| {
        debug_assert!(false, "unknown icon name: {name}");
        Lucide::Circle
    })
}

pub fn icon(name: &'static str, size_px: f32, color: Rgba) -> AnyElement {
    div()
        .flex_shrink_0()
        .size(px(size_px))
        .child(
            svg()
                .data(resolve(name).svg_bytes())
                .size_full()
                .text_color(color),
        )
        .into_any_element()
}

pub fn icon_fg(name: &'static str, size_px: f32) -> AnyElement {
    icon(name, size_px, theme::foreground())
}

pub fn icon_muted(name: &'static str, size_px: f32) -> AnyElement {
    icon(name, size_px, theme::muted_foreground())
}


/// GPUI 资产源：gpui-component 组件按 `icons/<name>.svg` 取图标时，直接从已内嵌的
/// `lucide-static-svg` 数据里返回（与项目图标同源，不额外打包一份图标），其余路径交给
/// gpui-kit-assets 默认资源。
pub struct Assets;

impl gpui::AssetSource for Assets {
    fn load(
        &self,
        path: &str,
    ) -> gpui::Result<Option<std::borrow::Cow<'static, [u8]>>> {
        if let Some(name) = path
            .strip_prefix("icons/")
            .and_then(|rest| rest.strip_suffix(".svg"))
        {
            // 实心星标：Lucide 的 star 是描边图标，首页已收藏状态用填充版（fill=currentColor）。
            if name == "star-filled" {
                let svg = Lucide::Star
                    .svg_str()
                    .replace("fill=\"none\"", "fill=\"currentColor\"");
                return Ok(Some(std::borrow::Cow::Owned(svg.into_bytes())));
            }
            // 项目图标别名（如 refresh -> refresh-cw、history -> rotate-ccw）先按
            // resolve 的映射取，组件 Button/Icon 用的 `icons/<name>.svg` 才和旧 icon() 一致。
            if let Some(icon) = alias(name) {
                return Ok(Some(std::borrow::Cow::Borrowed(icon.svg_bytes())));
            }
            if let Some(icon) =
                Lucide::from_asset_path(&format!("assets/lucide/{name}.svg"))
            {
                return Ok(Some(std::borrow::Cow::Borrowed(icon.svg_bytes())));
            }
        }
        gpui::AssetSource::load(&gpui_kit_assets::Assets, path)
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<gpui::SharedString>> {
        gpui::AssetSource::list(&gpui_kit_assets::Assets, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KNOWN: &[&str] = &[
        "menu",
        "home",
        "plus",
        "x",
        "minus",
        "chevron-left",
        "chevron-right",
        "chevron-down",
        "chevron-up",
        "undo",
        "redo",
        "search",
        "clipboard",
        "clipboard-paste",
        "sigma",
        "scissors",
        "copy",
        "brush",
        "align-left",
        "align-center",
        "align-right",
        "align-top",
        "align-middle",
        "align-bottom",
        "wrap-text",
        "merge-cells",
        "borders",
        "fill",
        "eraser",
        "fill-down",
        "sort",
        "sort-az",
        "percent",
        "currency",
        "table-cells-split",
        "sparkle",
        "table",
        "layout-grid",
        "grid-plus",
        "grid-x",
        "sliders",
        "zoom-in",
        "zoom-out",
        "fit-100",
        "zoom-selection",
        "freeze",
        "view-normal",
        "view-pagebreak",
        "view-layout",
        "ellipsis-vertical",
        "ellipsis",
        "file-spreadsheet",
        "clock",
        "star",
        "panel-left-close",
        "panel-left-open",
        "settings",
        "folder",
        "folder-open",
        "rows-3",
        "list",
        "grid-2x2",
        "trash",
        "arrow-left",
        "arrow-right",
        "refresh",
        "table-2",
        "table-properties",
        "image",
        "shapes",
        "scan",
        "square-check",
        "chart-column",
        "chart-spline",
        "activity",
        "calendar-days",
        "link",
        "message-square-plus",
        "message-square",
        "type",
        "panel-top",
        "text-cursor-input",
        "square-function",
        "omega",
        "pen",
        "lasso-select",
        "mouse-pointer-2",
        "highlighter",
        "pen-tool",
        "spell-check",
        "book-open",
        "lock",
        "shield",
        "languages",
        "palette",
        "paintbrush",
        "ruler",
        "rectangle-horizontal",
        "file",
        "printer",
        "between-horizontal-start",
        "list-ordered",
        "move-horizontal",
        "move-vertical",
        "scaling",
        "book-bookmark",
        "bookmark",
        "tag",
        "arrow-up",
        "arrow-down",
        "circle-exclamation",
        "calculator",
        "arrow-down-up",
        "funnel",
        "rotate-cw",
        "split",
        "split-panes",
        "zap",
        "copy-x",
        "shield-check",
        "chart-line",
        "columns-3",
        "list-plus",
        "list-minus",
        "ungroup",
        "merge",
        "file-text",
        "chevrons-up-down",
        "info",
        "download",
        "external-link",
        "hash",
        "eye",
        "eye-off",
        "history",
        "message-square-text",
        "check",
        "italic",
        "underline",
        "ban",
        "open-new-window",
        "close-square",
        "locate",
    ];

    #[test]
    fn component_icon_assets_follow_project_aliases() {
        for name in [
            "refresh",
            "search",
            "plus",
            "ellipsis-vertical",
            "star",
            "star-filled",
            "trash",
            "ellipsis",
        ] {
            let path = format!("icons/{name}.svg");
            let loaded = gpui::AssetSource::load(&Assets, &path).expect("asset load");
            assert!(loaded.is_some(), "组件图标 {path} 没有加载到资产");
        }
    }

    #[test]
    fn every_known_icon_resolves_to_real_lucide_icon() {
        for name in KNOWN {
            assert_ne!(resolve(name), Lucide::Circle, "{name} 没有映射到 Lucide 图标");
            let svg = resolve(name).svg_bytes();
            assert!(svg.starts_with(b"<svg"), "{name} 的 SVG 数据无效");
        }
    }

    #[test]
    fn every_known_icon_rasterizes_with_ink() {
        let renderer = gpui::SvgRenderer::new(std::sync::Arc::new(()));
        for name in KNOWN {
            let image = renderer
                .render_single_frame(resolve(name).svg_bytes(), 2.0)
                .unwrap_or_else(|err| panic!("{name} 光栅化失败: {err}"));
            let size = image.size(0);
            assert!(
                size.width.0 > 0 && size.width.0 == size.height.0,
                "{name} 尺寸不对: {size:?}"
            );
            let bytes = image.as_bytes(0).expect("frame bytes");
            // BGRA 的 alpha 通道：至少要画出一部分像素
            assert!(
                bytes.chunks_exact(4).any(|px| px[3] > 0),
                "{name} 渲染结果是空白"
            );
        }
    }
}
