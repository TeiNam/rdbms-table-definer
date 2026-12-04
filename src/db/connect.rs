//! DB 연결 옵션(`ConnectOptions`) 빌더 모듈.
//!
//! MySQL / PostgreSQL 커넥션을 만들 때 **URL 문자열 포매팅을 사용하지 않고**
//! sqlx의 타입 안전한 빌더(`MySqlConnectOptions`, `PgConnectOptions`)로 자격
//! 증명을 전달하기 위한 공용 함수를 제공한다.
//!
//! # 왜 URL 포매팅을 쓰지 않는가
//!
//! `mysql://user:pass@host:port/db` 같은 URL은 비밀번호에 `@`, `:`, `/`, `?`,
//! `#`, `%`, 공백 등 URL 예약 문자가 포함되면 파싱이 깨지거나, 사전에 퍼센트
//! 인코딩해 주지 않으면 잘못된 자격 증명이 전달된다. 빌더 API는 값을 그대로
//! 받기 때문에 이스케이프 실수를 원천적으로 차단하며, 로그·에러 메시지에
//! 전체 커넥션 문자열이 조립되어 유출될 위험도 줄인다.
//!
//! # 호환성
//!
//! - `MySqlPool::connect_with(options)` / `PgPool::connect_with(options)` 는 기존
//!   `connect(&url)` 과 동일한 풀을 만든다. 호출부에서는 한 줄만 교체하면 된다.
//! - 반환 값은 sqlx 타입이므로 이후 `.log_statements(...)` 등 sqlx 옵션 체이닝이
//!   그대로 가능하다.

use sqlx::mysql::{MySqlConnectOptions, MySqlSslMode};
use sqlx::postgres::{PgConnectOptions, PgSslMode};

use crate::model::{RunConfig, SslMode};

/// [`RunConfig`]로부터 MySQL 접속 옵션을 빌드한다.
///
/// 메타데이터 조회가 목적이므로 기본 데이터베이스는 `information_schema`로
/// 고정한다. 비밀번호는 [`crate::secret::Password::expose`]로 명시적으로 노출한
/// 뒤 sqlx 내부에 전달된다 — 이 경로 외에는 원문이 외부로 흘러가지 않는다.
///
/// # Examples
///
/// ```
/// use td_export::db::connect::mysql_options;
/// use td_export::model::{DbType, OutputFormat, RunConfig};
/// use td_export::secret::Password;
///
/// let cfg = RunConfig {
///     endpoint: "db.example.com".to_string(),
///     port: 3306,
///     user: "root".to_string(),
///     password: Password::new("p@ss:w/ord".to_string()),
///     target_db: None,
///     except_tables: None,
///     output_format: OutputFormat::Excel,
///     db_type: DbType::MySql,
///     database: None,
///     tls: Default::default(),
///     skip_definer: false,
///     source_label: None,
///     connect_timeout: None,
/// };
/// let _options = mysql_options(&cfg);
/// ```
pub fn mysql_options(config: &RunConfig) -> MySqlConnectOptions {
    let mut options = MySqlConnectOptions::new()
        .host(&config.endpoint)
        .port(config.port)
        .username(&config.user)
        .password(config.password.expose())
        .database("information_schema");
    if let Some(mode) = config.tls.mode {
        options = options.ssl_mode(match mode {
            SslMode::Disable => MySqlSslMode::Disabled,
            SslMode::Prefer => MySqlSslMode::Preferred,
            SslMode::Require => MySqlSslMode::Required,
            SslMode::VerifyCa => MySqlSslMode::VerifyCa,
            SslMode::VerifyFull => MySqlSslMode::VerifyIdentity,
        });
    }
    match &config.tls.ca {
        Some(ca) => options.ssl_ca(ca),
        None => options,
    }
}

/// [`RunConfig`]로부터 PostgreSQL 접속 옵션을 빌드한다.
///
/// `config.database`가 주어지면 그 값을, 없으면 PostgreSQL 기본 DB(`postgres`)를
/// 사용한다. `application_name`은 `td-export`로 고정하여 서버 측 로그·pg_stat_activity
/// 에서 본 도구의 세션을 쉽게 식별할 수 있게 한다.
///
/// # Examples
///
/// ```
/// use td_export::db::connect::pg_options;
/// use td_export::model::{DbType, OutputFormat, RunConfig};
/// use td_export::secret::Password;
///
/// let cfg = RunConfig {
///     endpoint: "db.example.com".to_string(),
///     port: 5432,
///     user: "postgres".to_string(),
///     password: Password::new("p@ss:w/ord".to_string()),
///     target_db: None,
///     except_tables: None,
///     output_format: OutputFormat::Sql,
///     db_type: DbType::Postgres,
///     database: Some("app".to_string()),
///     tls: Default::default(),
///     skip_definer: false,
///     source_label: None,
///     connect_timeout: None,
/// };
/// let _options = pg_options(&cfg);
/// ```
pub fn pg_options(config: &RunConfig) -> PgConnectOptions {
    // database가 None이면 PostgreSQL 기본 DB(`postgres`)로 접속해 카탈로그를 조회한다.
    let db = config.database.as_deref().unwrap_or("postgres");
    // `PgConnectOptions::new()` 이 PGSSLMODE·PGSSLROOTCERT 를 읽으므로 --ssl-mode 를 줬을 때만 덮어쓴다
    let mut options = PgConnectOptions::new()
        .host(&config.endpoint)
        .port(config.port)
        .username(&config.user)
        .password(config.password.expose())
        .database(db)
        .application_name("td-export");
    if let Some(mode) = config.tls.mode {
        options = options.ssl_mode(match mode {
            SslMode::Disable => PgSslMode::Disable,
            SslMode::Prefer => PgSslMode::Prefer,
            SslMode::Require => PgSslMode::Require,
            SslMode::VerifyCa => PgSslMode::VerifyCa,
            SslMode::VerifyFull => PgSslMode::VerifyFull,
        });
    }
    match &config.tls.ca {
        Some(ca) => options.ssl_root_cert(ca),
        None => options,
    }
}

/// 커넥션 풀 획득 기본 시간 제한 — sqlx 기본값과 같다 (`--connect-timeout` 미지정 시)
pub const DEFAULT_CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// 연결 오류에 덧붙일 해결 안내.
///
/// MySQL 8 의 `caching_sha2_password` 전체 인증(서버 재시작 직후 첫 접속 등)은 TLS 가 없으면
/// 서버 RSA 공개키로 비밀번호를 암호화해야 한다. 이 CLI 는 평문 연결에서 공개키를 받는 동작
/// (JDBC 의 `allowPublicKeyRetrieval=true`)을 일부러 켜지 않았으므로, 그때 TLS 를 쓰라고 안내한다.
pub fn connection_hint(error_message: &str) -> Option<&'static str> {
    if error_message.contains("RSA auth backend disabled") {
        return Some(
            "MySQL 8 의 caching_sha2_password 전체 인증은 TLS 없이 할 수 없습니다 \
         (평문 연결에서 서버 공개키를 받는 방식은 보안상 쓰지 않습니다). \
         --ssl-mode 를 prefer·require·verify-ca·verify-full 중 하나로 두고 서버에서 TLS 를 켜세요.",
        );
    }
    // 닫힌 포트·방화벽·잘못된 주소는 sqlx 가 제한 시간까지 재시도한 뒤 원인 없이 이 문구만 남긴다
    error_message.contains("pool timed out").then_some(
        "제한 시간 안에 DB 에 접속하지 못했습니다. Endpoint·Port 가 맞는지, \
         DB 가 켜져 있는지, 방화벽·보안 그룹이 이 PC(또는 bastion)에서의 접속을 허용하는지 확인하세요.",
    )
}

#[cfg(test)]
mod hint_tests {
    use super::*;

    #[test]
    fn rsa_backend_error_gets_tls_hint() {
        let msg = "error communicating with database: RSA auth backend disabled; enable feature `mysql-rsa` (or `rsa` if using sqlx-mysql directly) or use TLS.";
        let hint = connection_hint(msg).unwrap();
        assert!(hint.contains("--ssl-mode"), "{hint}");
        assert!(hint.contains("caching_sha2_password"), "{hint}");
    }

    #[test]
    fn pool_timeout_gets_address_hint() {
        // 닫힌 포트·방화벽이면 sqlx 는 원인 없이 pool timed out 만 남긴다
        let msg = "DB 연결 실패 (127.0.0.1:1): pool timed out while waiting for an open connection";
        let hint = connection_hint(msg).unwrap();
        assert!(hint.contains("Endpoint"), "{hint}");
        assert!(hint.contains("방화벽"), "{hint}");
    }

    #[test]
    fn other_errors_have_no_hint() {
        assert_eq!(connection_hint("Access denied for user 'u'@'h'"), None);
    }
}
