# td-export CLI

[← README](../README.ko.md) · [English](cli.md) · **한국어**

## CLI 플래그

| 플래그 | 기본값 | 설명 |
|--------|--------|------|
| `--db-type` | 물어봄 (엔터 = `mysql`) | DB 종류: `mysql`, `postgres` |
| `--output` | 물어봄 (엔터 = `markdown`) | 출력 포맷: `excel`, `markdown`, `sql` |
| `--endpoint` | — | DB 서버 호스트명 또는 IP |
| `--port` | MySQL 3306 / PostgreSQL 5432 | DB 서버 포트 |
| `--user` | — | DB 사용자명 |
| `--database` | — | PostgreSQL 데이터베이스 이름 (PostgreSQL 전용) |
| `--target-db` | 물어봄 (엔터 = 전체) | 대상 스키마 목록 (쉼표 구분). "전체"에 시스템 스키마는 들어가지 않음 |
| `--except-tables` | 물어봄 (엔터 = 없음) | 제외 테이블 패턴 (쉼표 구분, 와일드카드 `%`) |
| `--ssl-mode` | `prefer` (PostgreSQL은 `PGSSLMODE` 환경변수가 있으면 그 값) | TLS: `disable`, `prefer`, `require`, `verify-ca`, `verify-full` ([TLS](#지원-데이터베이스와-tls) 참고) |
| `--ssl-ca` | — | 서버 인증서를 검증할 CA 인증서(PEM) — `verify-ca`/`verify-full`과 함께 사용 |
| `--strict` | — | 경고(건너뛴 객체·조회 실패)가 하나라도 있으면 출력은 그대로 두고 종료 코드 1로 끝냄 (자동화용) |
| `--skip-definer` | — | SQL 출력에서 MySQL 뷰·루틴의 `DEFINER=` 절을 뺌 — 다른 계정으로 실행할 때 (실행한 계정이 정의자가 됨) |
| `--output-dir` | 현재 디렉터리 | 출력 파일을 쓸 디렉터리 (이미 있는 디렉터리여야 함) |
| `--source-label` | — | 출력 파일 이름의 접속 라벨(`{endpoint}` 부분)을 이 값으로 지정 — SSH 터널처럼 실제 접속 주소가 원래 DB 주소와 다를 때 |
| `--check-connection` | — | 접속해서 스키마 목록만 확인하고 끝냄 (`Connection OK: N schemas`, 파일 만들지 않음) |
| `--connect-timeout` | 30 | 접속 대기 시간 제한(초, 1~3600) |
| `--help` | — | 도움말 |
| `--version` | — | 버전 정보 |

> MySQL 8 의 기본 인증(`caching_sha2_password`)은 서버 재시작 직후처럼 전체 인증이 필요할 때 TLS 없이 접속할 수 없습니다. JDBC 의 `allowPublicKeyRetrieval=true` 처럼 평문 연결에서 서버 공개키를 받는 방식은 보안상 지원하지 않습니다. `--ssl-mode disable` 로 이 오류가 나면 기본값 `prefer`(또는 `require` 이상)를 쓰고 서버의 TLS 를 켜세요.

> 모든 플래그는 선택사항입니다. 지정하지 않은 항목은 실행 시 대화형 프롬프트로 입력받습니다. 비밀번호는 `ps`·셸 히스토리에 남지 않도록 CLI 플래그로 받지 않으며, 프롬프트 또는 `TD_EXPORT_PASSWORD` 환경변수로 입력받습니다 (환경변수가 있으면 프롬프트를 건너뜀, 빈 값도 그대로 사용).

## 실행 예시

```bash
# 완전 대화형 (기본 출력: Markdown)
./td-export

# MySQL + Excel 출력
./td-export --output excel

# PostgreSQL + Markdown 출력
./td-export --db-type postgres --endpoint db.example.com --user postgres --database myapp

# 특정 스키마만 내보내기 + 제외 패턴
./td-export --target-db public,app_schema --except-tables 'tmp_%,log_%'

# 서버 인증서 검증 (예: RDS CA 번들)
./td-export --endpoint mydb.xxxx.rds.amazonaws.com --ssl-mode verify-full --ssl-ca global-bundle.pem

# 자동화: 비밀번호는 환경변수로, 남은 질문은 </dev/null 로 기본값 처리, 경고가 있으면 종료 코드 1
TD_EXPORT_PASSWORD="$DB_PASSWORD" ./td-export --db-type mysql --output excel \
  --endpoint db.example.com --user docs --target-db shop \
  --output-dir ./out --strict </dev/null

# 상세 로그 활성화
RUST_LOG=debug ./td-export
```

스크립트에서는 표준 입력을 `/dev/null` 로 돌리세요. 플래그로 답하지 않은 질문은 기본값(전체 스키마, 제외 없음, 기본 포트)으로 넘어가고, 필수 값이 빠졌으면 기다리지 않고 오류로 끝납니다.

## 대화식 입력 순서

1. **Output Format**: `1) excel`, `2) markdown (default)`, `3) sql`
2. **DB Type**: `1) mysql (default)`, `2) postgres`
3. **Endpoint**: DB 서버 호스트명 또는 IP (필수)
4. **Port**: 포트 번호 (엔터 시 기본값 사용)
5. **User**: DB 사용자명 (필수)
6. **Password**: 비밀번호 (에코 없이 입력, `TD_EXPORT_PASSWORD`가 있으면 생략)
7. **Database**: PostgreSQL 데이터베이스 이름 (PostgreSQL 전용)
8. **DB**: 대상 스키마 목록 (쉼표 구분, 엔터 시 전체)
9. **Exception Tables**: 제외할 테이블 패턴 (쉼표 구분, 와일드카드 `%`)

숫자 대신 이름(`excel`, `postgres` 등) 입력도 그대로 지원합니다.

## 지원 데이터베이스와 TLS

기본(`--ssl-mode prefer`)은 서버가 TLS를 지원하면 TLS로 접속합니다 (서버 인증서는 검증하지 않음). PostgreSQL은 `--ssl-mode`를 주지 않으면 libpq처럼 `PGSSLMODE`·`PGSSLROOTCERT` 환경변수를 따릅니다. 덕분에 MySQL 8 기본 인증(`caching_sha2_password`)을 서버 재시작 직후에도 쓸 수 있고, SSL을 강제하는 서버(`hostssl`, RDS `rds.force_ssl` 등)에도 접속됩니다.

- `require`: TLS 필수 (인증서 검증 없음)
- `verify-ca`: 서버 인증서가 신뢰하는 CA로 서명됐는지 검증, `verify-full`: 여기에 인증서의 호스트 이름이 `--endpoint`와 같은지까지 검증. `--ssl-ca`를 주지 않으면 공개 루트 인증서로 검증하므로, 사설 CA·RDS 같은 클라우드 CA는 CA 번들 파일을 `--ssl-ca`로 지정하세요.
- `disable`: TLS를 쓰지 않습니다. TLS 1.2 이상을 지원하지 않는 구형 서버(예: yaSSL로 빌드된 MySQL 5.7.27 이하 — TLS 1.0/1.1만 지원)는 `prefer`에서 TLS 협상이 실패하므로 `--ssl-mode disable`로 접속하세요.

### MySQL

- MySQL 5.7 이상, 기본 포트 3306
- `information_schema`에서 메타데이터 수집
- `SHOW CREATE TABLE`로 DDL 추출
- 백틱(`` ` ``) 식별자 인용

### PostgreSQL

- PostgreSQL 13, 14, 15, 16, 17, 18 지원, 기본 포트 5432
- `information_schema` + `pg_catalog`에서 메타데이터 수집
- DDL 재구성 방식 (FK 해석은 단일 JOIN 쿼리로 처리 — N+1 없음). 타입은 pg_dump와 같은 `format_type` 표기 (`integer`, `character varying(11)`, `timestamp(3) without time zone`)
- 하위 파티션은 목록에 따로 나오지 않고 부모 테이블에 포함, 머티리얼라이즈드 뷰·외부 테이블 지원
- 큰따옴표(`"`) 식별자 인용

#### PostgreSQL 권한 요구사항

- 데이터베이스에 `CONNECT` + 스키마에 `USAGE` 권한
- `information_schema` 및 `pg_catalog`에 대한 `SELECT` 권한

## 로그

- 추출에 1초가 넘게 걸린 테이블은 경고를 남깁니다.
- 스키마마다 수집한 메타데이터의 메모리 사용량 추정치를 남깁니다.
- 진행 로그는 영어, `--help`·경고·오류 문구는 대부분 한국어입니다.
