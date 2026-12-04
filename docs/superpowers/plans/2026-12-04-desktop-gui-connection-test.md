# 접속 테스트 버튼 구현 계획

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** CLI에 `--check-connection`과 `--connect-timeout`을 추가하고, 편집 팝업에 저장하지 않은 폼 값으로 접속을 시험하는 버튼을 만든다.
**Architecture:** 접속 검사는 CLI가 한다. 앱은 기존 run_one, open_tunnel, resolve_tunnel을 재사용해 CLI를 검사 모드로 한 번 실행하고, 출력에서 결과를 읽는다.
**Tech Stack:** 기존 그대로(새 의존성 없음).
**Spec:** `docs/superpowers/specs/2026-12-04-desktop-gui-design.md`의 "6차 변경"

## Global Constraints
- 성공 줄의 문구는 정확히 `Connection OK: {n} schemas`다. 앱이 이 형식을 파싱한다.
- 검사 모드는 파일을 만들지 않는다. 비밀번호는 환경변수로만 넘긴다.
- `--connect-timeout`을 지정하지 않으면 기존 동작(풀 기본값)이 바뀌지 않는다.

## Review Focus
1. **접속할 수 없는 주소(닫힌 포트)를 시험하는 경우**: 30초가 아니라 약 10초 안에 실패가 표시돼야 한다. Task 1 `check_connection_fails_fast_without_files`
2. **편집 중인 프로필의 비밀번호 칸이 비어 있는 경우**: 저장된 값을 써야 한다. 새 프로필이면 빈 값이다. Task 2 `test_password_choice`
3. **SSH 터널 테스트가 실패한 경우**: ssh 이유가 표시돼야 하고 터널은 남지 않아야 한다. Task 2는 기존 open_tunnel 테스트로 덮이고, Task 3에서 목업으로 확인한다.
4. **테스트 중에 저장·취소를 누르는 경우**: 결과가 엉뚱한 팝업 상태에 반영되면 안 된다. Task 3 브라우저 확인
5. **CLI가 성공 줄 없이 0으로 끝나는 경우**: 스키마 수를 "?"로 보여준다. Task 2 `parse_check_output`

### Task 1: CLI `--check-connection`·`--connect-timeout`
**Files:** `src/run.rs`(Cli, run), `src/model.rs`(`RunConfig.connect_timeout: Option<Duration>`), `src/config.rs`, `src/db/mysql.rs`·`src/db/postgres/mod.rs`(풀 옵션에 `acquire_timeout`), RunConfig 리터럴들(`connect_timeout: None`), `tests/cli_binary_test.rs`, `README.md`
- [ ] **테스트**
  - `check_connection_fails_fast_without_files`: 닫힌 포트, `--check-connection --connect-timeout 2`, 임시 `--output-dir`. 종료 코드는 1이고, 8초 안에 끝나고, 출력 폴더에 파일이 없어야 한다.
  - 단위 테스트 `connect_timeout_flag_parses`
- [ ] **실패 확인** → 구현 → `cargo test && cargo clippy --all-features --all-targets -- -D warnings`
- [ ] **수동 확인**: Docker MySQL로 `--check-connection` 성공 줄이 나오고 파일이 없는지 본다.
- [ ] **커밋**: `feat: --check-connection·--connect-timeout 으로 접속만 검사`

### Task 2: 앱 `test_connection` 커맨드
**Files:** Create `desktop/src-tauri/src/conn_test.rs`. Modify `lib.rs`(등록)
- **Interfaces**
  - `pub fn test_password_choice(update: &PasswordUpdate, saved_id: Option<&str>, get: impl Fn(&str)->Result<Option<String>,String>, account: impl Fn(&str)->String) -> Result<String, String>`
    - Set이면 그 값이다.
    - Keep이고 저장된 id가 있으면 키체인 값이고, 없으면 ""다.
    - Keep이고 id가 없으면 ""다.
  - `pub fn parse_check_output(lines: &[String]) -> Option<usize>`
  - `pub fn check_args(p, out_dir) -> Vec<OsString>`: build_args 결과에 `--check-connection --connect-timeout 10`을 더한다. `--output-dir` 앞에 넣는다.
  - `#[tauri::command] pub async fn test_connection(app, profile: Profile, password: PasswordUpdate, ssh_password: PasswordUpdate) -> Result<ConnTestResult { schemas: Option<usize> }, String>`
    - 실패하면 마지막 ERROR 줄이나 마지막 줄을 Err로 돌려준다.
  - "비밀번호 비우기"를 누른 상태는 화면이 `Set("")`으로 보낸다.
- [ ] **테스트**: `test_password_choice_*`, `parse_check_output_reads_count`/`_missing_line`, `check_args_adds_flags_before_output_dir`
- [ ] **실패 확인** → 구현 → `cargo test --lib && cargo clippy …`
- [ ] **커밋**: `feat(desktop): 접속 테스트 커맨드`

### Task 3: 편집 팝업 버튼
**Files:** `desktop/ui/index.html`, `js/editor.js`, `js/i18n.js`, `styles.css`
- [ ] 하단 왼쪽에 `[접속 테스트]`(`#btn-test-conn`)와 `<span id="test-result" role="status">`를 둔다.
- [ ] 동작
  - 누르면 필드를 검증한다(저장과 같은 규칙). 실패하면 요약을 보여준다.
  - `test_connection` 호출: 테스트하는 동안 버튼은 비활성이고 라벨은 "테스트 중…"이다.
  - 결과: 성공은 초록 "연결 성공 — 스키마 N개", 실패는 빨강으로 이유를 보여준다.
  - 팝업을 다시 열면 결과를 지운다.
  - 응답이 오기 전에 팝업이 닫히거나 다른 프로필로 바뀌면 결과를 버린다(요청 번호로 비교).
- [ ] 문구(ko/en)를 i18n에 추가한다.
- [ ] 목업으로 확인
  - 성공, 실패, 진행 중 비활성
  - 닫은 뒤 늦게 온 응답을 무시하는지
  - payload: 비밀번호 칸 값, 비우기, SSH 모드
  - 영어 화면
- [ ] **커밋**: `feat(desktop): 편집 팝업에 접속 테스트 버튼`
