# Output Formats

[← README](../README.md) · **English** · [한국어](output-formats.ko.md)

All output is UTF-8 without a BOM. So that output from other instances or databases on the same host does not overwrite each other, the `{endpoint}` part of the file name gets `_{port}` appended if the port is not the default (3306/5432), and `@{database}` appended for PostgreSQL (for example, `public(db.local_55432@mydb).md`). Characters not allowed in file names (`/ \ : * ? " < > |`) are replaced with `_`, Windows device names (`NUL`, `CON.x`, and so on) are prefixed with `_`, and names longer than 255 bytes are truncated and given a hash.

## Excel (`{endpoint}.xlsx`)

- One sheet per schema
- One block per table: table name, description, column information, indexes, constraints, table information
- Views (VIEW): include the View Create SQL

## Markdown (`{schema}({endpoint}).md`)

- One file per schema
- Includes a table of contents (Table List) section
- One section per table: general information, column table, indexes (including the `WHERE` clause of partial indexes), constraints
- Index types are shown as `Normal` / `Unique` / `Fulltext` / `Spatial`. Columns keep descending order (`DESC`), prefix length (`col(10)`), expressions (`(lower(name))`), and PostgreSQL `NULLS` and opclass as they are (same in Excel)
- Column defaults: `NULL` (the default is NULL), blank (no default: NOT NULL and generated columns). String and date literals are wrapped in `'...'` to distinguish them from the string `'NULL'` and the empty string `''` (same in Excel)
- So that cell values do not break the table or turn into formatting, line breaks become `<br>`, and `|`, `\`, `` ` ``, `*`, `<`, and the `(` in `](` (which would form a link or image) get a backslash
- Views (VIEW): view information plus the View Create SQL in a code block (language tag `sql`)

## SQL (`{schema}({endpoint}).sql`)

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
