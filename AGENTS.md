# AGENTS.md

**English** | [简体中文](docs/AGENTS.zh-CN.md)

## Project

**Peekpad** — a local-first, read-only multi-format viewer for Windows
(Rust edition 2024 + GPUI 0.3, Cargo workspace). It is the native Rust/GPUI
sibling of SheetLens: workbook behaviour is aligned file by file with SheetLens,
and the Excel parsing core (`peekpad-excel`) is ported from it unchanged in
behaviour.

- Workbooks (`xlsx`, `xlsm`, `xls`, `xlsb`, `ods`) render layout, merges,
  borders, fills, fonts, number formats, conditional formatting, notes,
  validation, outline groups, frozen/split panes, print-area pagination, shapes
  and embedded pictures the way Excel shows them.
- Other formats: plain text, Markdown, PDF, images, and a hex preview of unknown
  binary files.
- Documents are read-only: formatting, marks, hidden rows/columns, sheet
  colours, shape offsets and filters live only in the session and never write
  back to the file.

## Commands

```bash
cargo run -p peekpad                # debug run
cargo build -p peekpad --release    # target/release/peekpad.exe
cargo check --workspace --all-targets
cargo test --workspace
```

## Tests

- `cargo test --workspace` runs everything: lib tests, `grid_logic`, the
  headless UI suite (`crates/peekpad/tests/headless_ui.rs`), and each parsing
  crate.
- Headless UI tests use GPUI `TestAppContext` / `VisualTestContext` and must
  never create real windows or touch the system mouse, keyboard or foreground
  focus. For GUI verification do not simulate real input — use the headless
  harness, or a probe that only reads Win32 state/screen bitmap diffs.
- Test fixtures are synthetic files written to a temp directory by
  `crates/peekpad/tests/common`; never put real document content, sheet names,
  paths or identifiers into code, tests or samples.
- The `#[ignore]` tests in `peekpad-excel` read a workbook from the developer's
  machine through `SHEETLENS_XLSX` and stay opt-in.

## Stack

- Rust 2024, GPUI 0.3 (`gpui`, `gpui_platform`), Windows 11 only
- Windows APIs via `windows = "0.62"` (`Win32_Foundation`,
  `Win32_Graphics_Gdi`, `Win32_UI_WindowsAndMessaging`), `winreg`,
  `raw-window-handle`
- `peekpad-excel`: calamine, quick-xml, zip, chrono, regex; `peekpad-pdf`:
  hayro; `peekpad-markdown`: pulldown-cmark; `peekpad-text`: encoding_rs,
  chardetng

## Layout

- `crates/peekpad/src/app.rs` — the `Peekpad` window view and app state: open
  documents, tabs, session persistence, undo/redo, find, update check, menus
  and overlays; `open_peekpad_window` opens same-process windows
- `crates/peekpad/src/store.rs` — shared workbook store (parsed workbook shared
  per path across windows, owner window set, release on last close)
- `crates/peekpad/src/native.rs` — Win32 helpers: HWND, cursor position, moving
  and showing the drag ghost window, borderless PopUp fix, window-under-cursor
  hit testing, Chromium grab/grabbing cursors
- `crates/peekpad/src/ui/` — `panels/` (ribbon, file/sheet tabs, sidebars,
  formula bar, status bar, find, scrollbars), `pages/welcome.rs`, `menus/`,
  `dialogs/`, `ghost.rs` (floating drag ghost window), `shell.rs`, `icons.rs`,
  `text_field.rs`, `tooltip.rs`, `clipboard.rs`
- `crates/peekpad/src/views/excel/` — the canvas grid: `model`, `geometry`,
  `style`, `prepare`, `paint`, `decor`, `borders`, `text`, `shapes`,
  `session`, `sheets`, `input`, `copy_html`, `paging`
- `crates/peekpad/src/views/` — text/Markdown, PDF, image views
- `crates/peekpad/locales/` — the three interface locales (`en.json`,
  `zh-CN.json`, `ja.json`); `crates/peekpad/assets/cursors/` — Chromium
  `hand_grab.cur` / `hand_grabbing.cur` with their licence note
- `crates/peekpad-core/src/` — format detection and `Document`
- `crates/peekpad-excel/src/` — ported SheetLens modules: `excel/` (reading,
  search, filters), `layout/`, `numfmt/`, `formula/`, `cond/`, `drawing/`,
  `media.rs`
- `docs/` — architecture map, translations of the top-level docs, and
  `SHEETLENS_ALIGNMENT.md`

For a directory-by-directory map see [`docs/architecture.md`](docs/architecture.md);
building, tests and visual checks are in [`DEVELOPMENT.md`](DEVELOPMENT.md);
releasing is in [`RELEASING.md`](RELEASING.md).

## Conventions

- Keep to the existing project conventions and match neighbouring code.
- Keep changes few and focused; add no new dependency unless necessary.
- Interface strings are added to all three locales at once with the same keys
  (`crates/peekpad/locales/en.json`, `zh-CN.json`, `ja.json`); Chinese is the
  source key style, and the i18n test checks key/placeholder parity.
- Context menus share one fixed category order (item's own actions → tree
  expand/collapse → copy → location/open → pin/rename → close, destructive last).
- Anything Windows-specific lives behind `#[cfg(windows)]` with a no-op
  fallback; headless test windows have no native handle (`native_handle`
  returns `None`), so the Win32 paths degrade gracefully there.
- Multi-window state: each window owns its `Peekpad` and view state (selection,
  session edits, per-sheet views); workbooks are shared through
  `store::SharedStore`; session lists/preferences merge three-way in
  `save_session`; the drag ghost window is recorded in
  `ui::ghost::DragGhostWindow` and destroyed when any window closes.
- `docs/SHEETLENS_ALIGNMENT.md` is the sheet-lens alignment checklist. When a
  feature changes, update the affected row and add a section describing what
  was implemented and what remains unverified.
- Never put real document content (sheet names, identifiers, cell text, local
  paths) into code, tests, samples or docs; keep secrets out of the repo.
