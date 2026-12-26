<div align="center">

<img src="desktop/src-tauri/icons/128x128@2x.png" alt="Table Definer logo" width="96">

# RDBMS Table Definer

**Turn a live MySQL or PostgreSQL schema into table documentation people can read**

[![Latest release](https://img.shields.io/github/v/release/TeiNam/rdbms-table-definer)](https://github.com/TeiNam/rdbms-table-definer/releases/latest)
[![License](https://img.shields.io/github/license/TeiNam/rdbms-table-definer)](LICENSE)
[![Platforms: macOS, Windows, Linux](https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-lightgrey)](#quick-start)

![Rust](https://img.shields.io/badge/Rust-1.100+-000000?logo=rust&logoColor=white)
![Tauri](https://img.shields.io/badge/Tauri-2.13-24C8DB?logo=tauri&logoColor=white)
![MySQL](https://img.shields.io/badge/MySQL-5.7+-4479A1?logo=mysql&logoColor=white)
![PostgreSQL](https://img.shields.io/badge/PostgreSQL-13--18-4169E1?logo=postgresql&logoColor=white)

[![Buy Me A Coffee](https://img.shields.io/badge/Buy%20Me%20A%20Coffee-FFDD00?style=for-the-badge&logo=buy-me-a-coffee&logoColor=black)](https://buymeacoffee.com/teinam)

[Download](https://github.com/TeiNam/rdbms-table-definer/releases/latest) · [Quick Start](#quick-start) · [Desktop app](#desktop-app) · [CLI reference](docs/cli.md) · [Output formats](docs/output-formats.md)

**English** · [한국어](README.ko.md) · [日本語](README.ja.md)

<img src="docs/assets/demo.gif" alt="Running td-export, answering its questions (Markdown, MySQL, localhost, schema shop, skip tmp_%) with the password never shown, then scrolling through the generated shop(localhost).md with columns, indexes, and foreign keys for each table" width="800">

</div>

RDBMS Table Definer reads the schema of a running database and writes table definitions as Excel, Markdown, or SQL files.
It is for people who have to hand over or keep up table documents and do not want to copy columns into a spreadsheet by hand. Use the `td-export` command in a terminal, or the **Table Definer** desktop app if you prefer a form.

## What you get

- **A document from one run.** Tables and views come out with columns, types, defaults, indexes, foreign keys, and comments, one file or sheet per schema.
- **The details survive.** Partial-index `WHERE` clauses, `DESC` and prefix index columns, and array types such as `varchar(255)[]` are kept, not flattened.
- **SQL you can run.** The SQL output orders tables, views, functions, and foreign keys so the file can recreate the schema elsewhere.
- **Your data stays out of it.** It reads metadata only, never table rows, and writes files on your machine.
- **Passwords stay hidden.** The CLI asks without echo and has no password flag. The app keeps passwords in the OS keychain.
- **Ready for automation.** Every question can be answered up front with flags and an environment variable, and `--strict` fails the run if anything was skipped.

## Quick Start

You need a database account that can see the schema. On a Mac with Apple Silicon:

```bash
curl -L https://github.com/TeiNam/rdbms-table-definer/releases/latest/download/td-export-macos-aarch64.tar.gz | tar xz
./td-export
```

Answer the questions: format, database type, address, user, password, schemas, tables to skip. Press Enter to accept a default. When you see `Export Complete.`, the file is in the current folder, for example `shop(localhost).md`.

On other systems, download the file from the [latest release](https://github.com/TeiNam/rdbms-table-definer/releases/latest), unpack it, and run `td-export` the same way.

| System | CLI | Desktop app (beta) |
|---|---|---|
| macOS, Apple Silicon | `td-export-macos-aarch64.tar.gz` | `.dmg` |
| macOS, Intel | `td-export-macos-x86_64.tar.gz` | not available |
| Windows x86_64 | `td-export-windows-x86_64.zip` | `.msi` or `-setup.exe` |
| Linux x86_64 | `td-export-linux-x86_64.tar.gz` | `.AppImage`, `.deb`, or `.rpm` |

To run without questions, pass flags. The password goes in an environment variable.

```bash
TD_EXPORT_PASSWORD="$DB_PASSWORD" ./td-export --db-type postgres --output excel \
  --endpoint db.example.com --user docs --database myapp \
  --target-db public --except-tables 'tmp_%,log_%' </dev/null
```

<details>
<summary>Build from source</summary>

Rust 1.100 or later is required.

```bash
git clone https://github.com/TeiNam/rdbms-table-definer.git
cd rdbms-table-definer
cargo build --release
./target/release/td-export
```

</details>

## Pick a format

| Format | Good for | Files |
|---|---|---|
| Excel | Handing over a document, reviews in a spreadsheet | One workbook, one sheet per schema |
| Markdown | Wikis and Git, where changes show up in a diff | One `.md` per schema, with a table list |
| SQL | Recreating the schema in another database | One `.sql` per schema, `CREATE` statements only |

Triggers, events, aggregate functions, and privileges are not exported. [Output formats](docs/output-formats.md) covers file names, run order, and how each object is written.

## Desktop app

<img src="docs/images/desktop-en.png" alt="Table Definer main window with connections grouped by prd and stg, output format and folder, and the export buttons (sample data)" width="800">

Table Definer saves your connections, groups them by environment, and exports one, several, or all of them with a click. It can also go through an SSH bastion. The interface is in English or Korean and it runs the same `td-export` inside.

> [!IMPORTANT]
> The installers are not code-signed, so the system warns you the first time.
>
> - **macOS**: drag the app to Applications, then run `xattr -dr com.apple.quarantine "/Applications/Table Definer.app"` (again after each update).
> - **Windows**: click **More info → Run anyway**.
> - **Linux**: for the AppImage, run `chmod +x` on the file first.

The app is in beta. [Desktop app](docs/desktop-app.md) describes SSH tunnels, settings, and what has and has not been tested.

## Documentation

- [CLI reference](docs/cli.md): all flags, TLS, supported databases, required privileges
- [Output formats](docs/output-formats.md): Excel, Markdown, and SQL in detail, and differences from the original
- [Desktop app](docs/desktop-app.md): connections, SSH tunnels, settings, installation
- [Development](docs/development.md): building, tests, releases
- [Issues](https://github.com/TeiNam/rdbms-table-definer/issues): bug reports and suggestions

`--help`, warnings, and error messages in the CLI are mostly in Korean.

## Credits

This is a Rust reimplementation and extension of [sizzlei/TD-EXPORT](https://github.com/sizzlei/TD-EXPORT), written in Go by [Sizzlei](https://github.com/sizzlei), made with the author's permission. It keeps the original output format apart from [documented fixes](docs/output-formats.md#output-compatibility), and adds PostgreSQL support and the desktop app.

## License

[MIT](LICENSE). Copyright © 2023 Sizzlei (original), © 2026 teinam (Rust port).
The license allows commercial use. As a courtesy to the authors, we ask that you contact them before using it commercially.
