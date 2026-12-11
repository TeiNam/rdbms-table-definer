# RDBMS Table Definer

**English** | [한국어](./README-KR.md)

![Rust](https://img.shields.io/badge/Rust-1.100+-orange.svg)
![Tauri](https://img.shields.io/badge/Tauri-2.13-24C8DB.svg)
![JavaScript](https://img.shields.io/badge/JavaScript-ES2020-yellow.svg)
![MySQL](https://img.shields.io/badge/MySQL-5.7+-4479A1.svg)
![PostgreSQL](https://img.shields.io/badge/PostgreSQL-13--18-336791.svg)
![GitHub Actions](https://img.shields.io/badge/GitHub%20Actions-CI/CD-2088FF.svg)
![License](https://img.shields.io/badge/License-MIT-green.svg)

[![Buy Me A Coffee](https://img.shields.io/badge/Buy%20Me%20A%20Coffee-FFDD00?style=for-the-badge&logo=buy-me-a-coffee&logoColor=black)](https://buymeacoffee.com/teinam)

A tool that exports MySQL and PostgreSQL table definitions to Excel (.xlsx), Markdown (.md), and SQL (.sql).

- **Desktop app Table Definer**: Runs the same CLI from a form. Supports saved connections, batch export, and SSH tunnels ([see below](#desktop-app-table-definer-beta)).
- **CLI `td-export`**: For terminals and automation. Supports both interactive prompts and flags.

## Table of Contents

- [Relationship to the Original Project](#relationship-to-the-original-project)
  - [License and Usage Notes](#license-and-usage-notes)
- [Features](#features)
- [Desktop App: Table Definer (Beta)](#desktop-app-table-definer-beta)
  - [Run and Build](#run-and-build)
  - [Verification Scope and Caveats](#verification-scope-and-caveats)
- [Installation](#installation)
  - [Release Binaries (Recommended)](#release-binaries-recommended)
  - [Desktop App Installers](#desktop-app-installers)
  - [Build from Source](#build-from-source)
- [Usage](#usage)
  - [CLI Flags](#cli-flags)
  - [Examples](#examples)
  - [Interactive Prompt Order](#interactive-prompt-order)
- [Output File Formats](#output-file-formats)
  - [Excel ({endpoint}.xlsx)](#excel-endpointxlsx)
  - [Markdown ({schema}({endpoint}).md)](#markdown-schemaendpointmd)
  - [SQL ({schema}({endpoint}).sql)](#sql-schemaendpointsql)
- [Supported Databases](#supported-databases)
  - [MySQL](#mysql)
  - [PostgreSQL](#postgresql)
- [Development](#development)
  - [Pre-Push Checklist](#pre-push-checklist)
  - [MSRV](#msrv)
  - [CI/CD](#cicd)
- [Key Differences from the Original (Go)](#key-differences-from-the-original-go)
  - [Output Compatibility](#output-compatibility)
- [License](#license)

## Relationship to the Original Project

This project is a **Rust reimplementation and enhancement** of [sizzlei/TD-EXPORT](https://github.com/sizzlei/TD-EXPORT) (written in Go), ported with the permission of the original author ([@sizzlei](https://github.com/sizzlei)).

- Output formats stay compatible with the original, byte for byte where possible
- Quality improvements: PostgreSQL support, preserved partial indexes and array types, no N+1 queries for foreign keys, parallel metadata collection
- Released under the same **MIT license** as the original ([LICENSE](./LICENSE))

### License and Usage Notes

- **License**: MIT. The original copyright notice (© 2023 Sizzlei) and this port's copyright notice (© 2026 teinam) are both included.
- **Commercial use**: MIT permits it legally, but out of respect for the effort of the original author and the contributors to this port, **please refrain from commercial use**. Feel free to use it for non-commercial purposes (internal documentation, education, open-source contributions, personal projects, and so on).
- If you need to use it commercially, please contact the original author and the contributors to this port first.

## Features

- **MySQL and PostgreSQL in one tool**: choose the database type with the `--db-type` flag (default: `mysql`)
- Collects table and view metadata from `information_schema` and the system catalogs
- Three output formats: Excel, Markdown, and SQL
- Separate output files per schema
- Wildcard patterns for excluding tables
- Safe password input with no echo (special characters supported)
- Preserves and renders partial-index `WHERE` clauses (PostgreSQL)
- Preserves PostgreSQL array type parameters (`varchar(255)[]`, `numeric(10,2)[]`, and so on)
- UTF-8 output (no BOM)
- Compatible with PostgreSQL 13 to 18
- Extraction metrics: a warning log when a table takes more than 1 second to extract, and an estimate of the memory used by the metadata collected per schema

## Desktop App: Table Definer (Beta)

A Tauri desktop app (`desktop/`) that fills in the same inputs as the CLI through a form and runs it. The app runs the bundled `td-export` CLI and shows its progress log on screen in real time.

![Table Definer main window: connection profiles grouped by environment, output format and folder, export buttons](docs/images/desktop-en.png)

Save your database connections once, group them by environment (prd / stg / dev), and export table definitions for one, several, or all of them in a single click, with no CLI flags to remember. The profiles in the screenshot are sample data.

- **Saved connections**: Saves connection details as profiles. Passwords are stored only in the OS keychain (macOS Keychain, Windows Credential Manager, Linux Secret Service) and never appear in the profile file (`profiles.json`, in the app settings folder).
- **Batch export**: Exports the profiles you check in the list, or all of them, in one go. Profiles run one at a time, and if one fails, the rest continue.
- **Output folder**: To keep profiles that point to the same server from overwriting each other's files, results are saved under `<output folder>/<profile name>/`. The app remembers the last folder you chose. If that folder does not exist when the app starts (it was deleted, or an external disk is missing), the app uses the Downloads folder.
- **Test connection**: The "Test connection" button in the editor checks the connection only, before you save (CLI `--check-connection`, 10-second timeout). It also opens the SSH tunnel as part of the test. If there are 0 target schemas, it shows a warning instead of success.
- **Environment and tags**: Each profile gets an environment (`prd` / `stg` / `dev`, or "unset" if you choose none) and free-form tags (shop, billing, and so on).
- **List**: Each row shows the name, database type, endpoint, port, and tags. The default view groups profiles by environment (prd → stg → dev → unset). Use a group checkbox to select a whole environment, or switch to the "All" view.
- **Run order**: Regardless of the order you selected them in, profiles run in the order prd → stg → dev → unset. Within the same environment, they follow list order.
- **Popups**:
  - The add/edit window does not close when you click outside it. If you have entered anything, it asks for confirmation once when you press Cancel or Esc.
  - The run log window appears only when you export. You cannot close it while a run is in progress, and it does not close automatically when the run ends, so you must click "Close" yourself.
- **Theme**: Follows the OS dark/light setting automatically.
- **SSH tunnel (bastion)**: If you turn on "Use an SSH tunnel (via bastion)" (Korean UI: "SSH 터널 사용") in the editor, the app opens a local port forward with the system `ssh` (OpenSSH) just before the run and closes it afterward.
  - With a tunnel, the profile's Endpoint and Port are the **database address as seen from the bastion**.
  - Authentication: ssh-agent and `~/.ssh/config` (including aliases and ProxyJump), a key file, or an SSH password. The password and key passphrase are stored in the keychain and handed to ssh through `SSH_ASKPASS` at run time. They never appear in command-line arguments.
  - Local port: By default, a free port is assigned automatically on every run, so sessions do not collide. You can also specify a fixed port. The forward is always opened on `127.0.0.1` only.
    - Before assigning a port, the app checks whether it is already in use. It tries to bind to `127.0.0.1`, `0.0.0.0`, `::1`, and `::`, and also tries to connect to `127.0.0.1` and `::1`.
    - Ports that are in use, and ports that other profiles have set as fixed ports, are excluded from automatic assignment.
    - A fixed port is checked the same way, and the run does not start if it is already in use.
  - Host key: A server seen for the first time is trusted automatically and added to `known_hosts` (`StrictHostKeyChecking=accept-new`). If its key changes later, the connection is refused.
  - SSL mode `verify-full` cannot be used with a tunnel. The CLI connects to 127.0.0.1, so the certificate host name does not match. Use `verify-ca` instead.
  - The result file names are the same as for a direct connection, because the original database address is passed through `--source-label`.
  - Verified on macOS with a Docker sshd and MySQL. The behavior of `SSH_ASKPASS` with Windows' built-in OpenSSH has not been verified.

- **Menu and About**
  - macOS app menu: `About Table Definer / Settings… (⌘,) / SSH Connections… / Quit` and so on
  - Windows and Linux: `File > Settings… / SSH Connections…`, `Help > About Table Definer`
  - "About Table Definer" opens an in-app About window. It has the icon, the version (the same number as the CLI), and links to the homepage (rastalion.dev) and GitHub. The same information also appears in small text in the footer at the bottom of the screen. The link addresses are fixed in the app.
- **Settings**
  - Language: 한국어 / English. On first launch it follows the OS language. When you change it, the screen, menus, and app error messages switch immediately. The CLI log lines are not translated (they are Korean only).
  - Update check: Compares the latest GitHub release with the app version, and if there is a newer version, opens the release page in the browser.
  - The automatic check at startup is on by default. A badge appears at the right end of the footer only when there is a new version.
  - The only outbound request is to the GitHub API, and no personal information is sent.
  - If the repository is private, the unauthenticated GitHub API cannot see releases, so the check is shown as failed (the automatic check fails silently).
  - Releases include desktop installers ([see Installation](#desktop-app-installers)).
- **SSH Connections**
  - If several databases share the same bastion, save the bastion details once under "SSH Connections…" in the menu.
  - If you choose "Saved connection" in a profile's SSH section, the profile **points to (references)** that connection. When you change the connection details or password, the change applies immediately to every profile that uses it.
  - The local port (automatic or fixed) is set separately for each profile.
  - A connection that a profile is using cannot be deleted.
  - SSH values you entered manually can be added to the list with "Save as new SSH connection".
  - Connection details are stored in `ssh_connections.json` in the app settings folder, and passwords and key passphrases are stored in the keychain (`ssh-conn:<id>`).

### Run and Build

Prerequisites:

- Rust 1.100 or later (stable)
- Node.js 22 or later
- Linux only: the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) (webkit2gtk 4.1 and others) and a Secret Service implementation (gnome-keyring, KWallet, and so on)

```bash
cd desktop
npm ci
npm run tauri dev     # Run in development (release-builds the root CLI and copies it as a sidecar)
npm run tauri build   # Build the installers
```

### Verification Scope and Caveats

- For the end-to-end SSH tunnel test, see `tunnel_e2e_against_env` in `desktop/src-tauri/src/tunnel.rs`. Provide the `TD_E2E_*` environment variables (sshd port, user, password, and key; database host and password; the app executable to use as askpass; the CLI path; a temporary known_hosts) and run it with `cargo test --lib -- --ignored tunnel_e2e`. It does not touch your `~/.ssh/known_hosts` or config.

- What was verified on macOS:
  - App build and launch, and real keychain save, read, and delete
  - Running the CLI with the same arguments as the app against Docker MySQL 8.4 and PostgreSQL 18
  - Screen flows (in a browser with a mocked Tauri API)
- The click-through flow of creating profiles and running a batch export in the real app window has not been automatically verified yet.
- On Windows and Linux, CI verifies only the build and unit tests.
- You can check whether each OS's keychain works with `cd desktop/src-tauri && cargo test -- --ignored keychain`.
- On macOS, an unsigned development build may show the keychain access prompt again every time you rebuild.
- An unreachable host takes about 30 seconds to end in failure because of connection retries.

## Installation

### Release Binaries (Recommended)

Download the build for your platform from [GitHub Releases](../../releases):

| Platform | Architecture | File |
|----------|--------------|------|
| Linux | x86_64 | `td-export-linux-x86_64.tar.gz` |
| macOS | x86_64 | `td-export-macos-x86_64.tar.gz` |
| macOS | aarch64 (Apple Silicon) | `td-export-macos-aarch64.tar.gz` |
| Windows | x86_64 | `td-export-windows-x86_64.zip` |

### Desktop App Installers

Each release also attaches unsigned Table Definer installers. The version is the same as the CLI.

| Platform | File |
|----------|------|
| macOS (Apple Silicon) | `Table.Definer_<version>_aarch64.dmg` |
| Windows x86_64 | `Table.Definer_<version>_x64_en-US.msi` or `Table.Definer_<version>_x64-setup.exe` |
| Linux x86_64 | `.AppImage`, `.deb`, `.rpm` |

The installers are not code-signed, so the OS warns you on first launch:

- **macOS**: You may see "Table Definer is damaged and can't be opened" or "cannot be verified". Drag the app from the `.dmg` to `Applications`, then remove the quarantine attribute once:

  ```bash
  xattr -dr com.apple.quarantine "/Applications/Table Definer.app"
  ```

  After that, the app opens normally. Do this again after installing each new version. Intel Macs are not built yet.
- **Windows**: When SmartScreen shows "Windows protected your PC", click **More info → Run anyway**.
- **Linux**: Make the AppImage executable with `chmod +x Table.Definer_*.AppImage`, or install the `.deb` / `.rpm` package.

### Build from Source

Prerequisite: Rust 1.100 or later (stable).

```bash
cargo build --release
# Result: target/release/td-export
```

## Usage

```bash
./td-export [OPTIONS]
```

### CLI Flags

| Flag | Default | Description |
|------|---------|-------------|
| `--db-type` | `mysql` | Database type: `mysql`, `postgres` |
| `--output` | `markdown` | Output format: `excel`, `markdown`, `sql` |
| `--endpoint` | — | Database server host name or IP |
| `--port` | MySQL 3306 / PostgreSQL 5432 | Database server port |
| `--user` | — | Database user name |
| `--database` | — | PostgreSQL database name (PostgreSQL only) |
| `--target-db` | — | Target schemas (comma-separated) |
| `--except-tables` | — | Table patterns to exclude (comma-separated, wildcard `%`) |
| `--ssl-mode` | `prefer` (for PostgreSQL, the value of the `PGSSLMODE` environment variable if set) | TLS: `disable`, `prefer`, `require`, `verify-ca`, `verify-full` (see [TLS](#supported-databases)) |
| `--ssl-ca` | — | CA certificate (PEM) used to verify the server certificate. Use with `verify-ca` / `verify-full` |
| `--strict` | — | If there is any warning (skipped objects or failed lookups), leave the output as is and exit with code 1 (for automation) |
| `--skip-definer` | — | Omit the `DEFINER=` clause of MySQL views and routines in SQL output. Use this when running the output as a different account (the account that runs it becomes the definer) |
| `--output-dir` | current directory | Directory to write output files to (must already exist) |
| `--source-label` | — | Sets the connection label in output file names (the `{endpoint}` part) to this value. Use it when the address actually connected to differs from the original database address, as with an SSH tunnel |
| `--check-connection` | — | Connect, list the schemas, and exit (`Connection OK: N schemas`; no files are created) |
| `--connect-timeout` | 30 | Connection wait time limit (seconds) |
| `--help` | — | Show help |
| `--version` | — | Show version information |

> MySQL 8's default authentication (`caching_sha2_password`) cannot connect without TLS when full authentication is required, such as right after a server restart. Fetching the server's public key over a plaintext connection, like JDBC's `allowPublicKeyRetrieval=true`, is not supported for security reasons. If you get this error with `--ssl-mode disable`, use the default `prefer` (or `require` or higher) and enable TLS on the server.

> All flags are optional. Anything you do not specify is requested through an interactive prompt at run time. To keep it out of `ps` and shell history, the password is not accepted as a CLI flag. Enter it at the prompt or through the `TD_EXPORT_PASSWORD` environment variable (if the variable is set, the prompt is skipped, and an empty value is used as is).

### Examples

```bash
# Fully interactive (default output: Markdown)
./td-export

# MySQL + Excel output
./td-export --output excel

# PostgreSQL + Markdown output
./td-export --db-type postgres --endpoint db.example.com --user postgres --database myapp

# Export only specific schemas, with exclusion patterns
./td-export --target-db public,app_schema --except-tables 'tmp_%,log_%'

# Verify the server certificate (for example, the RDS CA bundle)
./td-export --endpoint mydb.xxxx.rds.amazonaws.com --ssl-mode verify-full --ssl-ca global-bundle.pem

# Pass the password through an environment variable and save the results to another folder (for automation)
TD_EXPORT_PASSWORD="$DB_PASSWORD" ./td-export --endpoint db.example.com --user admin --output-dir ./out

# Enable verbose logging
RUST_LOG=debug ./td-export
```

### Interactive Prompt Order

1. **Output Format**: `1) excel`, `2) markdown (default)`, `3) sql`
2. **DB Type**: `1) mysql (default)`, `2) postgres`
3. **Endpoint**: Database server host name or IP (required)
4. **Port**: Port number (press Enter to use the default)
5. **User**: Database user name (required)
6. **Password**: Password (entered without echo; skipped if `TD_EXPORT_PASSWORD` is set)
7. **Database**: PostgreSQL database name (PostgreSQL only)
8. **DB**: Target schemas (comma-separated; press Enter for all)
9. **Exception Tables**: Table patterns to exclude (comma-separated, wildcard `%`)

You can also type names (`excel`, `postgres`, and so on) instead of numbers.

## Output File Formats

So that output from other instances or databases on the same host does not overwrite each other, the `{endpoint}` part of the file name gets `_{port}` appended if the port is not the default (3306/5432), and `@{database}` appended for PostgreSQL (for example, `public(db.local_55432@mydb).md`). Characters not allowed in file names (`/ \ : * ? " < > |`) are replaced with `_`, Windows device names (`NUL`, `CON.x`, and so on) are prefixed with `_`, and names longer than 255 bytes are truncated and given a hash.

### Excel (`{endpoint}.xlsx`)

- One sheet per schema
- One block per table: table name, description, column information, indexes, constraints, table information
- Views (VIEW): include the View Create SQL

### Markdown (`{schema}({endpoint}).md`)

- One file per schema
- Includes a table of contents (Table List) section
- One section per table: general information, column table, indexes (including the `WHERE` clause of partial indexes), constraints
- Index types are shown as `Normal` / `Unique` / `Fulltext` / `Spatial`. Columns keep descending order (`DESC`), prefix length (`col(10)`), expressions (`(lower(name))`), and PostgreSQL `NULLS` and opclass as they are (same in Excel)
- Column defaults: `NULL` (the default is NULL), blank (no default: NOT NULL and generated columns). String and date literals are wrapped in `'...'` to distinguish them from the string `'NULL'` and the empty string `''` (same in Excel)
- So that cell values do not break the table or turn into formatting, line breaks become `<br>`, and `|`, `\`, `` ` ``, `*`, `<`, and the `(` in `](` (which would form a link or image) get a backslash
- Views (VIEW): view information plus the View Create SQL in a code block (language tag `sql`)

### SQL (`{schema}({endpoint}).sql`)

- One file per schema
- Includes a database header comment (`/* Database : ... */`)
- Per table: a table comment (`/* Table : ... */`) plus the original CREATE DDL (terminated by exactly one `;`)
- `DROP TABLE IF EXISTS` statements are not emitted (only the CREATE DDL). However, for safety, tables that contain dangerous identifiers are skipped in the output.
- To make the file runnable as is, foreign key ordering is handled. MySQL turns `FOREIGN_KEY_CHECKS` off briefly at the start of the file and restores the original value at the end, as mysqldump does (it also changes `SQL_MODE` to `NO_AUTO_VALUE_ON_ZERO`, so legacy defaults such as `DEFAULT '0000-00-00 00:00:00'` still run in strict mode). PostgreSQL, like pg_dump, moves foreign keys out of `CREATE TABLE` and collects them as `ALTER TABLE ... ADD CONSTRAINT` statements under `/* Foreign Keys */` at the end of the file (this is also where unvalidated `NOT VALID` constraints and defaults that use another table's identity sequence are added). In PostgreSQL, foreign keys that reference another schema (and defaults that use another schema's identity sequence) are collected in a separate per-schema file, `{schema}({endpoint}).cross-schema-fk.sql`, so they run even when schemas reference each other. Run these files after all the schema files. By name order they come before the schema files, so do not run `*.sql` in sequence. If a re-exported schema has no such statements, the file left by a previous run is deleted. PostgreSQL files end with `/* PostgreSQL database dump complete */`, a marker that the file was written to the end. Where an object could not be looked up or was skipped, the file gets a failure marker (`/* DDL 조회 실패 — 실행 로그의 경고를 확인하세요 */`) in its place.
  ```bash
  for f in *.sql; do case "$f" in *.cross-schema-fk.sql) ;; *) psql -v ON_ERROR_STOP=1 -f "$f" ;; esac; done
  for f in *.cross-schema-fk.sql; do psql -v ON_ERROR_STOP=1 -f "$f"; done
  ```
- Views are emitted after all tables so that they are created after the tables they reference. MySQL views are emitted without the database name, as mysqldump does, so if you select the target database first (`USE`), they are created as is in a database with a different name too.
- The `DEFINER=` clause of MySQL views is left as is by default, as in mysqldump. If you run the output as a different account (for example, the RDS master user), you get `ERROR 1227` unless it has the `SET_ANY_DEFINER` privilege (`SET_USER_ID` in 8.0) or `SUPER`. In that case, export with `--skip-definer` (the account that runs it becomes the definer).
- Functions and extensions used by tables are also emitted. Triggers, events, aggregate functions, and privileges are not emitted.
  - PostgreSQL: Emits `CREATE EXTENSION IF NOT EXISTS ... WITH SCHEMA ... CASCADE` for extensions that are installed in the schema or used by objects in the schema (column types, defaults, constraints, index operator classes, views, and functions). Types, functions, and tables that belong to an extension are not emitted separately, because `CREATE EXTENSION` creates them. If the extension does not exist in the target database, you need the privilege to create it (superuser, or a trusted extension). Functions and procedures are placed before the tables, in dependency order together with the types. Functions that use a table row type (such as `RETURNS SETOF table`) are placed after the tables and before the views (`/* Functions using table row types */`).
  - MySQL: Functions and procedures are wrapped in `DELIMITER ;;` as in mysqldump, and recreated with the `sql_mode` in effect when the routine was created (`--skip-definer` applies here too). On a server with the binary log enabled, creating functions requires the `SUPER` privilege or `log_bin_trust_function_creators=1` (same as mysqldump).
- Like pg_dump, a PostgreSQL file fixes `client_encoding`, `standard_conforming_strings`, `search_path` (empty, since all names are schema-qualified), and `check_function_bodies` (off, since a function body may reference tables created later), and starts with `CREATE SCHEMA IF NOT EXISTS`. User-defined types referenced by tables (enum, domain, composite, and range types, in dependency order) and sequence creation statements are emitted at the very top of the file under `/* Extensions, Types, Sequences & Functions */`, and comments are attached with `COMMENT ON` statements. For partitioned tables, child partitions are appended after the parent DDL with `PARTITION OF`. Materialized views are emitted `WITH NO DATA` (fill the data with `REFRESH`), and foreign tables as `CREATE FOREIGN TABLE ... SERVER ...` (column options as `ALTER FOREIGN TABLE ... ALTER COLUMN ... OPTIONS`). `CREATE SERVER` and USER MAPPING are not emitted, so a server with the same name must exist before you run the file. Column `COLLATE` and, on PostgreSQL 18, NOT NULL constraint names and `NO INHERIT` are also preserved.

## Supported Databases

By default (`--ssl-mode prefer`), the tool connects over TLS if the server supports it (the server certificate is not verified). For PostgreSQL, if you do not pass `--ssl-mode`, it follows the `PGSSLMODE` and `PGSSLROOTCERT` environment variables, as libpq does. This lets you use MySQL 8's default authentication (`caching_sha2_password`) even right after a server restart, and also connect to servers that enforce SSL (`hostssl`, RDS `rds.force_ssl`, and so on).

- `require`: TLS is mandatory (no certificate verification)
- `verify-ca`: verifies that the server certificate is signed by a trusted CA. `verify-full`: additionally verifies that the host name in the certificate matches `--endpoint`. Without `--ssl-ca`, verification uses the public root certificates, so for a private CA or a cloud CA such as RDS, point `--ssl-ca` at the CA bundle file.
- `disable`: does not use TLS. Older servers that do not support TLS 1.2 or later (for example, MySQL 5.7.27 and earlier built with yaSSL, which supports only TLS 1.0/1.1) fail TLS negotiation under `prefer`, so connect to them with `--ssl-mode disable`.

### MySQL

- MySQL 5.7 or later, default port 3306
- Collects metadata from `information_schema`
- Extracts DDL with `SHOW CREATE TABLE`
- Quotes identifiers with backticks (`` ` ``)

### PostgreSQL

- Supports PostgreSQL 13, 14, 15, 16, 17, and 18, default port 5432
- Collects metadata from `information_schema` + `pg_catalog`
- DDL is reconstructed (foreign keys are resolved with a single JOIN query, so there is no N+1). Types use the same `format_type` notation as pg_dump (`integer`, `character varying(11)`, `timestamp(3) without time zone`)
- Child partitions are not listed separately but included in the parent table. Materialized views and foreign tables are supported
- Quotes identifiers with double quotes (`"`)

#### PostgreSQL Privilege Requirements

- `CONNECT` on the database and `USAGE` on the schemas
- `SELECT` on `information_schema` and `pg_catalog`

## Development

```bash
# Run tests (unit + integration + property-based)
cargo test --all-features

# Check formatting
cargo fmt --check

# Lint
cargo clippy --all-targets --all-features -- -D warnings

# Coverage (requires cargo-llvm-cov)
cargo llvm-cov --all-features

# Dependency security audit (requires cargo-audit: cargo install cargo-audit --locked)
cargo audit
```

### Pre-Push Checklist

Checking locally what CI blocks on reduces round trips. Before pushing, pass the following in order:

```bash
cargo fmt --check                                       # 1. Formatting
cargo clippy --all-targets --all-features -- -D warnings # 2. Lint (warnings are errors)
cargo test --all-features                               # 3. Full test suite
cargo audit                                             # 4. Security audit
```

- **When updating dependencies**: After `cargo update`, always run `cargo build` to confirm MSRV (1.100) compatibility. If a new version requires a newer Rust (for example, a transitive crate that requires edition 2024), the CI MSRV job breaks.
- **When changing the edition or MSRV**: Update the notation in `Cargo.toml`, the `.github/workflows/ci.yml` matrix, and the READMEs (English `README.md`, Korean `README-KR.md`) together.
- **Cargo.lock version format**: Your local cargo may rewrite the lock as v4. The CI MSRV must be able to read that format (lock v4 requires Cargo 1.78+).

### MSRV

**Minimum Supported Rust Version**: 1.100 (Rust edition 2024, based on the latest stable)

### CI/CD

- **CI**: `cargo fmt` / `clippy` / `test` / `cargo-llvm-cov` (65% line coverage gate, excluding files that need a database connection) / `cargo audit`, on a matrix of Rust 1.100 and stable
- **Release**: On every push to the `main` branch, automatically bumps the patch version, builds CLI binaries for 4 platforms (linux/macos×2/windows) and desktop installers (macOS aarch64, Windows, Linux), and creates a GitHub Release
  - If a tag with the next number already exists, it is skipped (for example, with an orphan tag `v0.1.53`, the next release is `v0.1.54`). `main` and the tag are pushed together with `--atomic`, and release runs execute one at a time.
  - A push that changes only docs does not trigger a release.
  - `main` is protected by a ruleset that blocks deletion and force pushes. Pull requests and passing checks are not enforced, because the release workflow pushes its version-bump commit to `main` directly and a personal repository cannot exempt GitHub Actions from a ruleset.
  - To release without a new commit (for example, after pushing with `[skip ci]`), run **Actions → Release → Run workflow** on `main`.

## Key Differences from the Original (Go)

| Item | Go version | Rust version |
|------|------------|--------------|
| Runtime | GC | Zero-cost abstractions |
| Error handling | `error` interface | `thiserror` + `anyhow` |
| Logging | `logrus` | `tracing` + `EnvFilter` |
| Excel library | `excelize` | `rust_xlsxwriter` |
| Password input | `terminal.ReadPassword` | `rpassword` + masking wrapper |
| Table metadata collection | Serial | Parallel (`buffered(4)`, order preserved) |
| PostgreSQL support | — | Added |
| Partial-index `WHERE` preservation | — | Added |
| Extraction time/memory metrics | — | Added (slow-table warning + memory estimate) |

### Output Compatibility

The output byte sequence of the original Go version is preserved as far as possible. The following are intentional differences caused by **bug fixes** (PostgreSQL output is a feature the Go version never had, so it is not subject to comparison):

- Markdown VIEW code block: the earlier one-line `` ```{sql}``` `` form is fixed to a standard fenced code block (SQL highlighting now works in GitHub and IDE viewers)
- File names: Markdown and SQL both use `{schema}({endpoint}).{md,sql}`, with a non-default port (`_{port}`) and the PostgreSQL database (`@{database}`) appended so files do not overwrite each other. Characters not allowed in file names become `_`, names that differ only in letter case or would collide get `~2`, Windows device names are prefixed with `_`, and names over 255 bytes are truncated and given a hash
- Column defaults: `DEFAULT NULL` is shown as `NULL`, and string and date literals as `'...'`, to tell apart no default, the empty string, and the string `'NULL'`; the double escaping (`\'`) in expression defaults is removed (binary defaults stay as `0x..`)
- Markdown cell escaping (`|`, line breaks, `\`, `` ` ``, `*`, `<`, `](`): see the Markdown section above
- Indexes: the type (`[Unique]` `[Fulltext]` `[Spatial]`) is distinguished, columns keep `DESC`, prefix length, and expressions, and long indexes are no longer truncated. Multi-column foreign keys are shown on one line, and a foreign key that references another schema is shown as `schema.table`
- Excel sheet names: the 31-character limit, forbidden characters, and duplicates that differ only in letter case are normalized to the rules
- SQL: only CREATE is emitted, with no `DROP TABLE IF EXISTS`, and the header fixes the character set, `FOREIGN_KEY_CHECKS`, and `SQL_MODE` and then restores them. Views are emitted after the tables in reference order and without the database name, and a table whose lookup failed leaves a failure-marker comment instead of an empty `;`. MySQL functions and procedures are also emitted, before the tables, under `/* Routines */`

The intentional typo (`Referance`) has been corrected to `Reference`. This field label differs from the output of the original Go version.

## License

[MIT License](./LICENSE). Copyright (c) 2023 Sizzlei (original), Copyright (c) 2026 teinam (Rust port).
