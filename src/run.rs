//! 비즈니스 로직 오케스트레이션 (business logic orchestration).
//!
//! `main.rs`에서 분리된 CLI 실행 진입점. `anyhow::Result`를 반환하여
//! `?` 연산자와 `.context(...)`로 에러 전파를 단일화한다.

use std::sync::Arc;

use anyhow::{Context, Result};
use clap::Parser;

use td_export::{
    concurrency::buffer_metadata,
    config::{self, CliOverrides},
    db::{DbClient, DbClientEnum},
    export::create_exporter,
    model::{DbType, OutputFormat, SchemaDdl, SslMode, TableDef, TlsOptions},
};

/// 테이블 메타데이터 동시 조회 상한.
///
/// MySQL/PostgreSQL 커넥션 풀 크기(4)와 정합하도록 설정한다 (Req 9.2).
/// `buffered(N)`는 입력 순서를 보존하므로 병렬화 후에도 결과 순서가
/// 결정적이며, 출력 파일의 바이트 동일성이 유지된다 (Req 9.4, 9.5).
const METADATA_CONCURRENCY: usize = 4;

/// Table Definition Export - MySQL/PostgreSQL 테이블 정의서 내보내기 도구
///
/// 모든 플래그는 선택사항입니다. 지정되지 않은 값은 실행 시 대화형으로 입력받습니다.
/// 비밀번호는 보안상 CLI 플래그로 받지 않습니다. 프롬프트 또는 `TD_EXPORT_PASSWORD` 환경변수로 입력합니다.
/// `--connect-timeout` 상한(1시간) — 너무 큰 값은 sqlx 안에서 시각 계산 overflow 로 패닉한다
const MAX_CONNECT_TIMEOUT_SECS: u64 = 3600;

#[derive(Parser)]
#[command(
    name = "td-export",
    version,
    about = "Table Definition Export - MySQL/PostgreSQL 테이블 정의서를 Excel/Markdown/SQL로 내보냅니다"
)]
struct Cli {
    /// 출력 포맷: excel, markdown, sql
    #[arg(long, value_name = "FORMAT", value_enum)]
    output: Option<OutputFormat>,

    /// DB 종류: mysql, postgres
    #[arg(long = "db-type", value_name = "TYPE", value_enum)]
    db_type: Option<DbType>,

    /// DB 서버 호스트명 또는 IP
    #[arg(long, value_name = "HOST")]
    endpoint: Option<String>,

    /// DB 서버 포트 (미지정 시 DB 종류별 기본값: mysql=3306, postgres=5432)
    #[arg(long, value_name = "PORT")]
    port: Option<u16>,

    /// DB 사용자명
    #[arg(long, value_name = "USER")]
    user: Option<String>,

    /// PostgreSQL 데이터베이스 이름 (PostgreSQL 전용, 필수)
    #[arg(long, value_name = "NAME")]
    database: Option<String>,

    /// 대상 스키마 목록 (쉼표 구분, 미지정 시 전체 비시스템 스키마)
    #[arg(long = "target-db", value_name = "SCHEMAS", value_delimiter = ',')]
    target_db: Option<Vec<String>>,

    /// 제외 테이블 패턴 (쉼표 구분, 와일드카드 `%` 사용 가능)
    #[arg(long = "except-tables", value_name = "PATTERNS", value_delimiter = ',')]
    except_tables: Option<Vec<String>>,

    /// TLS 접속 방식 — prefer·require 는 서버 인증서를 검증하지 않고, verify-ca 는 CA 서명,
    /// verify-full 은 CA 서명과 호스트 이름까지 검증. TLS 1.2 미지원 구형 서버는 disable.
    /// 미지정 시 prefer (PostgreSQL 은 PGSSLMODE 환경변수가 있으면 그 값)
    #[arg(long = "ssl-mode", value_name = "MODE", value_enum)]
    ssl_mode: Option<SslMode>,

    /// 서버 인증서를 검증할 CA 인증서 파일(PEM) — verify-ca / verify-full 과 함께 사용
    /// (미지정 시 공개 루트 인증서로 검증)
    #[arg(long = "ssl-ca", value_name = "FILE")]
    ssl_ca: Option<std::path::PathBuf>,

    /// 출력 파일을 쓸 디렉터리 (미지정 시 현재 디렉터리). 이미 있는 디렉터리여야 한다
    #[arg(long = "output-dir", value_name = "DIR")]
    output_dir: Option<std::path::PathBuf>,

    /// 출력 파일 이름의 접속 라벨(`{endpoint}` 부분)을 이 값으로 바꾼다 — SSH 터널처럼 실제 접속
    /// 주소(127.0.0.1:임의포트)와 원래 DB 주소가 다를 때 파일 이름을 유지하려는 용도
    #[arg(long = "source-label", value_name = "TEXT")]
    source_label: Option<String>,

    /// 접속해서 스키마 목록만 확인하고 끝낸다 (파일을 만들지 않음) — 성공하면 `Connection OK: N schemas`
    #[arg(long = "check-connection")]
    check_connection: bool,

    /// 접속 대기 시간 제한(초). 미지정 시 30초
    #[arg(long = "connect-timeout", value_name = "SECS", value_parser = clap::value_parser!(u64).range(1..=MAX_CONNECT_TIMEOUT_SECS))]
    connect_timeout: Option<u64>,

    /// 경고(건너뛴 객체·조회 실패)가 하나라도 있으면 출력 파일은 그대로 두고 실패(종료 코드 1)로
    /// 끝낸다 — 불완전한 출력을 성공으로 넘기면 안 되는 자동화용
    #[arg(long)]
    strict: bool,

    /// SQL 출력에서 MySQL 뷰·루틴의 `DEFINER=` 절을 뺀다 — 원본 정의자 계정이 없거나 권한
    /// (SET_ANY_DEFINER·SUPER)이 없는 계정으로 실행할 때. 그러면 실행한 계정이 정의자가 된다
    #[arg(long = "skip-definer")]
    skip_definer: bool,
}

impl Cli {
    /// 파싱된 CLI 인자를 `CliOverrides`로 변환한다.
    ///
    /// `output`과 `db_type`은 `clap::ValueEnum`을 통해 이미 타입 수준에서
    /// 검증되었으므로 추가 파싱이 필요 없다.
    fn into_overrides(self) -> Result<CliOverrides> {
        // --output-dir 로 작업 디렉터리를 바꾸기 전에, 상대 경로 CA 파일을 원래 위치 기준으로 고정한다
        let ssl_ca = self
            .ssl_ca
            .map(|p| {
                std::path::absolute(&p)
                    .with_context(|| format!("--ssl-ca 경로 해석 실패: {}", p.display()))
            })
            .transpose()?;
        Ok(CliOverrides {
            output_format: self.output,
            db_type: self.db_type,
            endpoint: self.endpoint,
            port: self.port,
            user: self.user,
            database: self.database,
            target_db: self.target_db,
            except_tables: self.except_tables,
            tls: TlsOptions::new(self.ssl_mode, ssl_ca)?,
            skip_definer: self.skip_definer,
            source_label: self.source_label,
            connect_timeout: self.connect_timeout.map(std::time::Duration::from_secs),
        })
    }
}

/// 단일 테이블에 대한 메타데이터(컬럼/인덱스/제약/뷰/DDL)를 조회해
/// `TableDef`를 채워 반환한다.
///
/// 실패 시 `tracing::error!`로 로그를 남기고 해당 필드를 비운 채
/// 원본 `TableDef`를 반환한다 (직렬 루프에서 `continue`와 동등한 의미).
/// 이로써 한 테이블의 실패가 다른 테이블 수집을 막지 않는다 (Req 9.3).
async fn enrich_table(
    db: Arc<DbClientEnum>,
    schema: Arc<str>,
    table: TableDef,
    output_format: OutputFormat,
) -> TableDef {
    let started = std::time::Instant::now();
    let table = enrich_table_inner(db, Arc::clone(&schema), table, output_format).await;

    // 추출 시간: 1초 초과 시 구문 없이 시간만 경고 (느린 테이블 식별용)
    let elapsed = started.elapsed();
    if elapsed.as_secs_f64() >= 1.0 {
        tracing::warn!(
            "{}.{} slow extract: {:.2}s",
            schema,
            table.table_name,
            elapsed.as_secs_f64()
        );
    }
    table
}

async fn enrich_table_inner(
    db: Arc<DbClientEnum>,
    schema: Arc<str>,
    mut table: TableDef,
    output_format: OutputFormat,
) -> TableDef {
    match output_format {
        OutputFormat::Excel | OutputFormat::Markdown => {
            if table.general.is_table() {
                // 개별 테이블 실패는 warn 레벨로 로그하여 Req 9.3 충족:
                // "한 테이블의 메타데이터 조회가 실패할 때, 해당 테이블의 에러를
                // 로그하고 다른 테이블의 수집을 계속 진행한다."
                // Req 6.3의 "ERROR 수준 이벤트 단일성"은 이 경로가 warn이어야
                // 성립하므로 두 요구사항이 동시에 만족된다.
                match db.get_columns(&schema, &table.table_name).await {
                    Ok(cols) => table.columns = cols,
                    Err(e) => {
                        tracing::warn!("{} - {}: {}", schema, table.table_name, e);
                        return table;
                    }
                }
                match db.get_indexes(&schema, &table.table_name).await {
                    Ok(idxs) => table.indexes = idxs,
                    Err(e) => {
                        tracing::warn!("{} - {}: {}", schema, table.table_name, e);
                        return table;
                    }
                }
                match db.get_constraints(&schema, &table.table_name).await {
                    Ok(cons) => table.constraints = cons,
                    Err(e) => {
                        tracing::warn!("{} - {}: {}", schema, table.table_name, e);
                        return table;
                    }
                }
            } else if table.general.is_view() {
                match db.get_view_info(&schema, &table.table_name).await {
                    Ok(view) => table.view = Some(view),
                    Err(e) => {
                        tracing::warn!("{} - {}: {}", schema, table.table_name, e);
                        return table;
                    }
                }
            }
        }
        OutputFormat::Sql => match db.get_table_ddl(&schema, &table.table_name).await {
            Ok(ddl) => {
                table.ddl = Some(ddl.create);
                table.ddl_after = ddl.after;
                table.ddl_cross_schema = ddl.cross_schema;
            }
            Err(e) => {
                tracing::warn!("{} - {}: {}", schema, table.table_name, e);
                return table;
            }
        },
    }
    table
}

/// CLI 진입점. 모든 에러는 `anyhow::Error`로 래핑되어 호출자(main)에서 단일
/// 지점으로 로그된다.
pub async fn run() -> Result<()> {
    let cli = Cli::parse();

    // 앱 이름/버전 로그
    tracing::info!("{} {}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));

    // CLI 오버라이드 변환 (clap ValueEnum이 입력값을 이미 검증)
    let strict = cli.strict;
    let check_connection = cli.check_connection;
    let output_dir = cli.output_dir.clone();
    let overrides = cli.into_overrides()?;

    // 비밀번호 등을 묻기 전에 출력 위치부터 검증해 바로 실패시킨다
    if let Some(dir) = &output_dir {
        apply_output_dir(dir)?;
    }

    // 대화식 설정 수집 (CLI 오버라이드가 있는 필드는 프롬프트 생략)
    let config = config::load_config(overrides).context("설정 로드 실패")?;

    let output_format = config.output_format;

    // DB 연결. `Arc`로 감싸서 병렬 메타데이터 수집 시 각 future가 공유할 수
    // 있도록 한다 (`buffered`는 future가 `'static`이어야 함).
    let db = Arc::new(DbClientEnum::connect(&config).await.map_err(|e| {
        let err = anyhow::Error::from(e).context("DB 연결 실패");
        match td_export::db::connect::connection_hint(&format!("{err:#}")) {
            Some(hint) => err.context(hint),
            None => err,
        }
    })?);
    tracing::info!("DB Connect Success");

    // 스키마 목록 조회
    let catalog = db
        .get_schemas(&config)
        .await
        .context("스키마 목록 조회 실패")?;

    if check_connection {
        // 접속 검사만 — 파일을 만들지 않고 끝낸다 (데스크톱 앱이 이 줄을 읽는다)
        tracing::info!("Connection OK: {} schemas", catalog.len());
        return Ok(());
    }

    if catalog.is_empty() {
        // 스키마가 비어있는 경우는 실패 경로: 기존 동작 유지 (exit 1 -> Err 반환)
        anyhow::bail!("Not in Schema.");
    }

    // Exporter 초기화
    let mut exporter = create_exporter(output_format);
    exporter
        .setup(&catalog, &config)
        .context("Exporter 초기화 실패")?;
    tracing::info!("Setup {} Files", output_format.display_name());

    tracing::info!("Get Schema Count : {}", catalog.len());

    // 스키마별 루프
    let mut schema_names: Vec<String> = catalog.keys().cloned().collect();
    schema_names.sort();

    for schema in &schema_names {
        tracing::info!("{} Table Load.", schema);

        // 테이블 목록 조회
        let except = config.except_tables.as_deref().unwrap_or(&[]);
        let tables = db
            .get_tables(schema, except)
            .await
            .with_context(|| format!("테이블 목록 조회 실패: {schema}"))?;

        tracing::info!("{} Table Count : {}", schema, tables.len());
        tracing::info!("{} Table Column/Index/Const Load", schema);

        // 테이블별 메타데이터 수집 — `buffered(N)`으로 최대 N개까지 동시 조회.
        // `buffered`는 입력 순서를 보존하므로 결과 `Vec`의 인덱스 i는 입력
        // `tables[i]`에 대응한다 (Req 9.4). 출력 파일의 바이트 시퀀스가
        // 직렬 버전과 동일해진다 (Req 9.5).
        let schema_arc: Arc<str> = Arc::from(schema.as_str());
        let tables = buffer_metadata(tables, METADATA_CONCURRENCY, |table| {
            let db = Arc::clone(&db);
            let schema = Arc::clone(&schema_arc);
            enrich_table(db, schema, table, output_format)
        })
        .await;

        // 수집된 메타데이터의 누적 메모리 추정 표시
        let schema_bytes: usize = tables.iter().map(TableDef::estimated_size).sum();
        tracing::info!("{} metadata in memory: {}", schema, fmt_bytes(schema_bytes));

        // SQL: 테이블이 참조하는 사용자 타입·시퀀스를 파일 앞에 둔다 (실패해도 테이블은 출력)
        if output_format == OutputFormat::Sql {
            match db.get_schema_ddl(schema).await {
                Ok(ddl) => exporter.set_schema_preamble(schema, ddl),
                Err(e) => {
                    tracing::warn!("{} - 타입/시퀀스 DDL 조회 실패: {}", schema, e);
                    // 파일에 빠졌다는 표시를 남기게 한다 (PostgreSQL 만 쓴다)
                    let failed = SchemaDdl {
                        is_failed: true,
                        ..Default::default()
                    };
                    exporter.set_schema_preamble(schema, failed);
                }
            }
        }

        // 테이블 데이터 기록
        exporter
            .write_tables(schema, &tables)
            .with_context(|| format!("테이블 기록 실패: {schema}"))?;
    }

    // 파일 저장/닫기
    exporter.finish().context("Exporter finish 실패")?;

    let warnings = crate::WARNINGS.load(std::sync::atomic::Ordering::Relaxed);
    match warnings {
        0 => tracing::info!("Export Complete."),
        n => tracing::warn!(
            "Export Complete — 경고 {n}건: 일부 객체가 빠졌을 수 있으니 위 경고를 확인하세요."
        ),
    }
    if strict && warnings > 0 {
        anyhow::bail!("--strict: 경고 {warnings}건 — 출력이 불완전할 수 있어 실패로 처리합니다");
    }
    Ok(())
}

/// 작업 디렉터리를 출력 디렉터리로 바꾼다 — Exporter 가 상대 경로로 파일을 쓰므로 이것만으로 출력 위치가 바뀐다.
fn apply_output_dir(dir: &std::path::Path) -> Result<()> {
    if !dir.is_dir() {
        anyhow::bail!(
            "출력 디렉터리가 없거나 디렉터리가 아닙니다: {}",
            dir.display()
        );
    }
    std::env::set_current_dir(dir)
        .with_context(|| format!("출력 디렉터리로 이동 실패: {}", dir.display()))
}

/// 바이트 수를 사람이 읽기 좋은 단위로 (B / KiB / MiB).
fn fmt_bytes(bytes: usize) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= MIB {
        format!("{:.1}MiB", b / MIB)
    } else if b >= KIB {
        format!("{:.1}KiB", b / KIB)
    } else {
        format!("{bytes}B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssl_ca_relative_path_becomes_absolute() {
        let cli =
            Cli::try_parse_from(["td-export", "--ssl-mode", "verify-ca", "--ssl-ca", "ca.pem"])
                .unwrap();
        let ca = cli.into_overrides().unwrap().tls.ca.unwrap();
        assert!(ca.is_absolute());
        assert_eq!(ca, std::env::current_dir().unwrap().join("ca.pem"));
    }

    #[test]
    fn connect_timeout_rejects_huge_values() {
        // 너무 큰 값은 sqlx 안에서 Instant 덧셈 overflow 패닉을 낸다 — 인자 단계에서 거절
        let huge = Cli::try_parse_from(["td-export", "--connect-timeout", "99999999999"]);
        assert!(huge.is_err());
        assert!(Cli::try_parse_from(["td-export", "--connect-timeout", "3600"]).is_ok());
    }

    #[test]
    fn connect_timeout_flag_parses() {
        let cli =
            Cli::try_parse_from(["td-export", "--check-connection", "--connect-timeout", "10"])
                .unwrap();
        assert!(cli.check_connection);
        assert_eq!(cli.connect_timeout, Some(10));
    }

    #[test]
    fn output_dir_flag_parses() {
        let cli = Cli::try_parse_from(["td-export", "--output-dir", "/tmp/x"]).unwrap();
        assert_eq!(cli.output_dir, Some(std::path::PathBuf::from("/tmp/x")));
    }
}
