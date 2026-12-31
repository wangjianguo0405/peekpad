# Development

**English** | [简体中文](docs/DEVELOPMENT.zh-CN.md)

Peekpad is a native Windows desktop app written in Rust (edition 2024) on
GPUI 0.3 (`gpui` / `gpui_platform`), as a Cargo workspace. The Excel parsing
core is ported from SheetLens (`peekpad-excel`); the shells are not: the UI is
GPUI rather than React/Tauri, and the grid is painted on a GPUI canvas.

## Workspace layout

- `crates/peekpad` — the app: window shell, GPUI views and dialogs, ribbon and
  panels, multi-window and the shared workbook store, update check
- `crates/peekpad-core` — format detection and `Document` dispatch (Excel /
  PDF / Markdown / text / image / binary)
- `crates/peekpad-excel` — workbook reading, layout parsing, number/date
  formats, formula evaluation, conditional formatting, drawings and media
- `crates/peekpad-text`, `crates/peekpad-markdown`, `crates/peekpad-pdf` — the
  other document models

## Building

```bash
cargo run -p peekpad                  # debug
cargo build -p peekpad --release      # target/release/peekpad.exe
cargo check --workspace --all-targets
```

## Tests

```bash
cargo test --workspace
```

- `crates/peekpad` lib tests — session three-way merge, pagination and text
  wrap helpers, icon rasterization, embedded drag cursor loading (hotspots and
  32-bit bitmaps via `GetIconInfo`), i18n key parity
- `tests/grid_logic.rs` — grid geometry logic
- `tests/headless_ui.rs` — headless UI tests on GPUI `TestAppContext` /
  `VisualTestContext`: open documents, simulate mouse and keyboard events
  in-process and assert app state. No real window, system mouse or focus is
  touched. They cover navigation and selection, the cell text layer, freeze and
  split panes, outline groups, shapes and media, welcome page, file tree, tabs,
  multi-window and cross-window tab drag, the shared workbook store, session
  persistence and update preferences
- `crates/peekpad-excel` — reading, formula, number format, conditional
  formatting and drawing unit tests. Seven `#[ignore]` tests read a workbook
  from the developer's own machine via `SHEETLENS_XLSX` (dumps and a profiler)
  and run only on request:

```bash
SHEETLENS_XLSX="C:\path\to\book.xlsx" SHEETLENS_SHEET="Sheet1" \
  cargo test -p peekpad-excel profile_switch -- --ignored --nocapture
```

- `peekpad-core`, `peekpad-text`, `peekpad-markdown`, `peekpad-pdf` — small
  unit suites (format detection, encodings and line indexing, Markdown blocks,
  PDF rasterization)

## Visual checks

Windows GPUI has no headless screenshot backend, so visual styles are verified
by state and layout assertions in the headless tests, and — for the floating
drag ghost window and the cursor assets — by a temporary probe against the real
Windows platform (window geometry/style via Win32, screen bitmap diff before
and after showing the window, cursor hotspot and bitmap via `GetIconInfo`).
Pixel-level visual comparison is still a manual step.

## Where to look next

- [`docs/architecture.md`](docs/architecture.md) — directory-by-directory map of the code
- [`AGENTS.md`](AGENTS.md) — project conventions
- [`RELEASING.md`](RELEASING.md) — release steps
- [`docs/SHEETLENS_ALIGNMENT.md`](docs/SHEETLENS_ALIGNMENT.md) — sheet-lens alignment checklist
