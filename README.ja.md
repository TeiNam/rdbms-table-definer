<div align="center">

<img src="desktop/src-tauri/icons/128x128@2x.png" alt="Table Definer のロゴ" width="96">

# RDBMS Table Definer

**稼働中の MySQL・PostgreSQL のスキーマを、読みやすいテーブル定義書に**

[![Latest release](https://img.shields.io/github/v/release/TeiNam/rdbms-table-definer)](https://github.com/TeiNam/rdbms-table-definer/releases/latest)
[![License](https://img.shields.io/github/license/TeiNam/rdbms-table-definer)](LICENSE)
[![Platforms: macOS, Windows, Linux](https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-lightgrey)](#quick-start)

![Rust](https://img.shields.io/badge/Rust-1.100+-000000?logo=rust&logoColor=white)
![Tauri](https://img.shields.io/badge/Tauri-2.13-24C8DB?logo=tauri&logoColor=white)
![MySQL](https://img.shields.io/badge/MySQL-5.7+-4479A1?logo=mysql&logoColor=white)
![PostgreSQL](https://img.shields.io/badge/PostgreSQL-13--18-4169E1?logo=postgresql&logoColor=white)

[![Buy Me A Coffee](https://img.shields.io/badge/Buy%20Me%20A%20Coffee-FFDD00?style=for-the-badge&logo=buy-me-a-coffee&logoColor=black)](https://buymeacoffee.com/teinam)

[ダウンロード](https://github.com/TeiNam/rdbms-table-definer/releases/latest) · [Quick Start](#quick-start) · [デスクトップアプリ](#デスクトップアプリ) · [CLI リファレンス](docs/cli.md) · [出力形式](docs/output-formats.md)

[English](README.md) · [한국어](README.ko.md) · **日本語**

<img src="docs/assets/demo.gif" alt="td-export を実行し、Markdown、MySQL、localhost、shop スキーマ、tmp_% の除外を順に答え、パスワードは表示されないまま入力したあと、できあがった shop(localhost).md でテーブルごとのカラム・インデックス・外部キーを確認する様子" width="800">

</div>

RDBMS Table Definer は、稼働中のデータベースのスキーマを読み取り、テーブル定義書を Excel、Markdown、SQL のファイルとして書き出します。
定義書の納品や更新が必要で、カラムを手作業で表計算ソフトに写したくない人のためのツールです。ターミナルでは `td-export` コマンドを、フォームのほうが使いやすければデスクトップアプリ **Table Definer** を使います。

## できること

- **一度の実行で定義書ができます。** テーブルとビューのカラム、型、デフォルト値、インデックス、外部キー、コメントを、スキーマごとのファイルまたはシートにまとめます。
- **細かい情報が失われません。** 部分インデックスの `WHERE` 句、`DESC` やプレフィックス付きのインデックスカラム、`varchar(255)[]` のような配列型をそのまま残します。
- **実行できる SQL が出ます。** テーブル、ビュー、関数、外部キーの順序を整えて出力するので、別の環境にスキーマを作り直せます。
- **データには触れません。** 読み取るのはメタデータだけで、テーブルの行は参照しません。ファイルは手元のマシンに書き出します。
- **パスワードが見えません。** CLI は画面に表示せずに入力を受け付け、パスワード用のフラグはありません。アプリは OS のキーチェーンに保存します。
- **自動化しやすくなっています。** すべての質問にフラグと環境変数であらかじめ答えられ、`--strict` を付けると、抜けた項目があるときに失敗として終了します。

## Quick Start

スキーマを参照できるデータベースアカウントが必要です。Apple Silicon の Mac では次のように実行します。

```bash
curl -L https://github.com/TeiNam/rdbms-table-definer/releases/latest/download/td-export-macos-aarch64.tar.gz | tar xz
./td-export
```

形式、データベースの種類、アドレス、ユーザー、パスワード、スキーマ、除外するテーブルを順に聞かれます。デフォルト値でよければ Enter を押します。`Export Complete.` と表示されたら、現在のフォルダーに `shop(localhost).md` のようなファイルができています。

ほかの環境では、[最新リリース](https://github.com/TeiNam/rdbms-table-definer/releases/latest)からファイルをダウンロードして展開し、同じように `td-export` を実行します。

| 環境 | CLI | デスクトップアプリ（ベータ） |
|---|---|---|
| macOS、Apple Silicon | `td-export-macos-aarch64.tar.gz` | `.dmg` |
| macOS、Intel | `td-export-macos-x86_64.tar.gz` | なし |
| Windows x86_64 | `td-export-windows-x86_64.zip` | `.msi` または `-setup.exe` |
| Linux x86_64 | `td-export-linux-x86_64.tar.gz` | `.AppImage`、`.deb`、`.rpm` |

質問なしで実行するには、フラグで値を渡します。パスワードは環境変数で渡します。

```bash
TD_EXPORT_PASSWORD="$DB_PASSWORD" ./td-export --db-type postgres --output excel \
  --endpoint db.example.com --user docs --database myapp \
  --target-db public --except-tables 'tmp_%,log_%' </dev/null
```

<details>
<summary>ソースからビルドする</summary>

Rust 1.100 以降が必要です。

```bash
git clone https://github.com/TeiNam/rdbms-table-definer.git
cd rdbms-table-definer
cargo build --release
./target/release/td-export
```

</details>

## 形式を選ぶ

| 形式 | 向いている用途 | ファイル |
|---|---|---|
| Excel | 定義書の納品、表計算ソフトでのレビュー | ブック 1 つ、スキーマごとに 1 シート |
| Markdown | Wiki や Git。変更点が diff で見える | スキーマごとに `.md` 1 つ、テーブル一覧付き |
| SQL | 別のデータベースにスキーマを作り直すとき | スキーマごとに `.sql` 1 つ、`CREATE` 文のみ |

トリガー、イベント、集約関数、権限は出力しません。ファイル名の規則、実行順序、オブジェクトごとの出力方法は[出力形式](docs/output-formats.md)（英語）にあります。

## デスクトップアプリ

<img src="docs/images/desktop-en.png" alt="Table Definer のメイン画面。prd・stg ごとにまとめた接続一覧、出力形式とフォルダー、エクスポートボタンが見える（サンプルデータ、英語表示）" width="800">

Table Definer は接続情報を保存して環境ごとにまとめ、1 つでも複数でもすべてでも、クリックだけで定義書を作ります。SSH の踏み台サーバーを経由した接続もできます。画面は英語と韓国語に対応していて、日本語表示はありません。内部では同じ `td-export` を実行します。

> [!IMPORTANT]
> インストーラーにコード署名がないため、初回は OS が警告を出します。
>
> - **macOS**: アプリを「アプリケーション」に移してから `xattr -dr com.apple.quarantine "/Applications/Table Definer.app"` を実行します（更新のたびに必要です）。
> - **Windows**: **詳細情報 → 実行** をクリックします。
> - **Linux**: AppImage は、先にファイルへ `chmod +x` を実行します。

アプリはベータ版です。SSH トンネル、設定、確認済みの範囲と未確認の範囲は[デスクトップアプリ](docs/desktop-app.md)（英語）に書いてあります。

## ドキュメント

詳しいドキュメントは英語と韓国語で用意しています。リンク先は英語版です。

- [CLI リファレンス](docs/cli.md): すべてのフラグ、TLS、対応データベース、必要な権限
- [出力形式](docs/output-formats.md): Excel・Markdown・SQL の詳細、オリジナルとの違い
- [デスクトップアプリ](docs/desktop-app.md): 接続一覧、SSH トンネル、設定、インストール
- [開発](docs/development.md): ビルド、テスト、リリース
- [Issues](https://github.com/TeiNam/rdbms-table-definer/issues): バグ報告と提案

CLI の `--help`、警告、エラーメッセージはほとんどが韓国語です。

## クレジット

[Sizzlei](https://github.com/sizzlei) が Go で作った [sizzlei/TD-EXPORT](https://github.com/sizzlei/TD-EXPORT) を、作者の許可を得て Rust で再実装し、拡張したものです。[ドキュメントに記した修正](docs/output-formats.md#output-compatibility)を除いて元の出力形式を保ち、PostgreSQL 対応とデスクトップアプリを加えました。

## ライセンス

[MIT](LICENSE)。Copyright © 2023 Sizzlei（オリジナル）、© 2026 teinam（Rust 移植）。
ライセンス上、商用利用は認められています。ただし作者への配慮として、商用で使う前にご連絡をお願いします。
