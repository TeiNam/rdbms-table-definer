# td-export 데스크톱 GUI 구현 계획

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** CLI에 `--output-dir`과 `TD_EXPORT_PASSWORD`를 추가한다. 그 CLI를 사이드카로 실행하는 Tauri 데스크톱 앱(프로필 저장, 선택·전체 일괄 생성, 실시간 로그)을 만든다.

**Architecture:**
- 루트 크레이트(CLI)는 두 입력 경로만 추가한다.
- `desktop/src-tauri`는 독립 Cargo 프로젝트다.
  - 프로필 JSON 저장과 키체인(`keyring`)을 맡는다.
  - 프로필 → CLI 인자 변환을 맡는다.
  - `tokio::process`로 CLI를 순차 실행하고 stdout/stderr를 `tauri::ipc::Channel`로 보낸다.
- 프런트엔드는 번들러 없는 정적 HTML/CSS/JS이고, `window.__TAURI__`를 쓴다.

**Tech Stack:** Rust 2024, Tauri 2.13(`tauri`, `tauri-build` 2.8, `tauri-plugin-dialog` 2.9), `keyring` 4.2(기본 feature `v1`), `serde`/`serde_json`, `tokio`(process, io-util), `@tauri-apps/cli` 2.13(npm), `@fontsource/ibm-plex-sans`, `@fontsource/jetbrains-mono`

**Spec:** `docs/superpowers/specs/2026-12-04-desktop-gui-design.md`

## 설계 문서와 다른 점 (계획 단계 결정)
- **`tauri-plugin-shell` 대신 `tokio::process::Command`를 쓴다.** shell 플러그인은 자식의 stdin을 파이프로 열어 둔다. 그러면 CLI가 대상 스키마·제외 테이블 프롬프트에서 멈출 수 있다. `Stdio::null()`을 명시해야 "stdin을 닫는다"는 요구가 확실해진다.
  - 사이드카 경로는 Tauri가 `externalBin`을 복사하는 위치(실행 파일과 같은 디렉터리, triple 접미사 제거)에서 직접 찾는다.
  - 프런트엔드에 shell 권한을 주지 않는다는 원칙은 그대로다.
- **`keyring` 4.2는 기본 feature `v1`만 켠다.** 이것만으로 macOS 키체인, Windows 자격 증명 관리자, Linux Secret Service(zbus)가 자동으로 선택된다. API: `keyring::Entry::new(service, user)?`, `.set_password`, `.get_password`, `.delete_credential`. 항목이 없으면 `keyring::Error::NoEntry`가 난다 (`keyring_core` 재수출, 구현할 때 확인).
- **한글 글리프는 시스템 폰트로 대체한다.** IBM Plex Sans(latin)에는 한글이 없다. `font-family` 대체 목록에 `"Apple SD Gothic Neo", "Malgun Gothic", "Noto Sans KR"`을 둔다.

## Global Constraints
- CLI 출력 파일의 바이트와 기존 플래그·프롬프트 동작이 바뀌면 안 된다.
- 비밀번호는 명령줄 인자, 로그, 에러 메시지, `profiles.json`에 절대 넣지 않는다. CLI에는 환경변수 `TD_EXPORT_PASSWORD`로만 넘긴다.
- 루트 크레이트의 MSRV는 1.94로 유지한다. 루트 `Cargo.toml`에 의존성을 추가하지 않는다.
- `desktop/src-tauri/Cargo.toml`에 빈 `[workspace]`를 둔다. 루트 크레이트의 CI와 릴리즈에 섞이지 않게 하기 위해서다.
- 의존성 버전은 위 Tech Stack에 적은 최신 stable을 쓴다. 3.x 알파는 금지한다.
- 프런트엔드에 shell 권한을 주지 않는다. capability에는 `core:default`, `dialog:default`만 넣는다.
- 결과는 `<저장 폴더>/<folder_name(프로필 이름)>/`에 쓴다.
- 일괄 실행은 순차로 진행한다. 한 프로필이 실패해도 계속하고, 동시에 두 번 실행하는 것은 거절한다.
- 색은 CSS 변수로만 쓴다. 값은 spec의 "색 토큰" 표를 그대로 옮긴다. 경고색은 `#F59E0B`다.
- 폰트는 앱에 번들한다. CDN을 쓰지 않고 CSP는 `'self'`로 둔다.
- 코드 주석과 사용자 문구는 한국어로 쓰고, 식별자는 영어로 쓴다.
- 커밋 메시지는 `<type>: <한국어 설명>` 형식이다.

## Review Focus
1. **프로필 이름이 경로처럼 생긴 경우**(`../x`, `a/b`, `CON`, `  .hidden. `): 저장 폴더 밖으로 나가거나 Windows 장치 이름이 되면 안 된다. Task 4 `folder_name_*` 테스트로 고정한다.
2. **대소문자만 다른 프로필 이름**(`Prod`와 `prod`): macOS와 Windows 파일 시스템에서는 같은 폴더가 되어 결과를 덮어쓴다. 중복 검사는 대소문자를 구분하지 않는다. Task 4 `validate_rejects_case_insensitive_duplicate`.
3. **쉼표 목록에 공백이나 빈 항목**(`"public, app ,"`): CLI의 `value_delimiter`는 trim하지 않는다. 그래서 `" app"` 스키마를 찾다가 조용히 빠진다. Task 6 `build_args_normalizes_comma_lists`.
4. **자식 출력에 UTF-8이 아닌 바이트나 CRLF가 섞인 경우**: `lines()`는 UTF-8이 아니면 에러로 스트림을 끊는다. lossy 디코드를 쓰고 `\r`을 제거한다. Task 6 `decode_line_*`.
5. **`profiles.json`이 깨진 경우나 사이드카 바이너리가 없는 경우**: 목록을 덮어써서 날리면 안 되고, 일괄 실행이 패닉하면 안 된다. Task 4 `load_corrupt_file_keeps_backup`, Task 6 `run_one_missing_binary_reports_error`.

---

## 파일 구조

| 파일 | 책임 |
|---|---|
| `src/config.rs` (수정) | `TD_EXPORT_PASSWORD` 읽기 |
| `src/run.rs` (수정) | `--output-dir` 플래그와 작업 디렉터리 변경, `--ssl-ca` 절대 경로화 |
| `tests/cli_binary_test.rs` (신규) | 실제 바이너리를 stdin 없이 실행하는 통합 테스트 |
| `desktop/package.json`, `desktop/scripts/prepare-sidecar.mjs` | Tauri CLI, 사이드카 복사, 폰트 복사 |
| `desktop/src-tauri/{Cargo.toml,build.rs,tauri.conf.json,capabilities/default.json,icons/}` | Tauri 설정 |
| `desktop/src-tauri/src/main.rs` | `td_export_desktop::run()` 호출만 |
| `desktop/src-tauri/src/lib.rs` | Builder, 플러그인, state, 커맨드 등록 |
| `desktop/src-tauri/src/profile.rs` | `Profile` 타입, 검증, `folder_name`, `ProfileStore`(원자적 저장) |
| `desktop/src-tauri/src/secrets.rs` | 키체인 래퍼 |
| `desktop/src-tauri/src/commands.rs` | 프로필 CRUD 커맨드 |
| `desktop/src-tauri/src/args.rs` | `Profile` → CLI 인자 |
| `desktop/src-tauri/src/runner.rs` | 사이드카 실행, 줄 스트리밍, `run_batch` 커맨드 |
| `desktop/ui/{index.html,styles.css,app.js,fonts/}` | 화면 |
| `.github/workflows/desktop.yml` (신규) | 3 OS 빌드와 테스트 |
| `.github/workflows/release.yml` (수정) | `desktop/**` 변경만으로는 CLI 릴리즈가 일어나지 않게 함 |
| `.gitignore`, `README.md` (수정) | 무시 목록, 문서 |

---

### Task 1: CLI — `TD_EXPORT_PASSWORD` 환경변수

**Files:**
- Modify: `src/config.rs` (6번 단계, 비밀번호 읽기 부분 약 184–191행)
- Test: `src/config.rs` `#[cfg(test)] mod tests`, `tests/cli_binary_test.rs` (신규)

**Interfaces:**
- Produces: `pub const PASSWORD_ENV: &str = "TD_EXPORT_PASSWORD";` (`td_export::config`)
- Produces: `fn password_from_env(value: Option<std::ffi::OsString>) -> Result<Option<Password>, AppError>` (private)
  - `None`이면 `Ok(None)`으로 프롬프트를 띄운다.
  - UTF-8이면 `Ok(Some)`이다. 빈 문자열도 `Some`이다.
  - UTF-8이 아니면 `AppError::InputRead { source: io::Error::new(InvalidData, "TD_EXPORT_PASSWORD 값이 UTF-8 이 아닙니다") }`이다.

- [ ] **Step 1: 단위 테스트 작성** (`src/config.rs` tests)

```rust
#[test]
fn password_from_env_none_means_prompt() {
    assert!(password_from_env(None).unwrap().is_none());
}
#[test]
fn password_from_env_keeps_value_verbatim() {
    let pw = password_from_env(Some("p@ss w:rd/%".into())).unwrap().unwrap();
    assert_eq!(pw.expose(), "p@ss w:rd/%");
}
#[test]
fn password_from_env_empty_is_valid_password() {
    assert_eq!(password_from_env(Some("".into())).unwrap().unwrap().expose(), "");
}
#[cfg(unix)]
#[test]
fn password_from_env_non_utf8_is_error_without_leaking() {
    use std::os::unix::ffi::OsStringExt;
    let err = password_from_env(Some(std::ffi::OsString::from_vec(vec![0x66, 0xff]))).err().unwrap();
    assert!(err.to_string().contains("TD_EXPORT_PASSWORD"));
}
```

- [ ] **Step 2: 실패 확인**: `cargo test --lib password_from_env` → 컴파일 에러(함수 없음)
- [ ] **Step 3: 구현**
  - `load_config`의 6번 단계를 바꾼다. `password_from_env(std::env::var_os(PASSWORD_ENV))?`가 `Some`이면 그 값을 쓰고, `None`일 때만 기존 `print!("Password : ")`와 `rpassword` 경로로 간다.
  - 파일 상단 doc 주석과 `src/run.rs`의 `Cli` doc("비밀번호는 항상 프롬프트로만")을 "프롬프트 또는 `TD_EXPORT_PASSWORD` 환경변수"로 고친다.
- [ ] **Step 4: 통합 테스트 작성** (`tests/cli_binary_test.rs`)
  - 헬퍼 `run_cli(args: &[&str], envs: &[(&str, &str)]) -> (Option<i32>, String)`를 만든다.
    - `std::process::Command::new(env!("CARGO_BIN_EXE_td-export"))`로 실행한다.
    - stdin은 `Stdio::null()`로, `NO_COLOR=1`을 넣는다.
    - stdout과 stderr를 합쳐서 반환한다.
    - 10초 데드라인으로 `try_wait`를 폴링한다. 넘기면 kill하고 `panic!("CLI가 입력 대기로 멈춤")`한다.
  - 테스트 `env_password_skips_prompt_and_empty_lists_default`:
    - args: `--output markdown --db-type mysql --endpoint 127.0.0.1 --port 1 --user u`
    - env: `TD_EXPORT_PASSWORD=secret-xyz`
    - 단언:
      - 종료 코드 `Some(1)`
      - 출력에 `"DB 연결 실패"` 포함
      - `"Password :"` 미포함
      - `"secret-xyz"` 미포함
    - 대상 스키마와 제외 테이블 프롬프트는 stdin EOF로 빈 값이 되어 연결 단계까지 간다. spec의 stdin 닫힘 경로를 검증하는 테스트다.
- [ ] **Step 5: 통과 확인**: `cargo test --lib password_from_env && cargo test --test cli_binary_test` → PASS
- [ ] **Step 6: 커밋**: `git commit -m "feat: TD_EXPORT_PASSWORD 환경변수로 비밀번호 입력 지원"`

### Task 2: CLI — `--output-dir`

**Files:**
- Modify: `src/run.rs` (`Cli` 구조체, `into_overrides`, `run()`)
- Modify: `README.md` (CLI 플래그 표, 비밀번호 안내, 실행 예시)
- Test: `src/run.rs` `#[cfg(test)] mod tests`, `tests/cli_binary_test.rs`

**Interfaces:**
- Produces: CLI 플래그 `--output-dir <DIR>` (`Option<PathBuf>`, `value_name = "DIR"`)
- Produces: `fn apply_output_dir(dir: &std::path::Path) -> anyhow::Result<()>` (private)
  - `dir.is_dir()`가 아니면 `bail!("출력 디렉터리가 없거나 디렉터리가 아닙니다: {}", dir.display())`
  - 디렉터리이면 `std::env::set_current_dir(dir)`

- [ ] **Step 1: 단위 테스트 작성** (`src/run.rs` tests)
  - `ssl_ca_relative_path_becomes_absolute`
    - `Cli::try_parse_from(["td-export","--ssl-mode","verify-ca","--ssl-ca","ca.pem"])`를 `into_overrides()`로 변환한다.
    - `tls.ca`는 `Some(p)`이고 `p.is_absolute()`여야 한다. 또 `p == std::env::current_dir().unwrap().join("ca.pem")`이어야 한다.
  - `output_dir_flag_parses`
    - `--output-dir /tmp/x`로 파싱하면 `cli.output_dir == Some(PathBuf::from("/tmp/x"))`
- [ ] **Step 2: 실패 확인**: `cargo test --bin td-export ssl_ca_relative` → FAIL
- [ ] **Step 3: 구현**
  - `into_overrides`에서 `ssl_ca`를 `std::path::absolute`로 바꾼 뒤 `TlsOptions::new`에 넘긴다. 실패하면 `?`로 처리한다.
  - `run()` 순서:
    1. `let output_dir = cli.output_dir.clone();`를 `into_overrides`보다 먼저 꺼낸다.
    2. `into_overrides`를 호출한다.
    3. `if let Some(d) = &output_dir { apply_output_dir(d)? }`를 실행한다. `load_config`보다 앞이어서, 비밀번호를 묻기 전에 바로 실패한다.
    4. 파일명 계산은 상대 경로 그대로라서 고칠 필요가 없다.
- [ ] **Step 4: 통합 테스트 추가** (`tests/cli_binary_test.rs`)
  - `missing_output_dir_fails_fast`
    - `--output-dir <tempdir>/nope --endpoint 127.0.0.1 --port 1 --user u`, env는 `TD_EXPORT_PASSWORD=x`
    - 종료 코드 `Some(1)`, 출력에 `"출력 디렉터리가 없거나"` 포함, `"DB 연결 실패"` 미포함
- [ ] **Step 5: 통과 확인**: `cargo test && cargo clippy --all-features -- -D warnings && cargo fmt --check` → 모두 통과
- [ ] **Step 6: README 수정**
  - 플래그 표에 `--output-dir`를 추가한다.
  - "비밀번호는 보안상 CLI 플래그로 받지 않고 항상 프롬프트로만" 문구를 "플래그로는 받지 않으며, 프롬프트 또는 `TD_EXPORT_PASSWORD` 환경변수로 받는다"로 바꾼다.
  - 환경변수 예시와 `ps`·히스토리 노출 이유를 한 줄 덧붙인다.
- [ ] **Step 7: 커밋**: `git commit -m "feat: --output-dir 로 출력 디렉터리 지정"`

### Task 3: 데스크톱 앱 골격

**Files:**
- Create:
  - `desktop/package.json`
  - `desktop/scripts/prepare-sidecar.mjs`
  - `desktop/src-tauri/{Cargo.toml,build.rs,tauri.conf.json,capabilities/default.json,src/main.rs,src/lib.rs,icons/*}`
  - `desktop/ui/index.html` (빈 자리 표시)
- Modify: `.gitignore`, `.github/workflows/release.yml`

**Interfaces:**
- Produces:
  - Rust 라이브러리 크레이트 이름 `td_export_desktop`, `pub fn run()`
  - 패키지 이름 `td-export-desktop`, `[lib] name = "td_export_desktop"`, `crate-type = ["staticlib","cdylib","rlib"]`
  - npm 스크립트 `tauri`, `prepare`

- [ ] **Step 1: 스캐폴드**
  - `desktop/`에서 `npm init -y` 후 `npm i -D @tauri-apps/cli@2.13.0 @fontsource/ibm-plex-sans @fontsource/jetbrains-mono`를 실행한다. 설치 전에 `npm view <pkg> dist-tags`로 latest stable을 확인한다.
  - `npx tauri init --ci --app-name td-export --window-title td-export --frontend-dist ../ui --dev-url "" --before-dev-command "npm run prepare" --before-build-command "npm run prepare"`를 실행한다. CLI 플래그 이름은 `npx tauri init --help`로 확인한다.
- [ ] **Step 2: 생성물 손질**
  - `Cargo.toml`
    - 빈 `[workspace]`를 넣는다.
    - `edition = "2024"`
    - 의존성: `tauri = { version = "2.13", features = [] }`, `tauri-plugin-dialog = "2.9"`, `keyring = "4.2"`, `serde = { version = "1", features = ["derive"] }`, `serde_json = "1"`, `tokio = { version = "1", features = ["process", "io-util", "macros", "rt"] }`
    - `[dev-dependencies] tempfile = "3"`
    - `[build-dependencies] tauri-build = "2.8"`
  - `tauri.conf.json`
    - `productName: "td-export"`, `identifier: "dev.teinam.td-export"`
    - `app.withGlobalTauri: true`
    - 창 1개, `width 1200`, `height 800`, `minWidth 960`, `minHeight 640`
    - `bundle.externalBin: ["binaries/td-export"]`
    - `app.security.csp: "default-src 'self'; img-src 'self' data:; connect-src ipc: http://ipc.localhost"`
  - `capabilities/default.json`: `"permissions": ["core:default", "dialog:default"]`, windows `["main"]`
  - `lib.rs`: `tauri::Builder::default().plugin(tauri_plugin_dialog::init()).run(tauri::generate_context!())`
- [ ] **Step 3: `prepare-sidecar.mjs`** (Node 표준 라이브러리만 사용)
  1. 루트에서 `cargo build --release`를 실행한다 (`cwd: ../`).
  2. `rustc -vV` 출력의 `host:` 줄로 triple을 구한다.
  3. `../target/release/td-export[.exe]`를 `src-tauri/binaries/td-export-<triple>[.exe]`로 복사한다 (`mkdir -p` 포함).
  4. `node_modules/@fontsource/{ibm-plex-sans,jetbrains-mono}/files/`에서 `*-latin-{400,500,600}-normal.woff2`를 `ui/fonts/`로 복사한다. 각 패키지의 `LICENSE`도 `ui/fonts/LICENSE-<pkg>.txt`로 복사한다.
  5. 어느 단계든 실패하면 `process.exit(1)`하고 원인을 출력한다.
- [ ] **Step 4: 무시 목록과 릴리즈 트리거**
  - `.gitignore`에 `desktop/node_modules/`, `desktop/src-tauri/target/`, `desktop/src-tauri/binaries/`, `desktop/src-tauri/gen/`, `desktop/ui/fonts/`를 추가한다.
  - `release.yml`의 `paths-ignore`에 `"desktop/**"`를 추가한다.
- [ ] **Step 5: 확인**: `cd desktop && npm run tauri build -- --no-bundle` → 성공. `npm run tauri dev`로 창이 뜨는지 확인한다.
- [ ] **Step 6: 커밋**: `git commit -m "chore: Tauri 데스크톱 앱 골격 추가"`

### Task 4: 프로필 모델과 저장소

**Files:**
- Create: `desktop/src-tauri/src/profile.rs` (테스트 모듈 포함)

**Interfaces:**
- Produces:

```rust
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DbKind { Mysql, Postgres }            // CLI 값 "mysql" / "postgres"
impl DbKind { pub fn cli_value(self) -> &'static str; pub fn default_port(self) -> u16 } // 3306 / 5432

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum SslMode { Disable, Prefer, Require, VerifyCa, VerifyFull }
impl SslMode { pub fn cli_value(self) -> &'static str }  // "disable" … "verify-full"

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String, pub name: String, pub db_type: DbKind, pub endpoint: String,
    pub port: Option<u16>, pub user: String, pub database: Option<String>,
    pub target_db: String, pub except_tables: String,
    pub ssl_mode: Option<SslMode>, pub ssl_ca: Option<PathBuf>, pub skip_definer: bool,
}
impl Profile { pub fn validate(&self, others: &[Profile]) -> Result<(), String> }
pub fn folder_name(name: &str) -> String
pub struct ProfileStore { path: PathBuf }
impl ProfileStore {
    pub fn new(path: PathBuf) -> Self;
    pub fn load(&self) -> Result<Vec<Profile>, String>;   // 파일 없음 → Ok(vec![])
    pub fn save(&self, profiles: &[Profile]) -> Result<(), String>;
}
```

- `validate` 규칙. 에러 문구는 한국어로 쓰고, 어느 필드인지 알 수 있게 한다.
  - `name`, `endpoint`, `user`는 trim 후 비어 있으면 안 된다.
  - `port == Some(0)`은 거절한다.
  - `Postgres`이면 `database`는 trim 후 비어 있으면 안 된다.
  - `ssl_ca`가 `Some`이면 `ssl_mode`가 `VerifyCa` 또는 `VerifyFull`이어야 한다.
  - `others` 중 `id`가 다르고 `name`의 소문자가 같으면 `"같은 이름의 프로필이 있습니다"`로 거절한다.
- `folder_name` 규칙:
  - `/ \ : * ? " < > |`와 제어 문자는 `_`로 바꾼다.
  - 앞뒤 공백과 `.`을 제거한다.
  - 결과가 비면 `"_"`를 반환한다.
  - Windows 장치 이름(`CON PRN AUX NUL COM1-9 LPT1-9`, 대소문자 무시, 확장자가 붙어도 해당)이면 앞에 `_`를 붙인다.
- `save`: `profiles.json.tmp`에 pretty JSON을 쓰고 `sync_all`한 뒤 `rename`한다. 부모 디렉터리가 없으면 `create_dir_all`한다.
- `load`: 파싱에 실패하면 원본을 `profiles.json.bak`으로 `copy`한다. 그다음 `Err("프로필 파일을 읽을 수 없어 profiles.json.bak 으로 백업했습니다: …")`를 반환하고, 원본은 그대로 둔다.

- [ ] **Step 1: 테스트 작성** (tempfile 사용)
  - `folder_name_strips_path_chars`: `folder_name("../a/b") == "_a_b"`. 앞의 `..`은 trim으로 제거되고, `/`는 `_`가 된다. 기대값은 구현 규칙대로 계산해서 고정한다.
  - `folder_name_windows_reserved`: `folder_name("con") == "_con"`, `folder_name("Nul.txt") == "_Nul.txt"`
  - `folder_name_empty_after_trim`: `folder_name(" .. ") == "_"`
  - `validate_rejects_case_insensitive_duplicate`: 다른 id의 `"Prod"`가 있으면 `"prod"`를 거절한다. 같은 id면 통과한다.
  - `validate_postgres_requires_database`, `validate_ssl_ca_requires_verify_mode`
  - `save_then_load_roundtrip`
  - `load_missing_file_is_empty`
  - `load_corrupt_file_keeps_backup`: 파일에 `"{not json"`을 쓰고 `load()`가 `Err`인지 확인한다. 원본 내용이 그대로이고 `.bak`이 존재하는지도 확인한다.
  - `profile_json_has_no_password_field`: 직렬화한 문자열에 `"password"`가 없어야 한다.
- [ ] **Step 2: 실패 확인**: `cd desktop/src-tauri && cargo test profile` → 컴파일 에러
- [ ] **Step 3: 구현**: 위 Interfaces대로 구현하고 `lib.rs`에 `mod profile;`을 추가한다.
- [ ] **Step 4: 통과 확인**: `cargo test profile` → PASS
- [ ] **Step 5: 커밋**: `git commit -m "feat(desktop): 프로필 모델·검증·원자적 저장"`

### Task 5: 키체인과 프로필 커맨드

**Files:**
- Create: `desktop/src-tauri/src/secrets.rs`, `desktop/src-tauri/src/commands.rs`
- Modify: `desktop/src-tauri/src/lib.rs` (`invoke_handler` 등록)

**Interfaces:**
- Consumes: Task 4의 `Profile`, `ProfileStore`
- Produces:

```rust
// secrets.rs — 서비스 이름 "td-export", 계정 = 프로필 id
pub fn set_password(profile_id: &str, password: &str) -> Result<(), String>;
pub fn get_password(profile_id: &str) -> Result<Option<String>, String>; // NoEntry → Ok(None)
pub fn delete_password(profile_id: &str) -> Result<(), String>;          // NoEntry → Ok(())

// commands.rs
#[derive(Deserialize)] #[serde(tag = "kind", content = "value", rename_all = "lowercase")]
pub enum PasswordUpdate { Keep, Set(String) }     // JSON: {"kind":"keep"} / {"kind":"set","value":"…"}
#[tauri::command] pub fn list_profiles(app: AppHandle) -> Result<Vec<Profile>, String>;
#[tauri::command] pub fn save_profile(app: AppHandle, profile: Profile, password: PasswordUpdate) -> Result<Profile, String>;
#[tauri::command] pub fn delete_profile(app: AppHandle, id: String) -> Result<(), String>;
pub fn store(app: &AppHandle) -> Result<ProfileStore, String>; // app_config_dir()/profiles.json
```

- `save_profile` 동작:
  - `profile.id`가 비어 있으면 새 프로필이다. id는 `format!("{:x}", SystemTime::now()...as_nanos())`로 만든다.
  - 새 프로필에 `Keep`이 오면 `set_password(id, "")`를 실행한다. spec은 "새 프로필은 항상 항목을 만든다"이다.
  - 기존 프로필에 `Keep`이 오면 키체인을 건드리지 않는다.
  - `Set(v)`이면 `set_password(id, &v)`를 실행한다.
  - 순서: `validate` → 키체인 쓰기 → JSON 저장.
  - 키체인 에러 문구에 비밀번호 값을 넣지 않는다.
- `delete_profile` 동작: JSON에서 제거해 저장한 뒤 `delete_password`를 실행한다.

- [ ] **Step 1: 테스트 작성** (`commands.rs` tests): `password_update_deserializes`
  - `{"kind":"keep"}`는 `Keep`이 된다.
  - `{"kind":"set","value":""}`는 `Set("")`이 된다.
  - 키체인 자체는 OS 상태를 건드리므로 단위 테스트에서 호출하지 않는다. Task 8에서 수동으로 확인한다.
- [ ] **Step 2: 실패 확인 → 구현 → 통과 확인**: `cargo test password_update`
- [ ] **Step 3: 커밋**: `git commit -m "feat(desktop): 키체인 비밀번호와 프로필 CRUD 커맨드"`

### Task 6: 인자 생성과 일괄 실행

**Files:**
- Create: `desktop/src-tauri/src/args.rs`, `desktop/src-tauri/src/runner.rs`
- Modify: `desktop/src-tauri/src/lib.rs` (`.manage(BatchLock::default())`, `run_batch` 등록)

**Interfaces:**
- Consumes: Task 4의 `Profile`, `folder_name`, Task 5의 `get_password`, `store`
- Produces:

```rust
// args.rs
#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)] #[serde(rename_all = "lowercase")]
pub enum OutputFormat { Excel, Markdown, Sql }
pub fn normalize_list(s: &str) -> Option<String>;  // split(',') → trim → 빈 것 제거 → join(","); 결과 없으면 None
pub fn build_args(p: &Profile, format: OutputFormat, strict: bool, out_dir: &Path) -> Vec<OsString>;

// runner.rs
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(tag = "event", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum BatchEvent {
    Started { profile_id: String, name: String },
    Line { profile_id: String, stream: Stream, text: String },
    Finished { profile_id: String, exit_code: Option<i32>, error: Option<String> },
    BatchDone { ok: usize, failed: usize },
}
#[derive(Serialize, Clone, Copy, Debug, PartialEq)] #[serde(rename_all = "lowercase")]
pub enum Stream { Stdout, Stderr }
#[derive(Default)] pub struct BatchLock(AtomicBool);
pub fn decode_line(raw: &[u8]) -> String;   // from_utf8_lossy + 끝의 "\n","\r" 제거
pub fn sidecar_path() -> Result<PathBuf, String>; // current_exe 디렉터리 / "td-export" (+".exe" on windows)
pub async fn run_one(bin: &Path, args: &[OsString], password: &str, profile_id: &str,
                     emit: &(dyn Fn(BatchEvent) + Sync)) -> Result<i32, String>;
#[tauri::command] pub async fn run_batch(app: AppHandle, lock: State<'_, BatchLock>,
    profile_ids: Vec<String>, output_format: OutputFormat, output_dir: PathBuf, strict: bool,
    on_event: Channel<BatchEvent>) -> Result<(), String>;
```

- `build_args` 순서. 테스트가 이 순서를 고정한다.
  1. `--output <fmt>`
  2. `--db-type <kind>`
  3. `--endpoint <e>`
  4. `--port <p 또는 default_port>`
  5. `--user <u>`
  6. Postgres일 때 `--database <d>`
  7. 값이 있을 때 `--target-db <norm>`
  8. 값이 있을 때 `--except-tables <norm>`
  9. 있을 때 `--ssl-mode <m>`
  10. 있을 때 `--ssl-ca <path>`
  11. `skip_definer`이면 `--skip-definer`
  12. `strict`이면 `--strict`
  13. `--output-dir <out_dir>`
  - MySQL이면 `database`를 무시한다.
- `run_one`
  - `tokio::process::Command`로 실행한다.
    - `.args(args)`
    - `.env("TD_EXPORT_PASSWORD", password)`, `.env("NO_COLOR", "1")`
    - `.stdin(Stdio::null())`, stdout과 stderr는 `piped()`
    - `.kill_on_drop(true)`
    - Windows에서는 `creation_flags(0x0800_0000)`(`CREATE_NO_WINDOW`)
  - spawn에 실패하면 `Err(format!("CLI 실행 실패 ({}): {e}", bin.display()))`를 반환한다.
  - stdout과 stderr를 `BufReader::read_until(b'\n')` 루프로 동시에 읽는다(`tokio::join!`). 줄마다 `Line`을 emit하고 `wait()`의 코드를 반환한다. 신호로 종료되면 `-1`이다.
- `run_batch`
  - `lock.0.compare_exchange(false, true)`가 실패하면 `Err("이미 실행 중입니다")`를 반환한다. drop guard로 항상 `false`로 되돌린다.
  - `output_dir.is_dir()`가 아니면 `Err`를 반환한다. `store(&app)?.load()?`로 프로필을 읽는다.
  - `profile_ids` 순서대로 처리한다.
    1. `Started`를 보낸다.
    2. 프로필이 없으면 `"프로필을 찾을 수 없습니다"`로 실패 처리한다.
    3. `get_password`가 `None`이면 `"비밀번호가 저장되어 있지 않습니다"`로 실패 처리한다.
    4. `create_dir_all(out_dir.join(folder_name(&p.name)))`를 실행한다.
    5. `run_one`을 실행한다.
    6. `Finished`를 보낸다. 종료 코드가 0일 때만 `ok`로 센다.
  - 마지막에 `BatchDone`을 보낸다. 한 프로필의 실패는 다음 프로필에 영향을 주지 않는다.

- [ ] **Step 1: 테스트 작성**
  - `build_args_mysql_minimal`: 기본 포트 3306이 명시되는지, `--database`가 없는지, 마지막 두 원소가 `--output-dir`와 경로인지
  - `build_args_postgres_full`: 모든 선택 항목이 위 순서대로 들어가는지
  - `build_args_normalizes_comma_lists`: `target_db = "public, app ,"`이면 `"public,app"`. `except_tables = " , "`이면 플래그를 생략한다.
  - `build_args_never_contains_password`: 어떤 인자에도 `"--password"`가 없다.
  - `decode_line_strips_crlf`: `b"abc\r\n"`은 `"abc"`
  - `decode_line_lossy_non_utf8`: `b"a\xffb\n"`은 `"a\u{FFFD}b"`
  - `run_one_missing_binary_reports_error`: 존재하지 않는 경로이면 `Err`에 `"CLI 실행 실패"` 포함
  - `#[cfg(unix)] run_one_streams_both_and_returns_code`
    - bin `/bin/sh`, args `["-c", "echo out; echo err >&2; echo \"$TD_EXPORT_PASSWORD\" | wc -c; exit 3"]`, password `"pw"`
    - emit된 `Line`에 `"out"`(Stdout)과 `"err"`(Stderr)가 있어야 한다. 반환값은 `Ok(3)`이다. 비밀번호 원문은 emit되지 않고 `wc -c` 결과만 나온다.
  - `#[cfg(unix)] run_one_stdin_is_closed`
    - bin `/bin/sh`, args `["-c", "read x; echo done"]`
    - 멈추지 않고 `"done"`이 나와야 한다. `tokio::time::timeout(5s)`로 감싼다. `tokio` dev-dependency에 `time` feature를 추가한다.
- [ ] **Step 2: 실패 확인**: `cargo test args runner` → 컴파일 에러
- [ ] **Step 3: 구현**: 위 Interfaces와 동작대로 구현한다.
- [ ] **Step 4: 통과 확인**: `cargo test` → PASS. `cargo clippy -- -D warnings` → 통과.
- [ ] **Step 5: 커밋**: `git commit -m "feat(desktop): CLI 인자 생성과 순차 일괄 실행"`

### Task 7: 화면 (UI)

**Files:**
- Create/replace: `desktop/ui/index.html`, `desktop/ui/styles.css`, `desktop/ui/app.js`

**Interfaces:**
- Consumes:
  - `invoke('list_profiles')`
  - `invoke('save_profile', { profile, password: {kind:'keep'} | {kind:'set', value} })`
  - `invoke('delete_profile', { id })`
  - `invoke('run_batch', { profileIds, outputFormat, outputDir, strict, onEvent: channel })`
  - `new window.__TAURI__.core.Channel()`의 `onmessage(BatchEvent)`
  - `window.__TAURI__.dialog.open({ directory: true })`, `open({ filters: [{ name: 'PEM', extensions: ['pem','crt'] }] })`, `ask(...)`
  - `window.__TAURI__.path.downloadDir()`

- [ ] **Step 1: `index.html`**
  - spec "레이아웃"의 세 영역을 `<aside id="profiles">`, `<section id="editor">`, `<section id="log">`로 만든다.
  - 영역별 요소:
    - 목록: `<ul role="list">` 행마다 체크박스와 이름 버튼, "전체 선택" 체크박스
    - 실행 설정: 출력 포맷 라디오, 저장 폴더 표시와 선택 버튼, strict, "선택 N개 생성"과 "전체 생성" 버튼
    - 편집 폼: spec의 프로필 필드 전체. Database는 PostgreSQL일 때만 보인다. CA 파일 선택은 verify 모드일 때만 활성화한다.
    - 버튼: "비밀번호 비우기", "삭제", "저장"
    - 폼 위 에러 요약 `<div role="alert" tabindex="-1" hidden>`
    - 로그 헤더의 진행 요약 `<span role="status" aria-atomic="true">`, 로그 본문 `<pre>`
  - 모든 입력에 보이는 `<label for>`를 단다. 에러 `<p id="<field>-error">`는 `aria-describedby`로 연결한다.
  - 아이콘은 Lucide SVG(plus, trash-2, play, folder-open, eraser)를 인라인으로 넣는다. `aria-hidden="true"`이고 버튼에 텍스트 라벨이 있다.
- [ ] **Step 2: `styles.css`**
  - `@font-face`로 `fonts/` 안의 woff2를 연결한다.
  - `:root`에 spec 색 토큰과 `--color-warning: #F59E0B`, 간격 스케일 `--space-1..6 = 4,8,12,16,24,32px`를 둔다.
  - 본문 16px/1.5이고 font-family는 `"IBM Plex Sans", "Apple SD Gothic Neo", "Malgun Gothic", "Noto Sans KR", sans-serif`다. 로그·endpoint·패턴 입력은 `"JetBrains Mono", ui-monospace, monospace`다.
  - grid 레이아웃이고, 960px 미만에서는 편집 패널을 목록 아래로 내린다.
  - `:focus-visible`에 `--color-ring` 2px outline을 쓴다.
  - 버튼은 `min-height: 32px`, `cursor: pointer`, transition 200ms다. `@media (prefers-reduced-motion: reduce)`에서 transition을 0으로 한다.
  - 로그 줄 클래스 `.warn`과 `.error`를 둔다.
- [ ] **Step 3: `app.js`** (상태는 모듈 스코프의 불변 갱신 객체 하나)
  - 시작 시 `list_profiles`를 호출하고 저장 폴더 기본값을 `downloadDir()`로 정한다.
  - 행 이름을 클릭하면 편집 폼을 채우고, 체크박스는 선택 집합만 바꾼다.
  - blur할 때 필드를 검증한다. 규칙은 Task 4 `validate`와 같고 중복 이름 검사는 제외한다.
  - 저장할 때:
    - 비밀번호 칸이 비어 있고 "비우기"를 누르지 않았으면 `{kind:'keep'}`, 아니면 `{kind:'set'}`을 보낸다.
    - 실패하면 에러 요약을 채우고 포커스를 거기로 옮긴다.
    - 저장 후 비밀번호 칸을 비운다. 비밀번호는 화면 상태에 남기지 않는다.
  - 삭제할 때 `ask('… 키체인에 저장된 비밀번호도 함께 삭제됩니다.')`로 확인한다.
  - 실행할 때:
    - 버튼, 저장, 삭제를 비활성화한다.
    - `Started`가 오면 로그에 `▶ <name>` 구분선을 넣는다.
    - `Line`은 `WARN`이나 `ERROR`를 포함하면 해당 클래스를 붙인다. 텍스트 접두어가 이미 있다.
    - `Finished`는 `✓`/`✗ <name> (exit N 또는 error)`로 쓰고 요약 `"N/M 완료 · 실패 K"`를 갱신한다.
    - `BatchDone`이 오면 버튼을 다시 활성화한다.
  - 로그 자동 스크롤: 사용자가 맨 아래가 아닌 곳으로 스크롤하면 멈추고, 맨 아래로 돌아오면 다시 켠다.
  - CLI 프롬프트 접두어 정리: 줄이 `DB(Seperator` 또는 `Exception Tables(`로 시작하면, 마지막 `" : "` 뒤만 남긴다. 이건 builder 판단 항목에 대한 결정이다.
- [ ] **Step 4: 확인**: `npm run tauri dev`로 실행한 뒤 아래를 확인한다.
  - 프로필 추가, 수정, 삭제가 되는지
  - 앱을 다시 시작해도 목록이 유지되는지
  - `~/Library/Application Support/dev.teinam.td-export/profiles.json`에 비밀번호가 없는지
  - 키보드(Tab, Space, Enter)만으로 저장과 실행이 되는지
  - 창을 960px 미만으로 줄이면 편집 패널이 내려가는지
- [ ] **Step 5: 커밋**: `git commit -m "feat(desktop): 프로필 목록·편집·일괄 실행 화면"`

### Task 8: CI, 문서, 종단 확인

**Files:**
- Create: `.github/workflows/desktop.yml`
- Modify: `README.md` (데스크톱 앱 절)

- [ ] **Step 1: `desktop.yml`**
  - 트리거: `push`와 `pull_request`에서 `paths: ["desktop/**", "src/**", "Cargo.toml", "Cargo.lock", ".github/workflows/desktop.yml"]`
  - matrix `os: [macos-latest, windows-latest, ubuntu-latest]`
  - 단계:
    1. checkout
    2. `dtolnay/rust-toolchain@stable`
    3. `actions/setup-node@v4`(node 22)
    4. Ubuntu만: `sudo apt-get install -y libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf libdbus-1-dev`
    5. `npm ci` (working-directory `desktop`)
    6. `npm run tauri build -- --no-bundle`
    7. `cargo test` (working-directory `desktop/src-tauri`)
  - 키체인 연동은 테스트하지 않는다.
  - `FORCE_JAVASCRIPT_ACTIONS_TO_NODE24: "true"` env는 기존 워크플로와 같게 둔다.
- [ ] **Step 2: README "데스크톱 앱 (베타)" 절**
  - 사전 요구사항: Rust, Node 22 이상, Linux는 webkit2gtk와 Secret Service(gnome-keyring 등)
  - `cd desktop && npm ci && npm run tauri dev` 또는 `npm run tauri build`
  - 프로필과 비밀번호 저장 위치(키체인)
  - 결과 폴더 구조 `<저장 폴더>/<프로필 이름>/`
  - 검증 범위: macOS는 수동 확인, Windows와 Linux는 CI 빌드까지
  - macOS 개발 빌드에서는 키체인 허용 창이 다시 뜰 수 있다는 안내
- [ ] **Step 3: 종단 확인 (macOS 수동)**
  - 로컬 MySQL 또는 PostgreSQL로 프로필 3개를 만든다. 하나는 비밀번호를 일부러 틀리게 한다.
  - "전체 생성"을 눌러 아래를 확인한다.
    - 틀린 프로필만 실패하는지
    - 요약이 `3/3 완료 · 실패 1`인지
    - 성공한 프로필 폴더에 파일이 생겼는지
    - 같은 호스트를 가리키는 두 프로필의 결과가 서로 덮어쓰지 않는지
  - 실행 중에 다시 실행 버튼을 누를 수 없는지 확인한다.
  - DB가 없는 환경에서는 `--port 1` 프로필로 실패 경로만 확인하고, 이 점을 PR에 적는다.
- [ ] **Step 4: 커밋**: `git commit -m "ci: 데스크톱 앱 3 OS 빌드 워크플로와 문서"`
