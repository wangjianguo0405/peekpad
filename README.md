# Peekpad

**English** | [简体中文](docs/README.zh-CN.md) | [日本語](docs/README.ja.md)

A fast, local-first viewer for workbooks and everyday documents, written in Rust
with GPUI for Windows. Open a workbook and see what Excel shows — without waiting
for Excel — and keep plain text, Markdown, PDFs and images in the same tabbed
window.

`xlsx`, `xlsm`, `xls`, `xlsb` and `ods` open through the same parsing and layout
core as SheetLens; the older formats have no zip to read, so they fall back to
plain defaults.

## What it does

- Several files open at once as tabs: drag to reorder, drag out of the strip to
  tear off a window or drop into another Peekpad window, close with a middle
  click or from its own menu, or open a tab in a window of its own
- Multiple windows in one process: a workbook opened in several windows is
  parsed once and shared; the last window closing it lets it go
- A start page with recent and pinned files, folder browsing, search, multiple
  selection, nine sizes of details/list/tile views, and a folder tree beside
  the grid
- The workbook's sheet list: hidden and pinned sheets, tab colours, hide and
  unhide, a scrollable sheet tab strip with an overflow menu, freeze and split
  panes
- Workbook search, go-to, column filters, list validation and a formula bar
- Cell, row/column and multi-area selection; Ctrl+C in Excel's own text format
  and as HTML; session formatting (font, size, bold, italic, underline,
  alignment, wrap, fill, font colour, per-character colours) with undo/redo,
  never written back to the file
- Conditional formatting, notes, outline groups, shapes, embedded and linked
  pictures (PNG, JPEG, GIF, BMP, WebP, TIFF, SVG, EMF/WMF) drawn above the cells,
  and the print area as page-break preview shows it
- A read-only cell text layer (double-click or F2) that matches the cell's
  layout, with text selection and copy
- Plain text, Markdown, PDF, images (zoom to fit) and a hex preview of unknown
  binary files
- English, Chinese and Japanese — the system's language at first, switchable in
  Settings
- Update check against GitHub Releases, with release notes in Settings

## Building and running

Requires Windows 11 and a Rust toolchain with edition 2024 support.

```bash
cargo run -p peekpad                # debug build
cargo build -p peekpad --release    # portable exe at target/release/peekpad.exe
```

Nothing is installed. See [DEVELOPMENT.md](DEVELOPMENT.md) for tests and the
headless test harness.

## Not implemented

- Automatic download and in-place installation of updates: Peekpad checks GitHub
  Releases and shows release notes; the download button opens the Releases page
- The file tree reads folders synchronously (no loading state), the start
  page's collapsed-sidebar tree is not an overlay and has no update badge

The file-by-file status against SheetLens lives in
[docs/SHEETLENS_ALIGNMENT.md](docs/SHEETLENS_ALIGNMENT.md).

## Documentation

- [DEVELOPMENT.md](DEVELOPMENT.md) — building, testing and the headless UI tests ([简体中文](docs/DEVELOPMENT.zh-CN.md))
- [docs/architecture.md](docs/architecture.md) — directory-by-directory map of the code
- [AGENTS.md](AGENTS.md) — project conventions ([简体中文](docs/AGENTS.zh-CN.md))
- [RELEASING.md](RELEASING.md) — release steps ([简体中文](docs/RELEASING.zh-CN.md))
- [CHANGELOG.md](CHANGELOG.md) — release notes ([简体中文](docs/CHANGELOG.zh-CN.md), [日本語](docs/CHANGELOG.ja.md))
- [docs/SHEETLENS_ALIGNMENT.md](docs/SHEETLENS_ALIGNMENT.md) — SheetLens alignment checklist
