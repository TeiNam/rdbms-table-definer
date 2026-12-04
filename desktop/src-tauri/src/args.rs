//! 프로필 → td-export CLI 인자. 비밀번호는 여기서 다루지 않는다 (환경변수로만 전달).

use std::ffi::OsString;
use std::path::Path;

use serde::Deserialize;

use crate::profile::{DbKind, Profile};

/// 출력 포맷 — 직렬화 값이 CLI `--output` 값과 같다
#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum OutputFormat {
    Excel,
    Markdown,
    Sql,
}

impl OutputFormat {
    fn cli_value(self) -> &'static str {
        match self {
            OutputFormat::Excel => "excel",
            OutputFormat::Markdown => "markdown",
            OutputFormat::Sql => "sql",
        }
    }
}

/// 쉼표 목록 정규화 — CLI 의 value_delimiter 는 trim 하지 않아 `" app"` 처럼 공백이 섞이면 조용히 빠진다
pub fn normalize_list(s: &str) -> Option<String> {
    let items: Vec<&str> = s
        .split(',')
        .map(str::trim)
        .filter(|i| !i.is_empty())
        .collect();
    (!items.is_empty()).then(|| items.join(","))
}

fn flag(name: &str, value: impl Into<OsString>) -> [OsString; 2] {
    [name.into(), value.into()]
}

/// SSH 터널로 접속할 때 — CLI 는 127.0.0.1:local_port 로 접속하고, 파일 이름 라벨은 원래 DB 주소로
pub struct Via {
    pub local_port: u16,
    pub label: String,
}

pub fn build_args(
    p: &Profile,
    format: OutputFormat,
    strict: bool,
    out_dir: &Path,
    via: Option<&Via>,
) -> Vec<OsString> {
    let port = via
        .map(|v| v.local_port)
        .unwrap_or_else(|| p.port.unwrap_or_else(|| p.db_type.default_port()));
    let endpoint = via.map_or(p.endpoint.trim(), |_| "127.0.0.1");
    let database = match p.db_type {
        DbKind::Postgres => p.database.as_deref().map(|d| flag("--database", d.trim())),
        DbKind::Mysql => None,
    };
    let pairs = [
        Some(flag("--output", format.cli_value())),
        Some(flag("--db-type", p.db_type.cli_value())),
        Some(flag("--endpoint", endpoint)),
        Some(flag("--port", port.to_string())),
        Some(flag("--user", p.user.trim())),
        database,
        normalize_list(&p.target_db).map(|v| flag("--target-db", v)),
        normalize_list(&p.except_tables).map(|v| flag("--except-tables", v)),
        p.ssl_mode.map(|m| flag("--ssl-mode", m.cli_value())),
        p.ssl_ca.as_ref().map(|c| flag("--ssl-ca", c.as_os_str())),
    ];
    let switches = [
        p.skip_definer.then(|| OsString::from("--skip-definer")),
        strict.then(|| OsString::from("--strict")),
    ];
    pairs
        .into_iter()
        .flatten()
        .flatten()
        .chain(switches.into_iter().flatten())
        .chain(
            via.into_iter()
                .flat_map(|v| flag("--source-label", v.label.as_str())),
        )
        .chain(flag("--output-dir", out_dir.as_os_str()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::{DbKind, SslMode};

    fn mysql() -> Profile {
        Profile {
            id: "1".into(),
            name: "a".into(),
            db_type: DbKind::Mysql,
            endpoint: "db.local".into(),
            port: None,
            user: "admin".into(),
            database: Some("ignored".into()),
            target_db: String::new(),
            except_tables: String::new(),
            ssl_mode: None,
            ssl_ca: None,
            skip_definer: false,
            environment: None,
            tags: Vec::new(),
            ssh: None,
            ssh_link: None,
        }
    }

    fn strs(args: &[std::ffi::OsString]) -> Vec<String> {
        args.iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn build_args_via_tunnel() {
        let p = Profile {
            db_type: DbKind::Postgres,
            database: Some("app".into()),
            endpoint: "db.internal".into(),
            ..mysql()
        };
        let via = Via {
            local_port: 15000,
            label: "db.internal@app".into(),
        };
        let args = strs(&build_args(
            &p,
            OutputFormat::Excel,
            false,
            Path::new("/o"),
            Some(&via),
        ));
        let pair = |a: &str, b: &str| args.windows(2).any(|w| w[0] == a && w[1] == b);
        assert!(pair("--endpoint", "127.0.0.1"));
        assert!(pair("--port", "15000"));
        assert!(pair("--source-label", "db.internal@app"));
        assert!(!args.iter().any(|a| a == "db.internal"));
        assert_eq!(&args[args.len() - 2..], ["--output-dir", "/o"]);
    }

    #[test]
    fn build_args_mysql_minimal() {
        let args = strs(&build_args(
            &mysql(),
            OutputFormat::Markdown,
            false,
            Path::new("/out/a"),
            None,
        ));
        assert_eq!(
            args,
            [
                "--output",
                "markdown",
                "--db-type",
                "mysql",
                "--endpoint",
                "db.local",
                "--port",
                "3306",
                "--user",
                "admin",
                "--output-dir",
                "/out/a",
            ]
        );
    }

    #[test]
    fn build_args_postgres_full() {
        let p = Profile {
            db_type: DbKind::Postgres,
            port: Some(55432),
            database: Some("app".into()),
            target_db: "public".into(),
            except_tables: "tmp_%".into(),
            ssl_mode: Some(SslMode::VerifyFull),
            ssl_ca: Some("/ca.pem".into()),
            skip_definer: true,
            ..mysql()
        };
        let args = strs(&build_args(
            &p,
            OutputFormat::Sql,
            true,
            Path::new("/out/a"),
            None,
        ));
        assert_eq!(
            args,
            [
                "--output",
                "sql",
                "--db-type",
                "postgres",
                "--endpoint",
                "db.local",
                "--port",
                "55432",
                "--user",
                "admin",
                "--database",
                "app",
                "--target-db",
                "public",
                "--except-tables",
                "tmp_%",
                "--ssl-mode",
                "verify-full",
                "--ssl-ca",
                "/ca.pem",
                "--skip-definer",
                "--strict",
                "--output-dir",
                "/out/a",
            ]
        );
    }

    #[test]
    fn build_args_normalizes_comma_lists() {
        let p = Profile {
            target_db: "public, app ,".into(),
            except_tables: " , ".into(),
            ..mysql()
        };
        let args = strs(&build_args(
            &p,
            OutputFormat::Excel,
            false,
            Path::new("/o"),
            None,
        ));
        let i = args.iter().position(|a| a == "--target-db").unwrap();
        assert_eq!(args[i + 1], "public,app");
        assert!(!args.contains(&"--except-tables".to_string()));
    }

    #[test]
    fn build_args_never_contains_password() {
        let args = strs(&build_args(
            &mysql(),
            OutputFormat::Excel,
            true,
            Path::new("/o"),
            None,
        ));
        assert!(args.iter().all(|a| !a.to_lowercase().contains("password")));
    }

    #[test]
    fn output_format_deserializes_cli_values() {
        let f: OutputFormat = serde_json::from_str("\"excel\"").unwrap();
        assert_eq!(f, OutputFormat::Excel);
    }
}
