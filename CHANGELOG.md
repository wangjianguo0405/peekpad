# Changelog

**English** | [简体中文](docs/CHANGELOG.zh-CN.md) | [日本語](docs/CHANGELOG.ja.md)

One section per release. The English section for the version being published
becomes the GitHub release notes and the notes the app shows in Settings →
Update management — so write it for whoever is being asked to install it, not
for whoever wrote the code.

Within a section the entries are grouped: **Added** for what the app could not
do before, **Improved** for what it now does differently, and **Fixed** for
what it used to get wrong. A release with nothing to say under one of them
leaves that group out.

## [0.1.0] - 2026-12-23

### Added

- A native Windows viewer written in Rust with GPUI: workbooks (`xlsx`,
  `xlsm`, `xls`, `xlsb`, `ods`) render the way Excel shows them — layout,
  merged cells, borders, fills and patterns, fonts, number and date formats,
  conditional formatting, notes, validation lists, outline groups, frozen and
  split panes, print-area page-break preview, shapes and embedded pictures.
- Read-only cell text layer (double-click or F2) matching the cell's own
  layout, with text selection and copy; multi-area selection; Ctrl+C as Excel
  text and HTML; session formatting (font, size, bold, italic, underline,
  alignment, wrap, fill, font colour, per-character colour) with undo and redo,
  never written back to the file.
- Plain text, Markdown, PDF, images and a hex preview of unknown binary files
  in the same tabbed window.
- File tabs with drag reordering, context menus and drag-out to tear off a new
  window or move the tab into another Peekpad window; multiple windows in one
  process share a single parsed copy of each workbook; a floating tab ghost
  and grab/grabbing hand cursors follow the pointer while dragging.
- Start page with recent and pinned files, folder browsing, search, multiple
  selection and nine sizes of details/list/tile views; a folder tree beside
  the grid; sheet list and notes sidebars; ribbon tabs, status bar and zoom.
- Workbook search, go-to dialog, shortcuts help, settings (language and update
  preferences), English / Chinese / Japanese interface, and session persistence
  that merges changes made in several windows.
- Update check against GitHub Releases with release notes in Settings.
