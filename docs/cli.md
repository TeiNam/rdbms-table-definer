# td-export CLI

[← README](../README.md) · **English** · [한국어](cli.ko.md)

## CLI Flags

| Flag | Default | Description |
|------|---------|-------------|
| `--db-type` | asked (Enter = `mysql`) | Database type: `mysql`, `postgres` |
| `--output` | asked (Enter = `markdown`) | Output format: `excel`, `markdown`, `sql` |
| `--endpoint` | — | Database server host name or IP |
| `--port` | MySQL 3306 / PostgreSQL 5432 | Database server port |
| `--user` | — | Database user name |
| `--database` | — | PostgreSQL database name (PostgreSQL only) |
| `--target-db` | asked (Enter = all) | Target schemas (comma-separated). System schemas are never included in "all" |
| `--except-tables` | asked (Enter = none) | Table patterns to exclude (comma-separated, wildcard `%`) |
| `--ssl-mode` | `prefer` (for PostgreSQL, the value of the `PGSSLMODE` environment variable if set) | TLS: `disable`, `prefer`, `require`, `verify-ca`, `verify-full` (see [TLS](#supported-databases-and-tls)) |
| `--ssl-ca` | — | CA certificate (PEM) used to verify the server certificate. Use with `verify-ca` / `verify-full` |
| `--strict` | — | If there is any warning (skipped objects or failed lookups), leave the output as is and exit with code 1 (for automation) |
| `--skip-definer` | — | Omit the `DEFINER=` clause of MySQL views and routines in SQL output. Use this when running the output as a different account (the account that runs it becomes the definer) |
| `--output-dir` | current directory | Directory to write output files to (must already exist) |
| `--source-label` | — | Sets the connection label in output file names (the `{endpoint}` part) to this value. Use it when the address actually connected to differs from the original database address, as with an SSH tunnel |
| `--check-connection` | — | Connect, list the schemas, and exit (`Connection OK: N schemas`; no files are created) |
| `--connect-timeout` | 30 | Connection wait time limit (seconds, 1 to 3600) |
| `--help` | — | Show help |
| `--version` | — | Show version information |

> MySQL 8's default authentication (`caching_sha2_password`) cannot connect without TLS when full authentication is required, such as right after a server restart. Fetching the server's public key over a plaintext connection, like JDBC's `allowPublicKeyRetrieval=true`, is not supported for security reasons. If you get this error with `--ssl-mode disable`, use the default `prefer` (or `require` or higher) and enable TLS on the server.

> All flags are optional. Anything you do not specify is requested through an interactive prompt at run time. To keep it out of `ps` and shell history, the password is not accepted as a CLI flag. Enter it at the prompt or through the `TD_EXPORT_PASSWORD` environment variable (if the variable is set, the prompt is skipped, and an empty value is used as is).

## Examples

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

# Automation: password from the environment, answers closed with </dev/null, exit code 1 on any warning
TD_EXPORT_PASSWORD="$DB_PASSWORD" ./td-export --db-type mysql --output excel \
  --endpoint db.example.com --user docs --target-db shop \
  --output-dir ./out --strict </dev/null

# Enable verbose logging
RUST_LOG=debug ./td-export
```

In a script, redirect standard input from `/dev/null`. Every question you did not answer with a flag then takes its default (all schemas, no exclusions, default port), and a missing required value stops the run with an error instead of waiting.

## Interactive Prompt Order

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

## Supported Databases and TLS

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

## Log messages

- A table that takes more than 1 second to extract gets a warning.
- Each schema logs an estimate of the memory its metadata uses.
- Progress lines are in English. `--help`, warnings, and error messages are mostly in Korean.
