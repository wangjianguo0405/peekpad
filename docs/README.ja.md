# Peekpad

[English](../README.md) | [简体中文](README.zh-CN.md) | **日本語**

Rust と GPUI で Windows 向けに書かれた、ローカルファーストの軽量マルチフォーマットビューアです。ブックを開けば、Excel を待たずに Excel が見せる内容を確認できます。プレーンテキスト、Markdown、PDF、画像も同じタブ付きウィンドウで扱えます。

`xlsx`、`xlsm`、`xls`、`xlsb`、`ods` は SheetLens と同じ解析・レイアウトの中核で開きます。古い形式は zip 構造を持たないため、既定のスタイルにフォールバックします。

## 主な機能

- 複数ファイルをタブで同時に開けます。ドラッグで並べ替え、タブストリップの外へドラッグして新しいウィンドウに切り離すか別の Peekpad ウィンドウへ移動、中クリックまたはタブのメニューで閉じる、タブを単独ウィンドウで開くことも可能
- 同一プロセス内の複数ウィンドウ：同じブックを複数ウィンドウで開いても解析は一度だけで共有し、最後のウィンドウが閉じたときに解放
- スタートページ：最近使ったファイルとピン留め、フォルダー閲覧、検索、複数選択、詳細/リスト/タイル各 3 段階の 9 ビュー、グリッド横のフォルダーツリー
- ブックのシート一覧：非表示・ピン留めシート、タブの色、表示/非表示、スクロール可能なシートタブストリップとオーバーフローメニュー、ウィンドウ枠の固定と分割
- ブック内検索、ジャンプ、列フィルター、入力規則のリスト、数式バー
- セル・行/列・複数範囲の選択。Ctrl+C は Excel 形式のテキストと HTML をコピー。セッション内の書式（フォント、サイズ、太字、斜体、下線、配置、折り返し、塗りつぶし、文字色、文字単位の色）と元に戻す/やり直し（ファイルには書き戻しません）
- 条件付き書式、コメント、アウトライン、セル上に浮かぶ図形と埋め込み/外部リンク画像（PNG、JPEG、GIF、BMP、WebP、TIFF、SVG、EMF/WMF）、印刷範囲の改ページプレビュー
- 読み取り専用のセルテキストレイヤー（ダブルクリックまたは F2）：セルと同じレイアウトで選択・コピー可能
- プレーンテキスト、Markdown、PDF、画像（ウィンドウに合わせて拡大縮小）、未知のバイナリの 16 進プレビュー
- 簡体字中国語・英語・日本語の 3 言語。最初はシステム言語に従い、設定で切り替え可能
- GitHub Releases による更新確認と、設定画面でのリリースノート表示

## ビルドと実行

Windows 11 と edition 2024 対応の Rust ツールチェーンが必要です。

```bash
cargo run -p peekpad                # デバッグ実行
cargo build -p peekpad --release    # target/release/peekpad.exe を生成
```

インストール不要のポータブル形式です。テストとヘッドレステストの説明は [DEVELOPMENT.zh-CN.md](DEVELOPMENT.zh-CN.md)（英語は [DEVELOPMENT.md](../DEVELOPMENT.md)）を参照してください。

## 未実装

- 更新の自動ダウンロードとインプレースインストール：現状は GitHub Releases の確認とリリースノート表示のみで、ダウンロードボタンは Releases ページを開きます
- ファイルツリーは同期的に読み込み（読み込み中の表示なし）。スタートページの折りたたみサイドバーのツリーはオーバーレイではなく更新バッジもありません

SheetLens とのファイル単位の対応状況は [SHEETLENS_ALIGNMENT.md](SHEETLENS_ALIGNMENT.md) を参照してください。

## ドキュメント

- [architecture.md](architecture.md) — ディレクトリ・ファイルごとのコード構成
- [DEVELOPMENT.md](../DEVELOPMENT.md) / [DEVELOPMENT.zh-CN.md](DEVELOPMENT.zh-CN.md)
- [AGENTS.md](../AGENTS.md) / [AGENTS.zh-CN.md](AGENTS.zh-CN.md)
- [RELEASING.md](../RELEASING.md) / [RELEASING.zh-CN.md](RELEASING.zh-CN.md)
- [CHANGELOG.ja.md](CHANGELOG.ja.md) / [CHANGELOG.md](../CHANGELOG.md) / [CHANGELOG.zh-CN.md](CHANGELOG.zh-CN.md)
