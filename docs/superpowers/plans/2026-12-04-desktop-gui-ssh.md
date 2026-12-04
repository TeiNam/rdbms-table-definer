# SSH 터널(bastion) 접속 구현 계획

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 프로필에 SSH 터널(bastion) 옵션을 추가한다. 앱이 실행 직전에 시스템 `ssh`로 로컬 포워딩을 열고, 로컬 포트를 프로필마다 자동으로 따로 잡은 뒤 CLI를 localhost로 실행하고, 끝나면 터널을 닫는다.

**Architecture:**
- CLI에는 `--source-label`만 추가한다. 터널을 써도 결과 파일 이름이 바뀌지 않게 하려는 것이다.
- 앱 쪽 구성은 셋이다.
  - `ssh.rs`: 순수 함수. 인자 생성, 포트 선택, 라벨 계산, 충돌 판별을 맡는다.
  - `tunnel.rs`: 실행 부분. ssh를 띄우고, 준비를 확인하고, 재시도하고, drop 시 kill한다.
  - `runner.rs` 연결: 위 두 모듈을 실행 흐름에 넣는다.
- 비밀번호·키 암호는 앱 실행 파일 자신을 `SSH_ASKPASS`로 써서 넘긴다. `main.rs`의 맨 앞에서 분기한다.

**Tech Stack:** 기존 그대로 쓴다(새 크레이트 없음). 시스템 OpenSSH를 사용하고, 검증에는 Docker `linuxserver/openssh-server` 또는 로컬에 있는 sshd 이미지를 쓴다.

**Spec:** `docs/superpowers/specs/2026-12-04-desktop-gui-design.md`의 "3차 변경" 절과 "추가 결정" 절

## Global Constraints
- 포워딩은 항상 `-L 127.0.0.1:<로컬포트>:...`로만 연다. 다른 바인드 주소나 `-g`(GatewayPorts)는 금지한다.
- ssh 인자에 비밀번호를 넣지 않는다. 비밀값은 자식 프로세스 환경변수 `TD_DEFINER_SSH_SECRET`으로만 넘긴다. 로그와 에러 문구에도 넣지 않는다.
- 공통 ssh 옵션: `-N -T -o ExitOnForwardFailure=yes -o StrictHostKeyChecking=accept-new -o ServerAliveInterval=30 -o ConnectTimeout=15`
- askpass를 쓰지 않는 경우(agent, 또는 키 파일인데 암호가 없음)에는 `-o BatchMode=yes`를 붙인다.
- 터널을 쓰는 프로필에서는 `ssl_mode == VerifyFull`을 거절한다. 문구: `"SSH 터널에서는 호스트 이름 검증(verify-full)을 쓸 수 없습니다. verify-ca를 쓰세요."`
- SSH 비밀값의 키체인 계정은 `"<프로필 id>:ssh"`이다.
- 기존 `profiles.json`은 그대로 읽혀야 한다. `ssh` 키가 없으면 None이다.
- 준비 대기는 최대 20초, 자동 포트 재시도는 최대 3번이다. 고정 포트는 재시도하지 않는다.
- CLI 출력 바이트와 기존 플래그 동작을 바꾸지 않는다. `--source-label`을 지정하지 않으면 지금과 같다.

## Review Focus
1. **기존 프로필에서 터널을 켰다 끄는 경우**: 저장된 SSH 비밀번호가 남지 않아야 한다. Task 4 `save_cleans_ssh_secret_when_tunnel_off`
2. **ssh가 준비되기 전에 죽는 경우**(인증 실패, 호스트 키 불일치): 20초를 기다리지 않고 바로 실패하고, 로그에 ssh 이유가 보여야 한다. Task 3 `tunnel_fails_fast_when_ssh_exits`
3. **고정 포트를 다른 프로그램이 이미 쓰는 경우**: 엉뚱한 서비스에 붙지 않고 "사용 중"으로 실패해야 한다. Task 3 `fixed_port_in_use_is_rejected`
4. **프로필 두 개를 연달아 터널로 실행하는 경우**: 포트가 겹치지 않고, 앞 터널이 확실히 닫혀야 한다. Task 6 E2E 확인
5. **SSH host/user가 `-`로 시작하는 값이나 IPv6 DB 주소인 경우**: 옵션으로 해석되면 안 되고, `-L` 형식이 깨지면 안 된다. Task 2·3 테스트

---

### Task 1: CLI `--source-label`

**Files:**
- Modify:
  - `src/run.rs` (`Cli`, `into_overrides`)
  - `src/config.rs` (`CliOverrides`, `RunConfig` 생성)
  - `src/model.rs` (`RunConfig.source_label: Option<String>`)
  - `src/export/mod.rs:121` (`source_label`)
  - `RunConfig`를 리터럴로 만드는 곳마다 `source_label: None`을 추가한다: `tests/markdown_view_test.rs`, `tests/export_predicate_test.rs`, `tests/connect_options_test.rs`, `src/db/connect.rs` doc 예제 2곳
  - `README.md` 플래그 표

**Interfaces:**
- Produces: CLI 플래그 `--source-label <TEXT>`. `source_label(config)`는 `config.source_label`이 `Some`이면 그 값(trim)을 반환하고, 아니면 지금 규칙을 따른다. 빈 문자열이나 공백뿐인 값은 None으로 본다.

- [ ] **Step 1: 테스트 작성**: `src/export/mod.rs` tests
  - `source_label_override_wins`: override `"db.internal@app"`가 있으면 `"db.internal@app"`
  - `source_label_blank_override_ignored`: override `"  "`이면 기존 규칙. 예: endpoint `h`, port 기본이면 `"h"`
- [ ] **Step 2: 실패 확인**: `cargo test --lib source_label_` → 컴파일 에러
- [ ] **Step 3: 구현**: 플래그 `#[arg(long = "source-label", value_name = "TEXT")]`를 추가하고 RunConfig까지 전달한다. 대화형으로 묻지는 않는다.
- [ ] **Step 4: 통과 확인**: `cargo test && cargo clippy --all-features --all-targets -- -D warnings && cargo fmt --check`
- [ ] **Step 5: 커밋**: `feat: --source-label 로 출력 파일 이름의 접속 라벨 지정`

### Task 2: 프로필 SSH 모델·검증

**Files:** Modify `desktop/src-tauri/src/profile.rs`. `args.rs`와 `commands.rs`의 테스트 헬퍼도 새 필드에 맞춘다.

**Interfaces:**
- Produces:

```rust
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SshAuth { Agent, KeyFile, Password }
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SshTunnel {
    pub host: String, pub port: Option<u16>, pub user: Option<String>,
    pub auth: SshAuth, pub key_file: Option<PathBuf>, pub local_port: Option<u16>,
}
// Profile 에 추가
#[serde(default)] pub ssh: Option<SshTunnel>,
```

- `validate` 추가 규칙(ssh가 Some일 때). 문구는 한국어로 쓰고 필드를 밝힌다.
  - `host`는 trim 후 비면 안 되고, `-`로 시작하면 안 된다.
  - `user`가 Some이면 `-`로 시작하면 안 된다.
  - `port == Some(0)`과 `local_port == Some(0)`은 거절한다.
  - `KeyFile`이면 `key_file`이 있어야 한다.
  - `ssl_mode == Some(VerifyFull)`이면 Global Constraints의 문구로 거절한다.
- `tidy()`: ssh의 `host`·`user`는 trim하고, `user`가 빈 문자열이면 None으로 바꾼다.

- [ ] **Step 1: 테스트 작성**
  - `loads_profile_without_ssh`: 2차 형식 JSON이면 `ssh == None`
  - `ssh_serializes_camel_case`: `"auth":"keyFile"`, `"localPort":null`
  - `validate_ssh_rejects_dash_host_and_user`
  - `validate_ssh_keyfile_requires_path`
  - `validate_ssh_rejects_verify_full`: VerifyCa는 통과한다.
  - `tidy_ssh_blank_user_becomes_none`
- [ ] **Step 2: 실패 확인**: `cd desktop/src-tauri && cargo test --lib profile` → 컴파일 에러
- [ ] **Step 3: 구현** 후 헬퍼에 `ssh: None`을 추가한다.
- [ ] **Step 4: 통과 확인**: `cargo test --lib && cargo clippy --all-targets -- -D warnings`
- [ ] **Step 5: 커밋**: `feat(desktop): 프로필에 SSH 터널 설정 추가`

### Task 3: ssh 인자·포트·터널 실행

**Files:** Create `desktop/src-tauri/src/ssh.rs`(순수 함수)와 `desktop/src-tauri/src/tunnel.rs`(실행). Modify `lib.rs`(mod 등록).

**Interfaces:**
- Consumes: Task 2의 `SshTunnel`, `SshAuth`, `Profile`
- Produces:

```rust
// ssh.rs
pub const READY_TIMEOUT: Duration = Duration::from_secs(20);
pub const AUTO_PORT_ATTEMPTS: usize = 3;
pub fn ssh_args(t: &SshTunnel, db_host: &str, db_port: u16, local_port: u16, use_askpass: bool) -> Vec<OsString>;
pub fn forward_spec(local_port: u16, db_host: &str, db_port: u16) -> String; // "127.0.0.1:L:host:P", IPv6 → "[::1]"
pub fn pick_free_port() -> std::io::Result<u16>;   // 127.0.0.1:0 bind → 포트 → 닫기
pub fn port_available(port: u16) -> bool;          // 127.0.0.1:port bind 시도
pub fn is_port_conflict(stderr_line: &str) -> bool; // "Address already in use" | "cannot listen to port"
pub fn source_label(p: &Profile) -> String;        // CLI source_label 과 같은 규칙(endpoint[_port 기본 아님][@database])
pub fn askpass_env(secret: &str, exe: &Path) -> Vec<(OsString, OsString)>; // SSH_ASKPASS, SSH_ASKPASS_REQUIRE=force, DISPLAY(없으면 ":0"), TD_DEFINER_ASKPASS=1, TD_DEFINER_SSH_SECRET
pub fn askpass_reply(is_askpass: Option<&str>, secret: Option<&str>) -> Option<String>; // is_askpass == Some("1") 이면 Some(secret 또는 "")
// tunnel.rs
pub struct Tunnel { pub local_port: u16, child: tokio::process::Child } // Drop 에서 start_kill
pub async fn open_tunnel(ssh_bin: &Path, t: &SshTunnel, db_host: &str, db_port: u16,
                         secret: Option<&str>, exe: &Path, profile_id: &str,
                         emit: &(dyn Fn(BatchEvent) + Sync)) -> Result<Tunnel, String>;
pub fn ssh_binary() -> PathBuf; // "ssh" (PATH 탐색), Windows 는 "ssh.exe"
```

- `ssh_args` 순서는 다음과 같다.
  1. 공통 옵션
  2. `use_askpass`가 아니면 `-o BatchMode=yes`
  3. `Password` 인증이면 `-o PreferredAuthentications=password,keyboard-interactive`
  4. `KeyFile` 인증이면 `-i <path> -o IdentitiesOnly=yes`
  5. port가 Some이면 `-p <port>`
  6. user가 Some이면 `-l <user>`
  7. `-L <forward_spec>`
  8. host (맨 끝)
- `open_tunnel` 동작
  - 로컬 포트를 정한다. 고정이면 `port_available`이 false일 때 `"로컬 포트 {n} 이 사용 중입니다"`로 실패한다. 자동이면 `pick_free_port`를 쓴다.
  - ssh를 띄운다. stdin은 null, stderr는 piped, `kill_on_drop(true)`이고 Windows에서는 `CREATE_NO_WINDOW`를 쓴다. askpass를 쓰면 `askpass_env`를 넣는다.
  - stderr 줄을 `[ssh] ` 접두어를 붙여 `Line{stream: Stderr}`로 보낸다.
  - 준비를 확인한다. 200ms 간격으로 `TcpStream::connect(127.0.0.1:L)`을 시도하고, 성공하면 `Ok`다. 그 전에 ssh가 끝나면 실패다.
    - 자동 포트이고 마지막 stderr가 `is_port_conflict`이면 새 포트로 다시 시도한다. 횟수는 `AUTO_PORT_ATTEMPTS`까지다.
    - 그 밖에는 `"SSH 터널 실패 (exit N): <마지막 stderr 줄>"`로 실패한다.
  - `READY_TIMEOUT`을 넘기면 kill하고 `"SSH 터널이 {20}초 안에 준비되지 않았습니다"`로 실패한다.
- `use_askpass`는 secret이 Some이고 비어 있지 않을 때만 true다.

- [ ] **Step 1: 테스트 작성** (ssh.rs)
  - `ssh_args_agent`: `BatchMode=yes`가 있고, `-L`의 값이 `127.0.0.1:15000:db.internal:3306`이고, 마지막 원소가 host다.
  - `ssh_args_keyfile_with_secret_uses_askpass`: BatchMode가 없고 `-i`와 `IdentitiesOnly=yes`가 있다.
  - `ssh_args_password`: `PreferredAuthentications=password,keyboard-interactive`가 있다.
  - `ssh_args_never_contains_secret_or_gateway`: 인자에 `-g`가 없고, `127.0.0.1:` 외의 bind가 없다.
  - `forward_spec_wraps_ipv6`: `"::1"`이면 `"127.0.0.1:15000:[::1]:5432"`
  - `pick_free_port_gives_distinct_nonzero_ports`: 두 번 호출하면 둘 다 0이 아니다. 동시에 bind해 둔 포트는 다시 받지 않는다.
  - `port_available_false_when_bound`
  - `is_port_conflict_matches_openssh_messages`
  - `source_label_matches_cli_rule`: `("db", 3306, mysql, None)`이면 `"db"`, `("db", 3307, …)`이면 `"db_3307"`, PG `("db", 5432, Some("app"))`이면 `"db@app"`
  - `askpass_reply_only_when_flag_set`
- [ ] **Step 2: 테스트 작성** (tunnel.rs, `#[cfg(unix)]`, 가짜 ssh로 `/bin/sh` 스크립트 사용)
  - `tunnel_fails_fast_when_ssh_exits`: `sh -c 'echo "Permission denied" >&2; exit 255'`이면 1초 안에 `Err`이고, 메시지에 `Permission denied`가 있다.
  - `fixed_port_in_use_is_rejected`: 테스트가 포트를 bind해 두고 그 포트를 고정 포트로 넘기면 `Err("로컬 포트 … 사용 중")`
  - 가짜 ssh를 쓸 수 있도록, 실행 파일 경로를 인자로 받는 내부 함수 `open_tunnel_with(bin, args_fn, …)`를 두는 것은 구현자의 판단에 맡긴다.
- [ ] **Step 3: 실패 확인** → 구현 → `cargo test --lib ssh tunnel` 통과
- [ ] **Step 4: 커밋**: `feat(desktop): ssh 인자 생성·자동 포트·터널 실행`

### Task 4: 실행 흐름·비밀값·askpass 연결

**Files:**
- Modify:
  - `desktop/src-tauri/src/main.rs`: 맨 앞에서 `askpass_reply(env("TD_DEFINER_ASKPASS"), env("TD_DEFINER_SSH_SECRET"))`가 Some이면 출력하고 종료
  - `secrets.rs`: `ssh_account(id) -> String`. 기존 함수는 계정 문자열을 받도록 그대로 쓴다.
  - `commands.rs`: `save_profile(app, profile, password, ssh_password: PasswordUpdate)`. 정리 규칙은 아래와 같다.
  - `remove_profile`: DB와 SSH 키체인 항목을 모두 먼저 지운 뒤 JSON을 저장한다.
  - `args.rs`: `build_args(p, format, strict, out_dir, via: Option<&Via>)`. `Via { local_port: u16, label: String }`이면 `--endpoint 127.0.0.1 --port <local_port>`이고 `--output-dir` 앞에 `--source-label <label>`을 넣는다.
  - `runner.rs::run_profile`
- SSH 비밀값 정리 규칙(spec "추가 결정"):
  - 터널이 없거나 `Agent`이면 `delete(ssh_account)`
  - 그 밖에 `Set(v)`이면 `set(ssh_account, v)`
  - `Keep`이면 그대로 둔다.
  - 이 규칙을 순수 함수 `ssh_secret_action(ssh: Option<&SshTunnel>, update: &PasswordUpdate) -> SecretAction { Delete, Set(String), Keep }`로 둔다.
- `run_profile` 흐름
  1. DB 비밀번호를 읽는다.
  2. `ssh`가 Some이면 SSH 비밀값을 읽는다.
     - `Password` 인증인데 항목이 없으면 `"SSH 비밀번호가 저장되어 있지 않습니다"`로 실패한다.
     - `KeyFile` 인증이면 없어도 된다.
  3. `open_tunnel`을 실행하고, 결과의 local_port로 `Via{label: ssh::source_label(p)}`를 만든다.
  4. CLI를 실행한다(`run_one`).
  5. `Tunnel`을 drop해서 ssh를 종료한다.

- [ ] **Step 1: 테스트 작성**
  - `ssh_secret_action_*`: 터널 없음이면 Delete, Agent면 Delete, Password+Set이면 Set, KeyFile+Keep이면 Keep
  - `save_cleans_ssh_secret_when_tunnel_off`: `remove_profile`처럼 키체인 함수를 주입받는 `apply_secret_actions`를 쓴다. 호출된 계정과 동작 목록이 `[("1:ssh", Delete)]`이어야 한다.
  - `remove_profile_deletes_db_and_ssh_secrets_first`: 주입된 delete가 `["1", "1:ssh"]` 순서로 불려야 한다. 그중 하나가 실패하면 JSON은 그대로다.
  - `build_args_via_tunnel`: `--endpoint 127.0.0.1 --port 15000`이 있고, `--source-label db@app`이 있고, 원래 endpoint가 인자에 없다.
- [ ] **Step 2: 실패 확인** → 구현 → `cargo test --lib && cargo clippy --all-targets -- -D warnings`
- [ ] **Step 3: 커밋**: `feat(desktop): SSH 터널을 실행 흐름·키체인·askpass 에 연결`

### Task 5: 화면

**Files:** Modify `desktop/ui/index.html`, `desktop/ui/js/editor.js`, `desktop/ui/js/list.js`, `desktop/ui/styles.css`

- [ ] **Step 1: 편집 팝업**
  - "SSH 터널 사용" 체크박스(`#f-ssh-enabled`)를 둔다. 켜면 `<fieldset id="ssh-fields">`가 보인다.
  - fieldset 안의 요소
    - SSH 호스트 `#f-ssh-host`(필수), 포트 `#f-ssh-port`(placeholder 22), 사용자 `#f-ssh-user`
    - 인증 세그먼트 `name="sshAuth"`: `agent`(기본) / `keyFile` / `password`. 라벨은 "ssh-agent·config" / "키 파일" / "비밀번호"
    - 키 파일 `#f-ssh-key` + 선택 버튼: keyFile일 때만 보인다.
    - 비밀값 `#f-ssh-secret`: keyFile이면 라벨 "키 암호(있으면)", password면 "SSH 비밀번호". agent일 때는 숨긴다. 편집할 때 비우면 유지한다.
    - 로컬 포트 세그먼트 `name="sshLocalPort"`: 자동(기본) / 고정. 고정이면 숫자 칸 `#f-ssh-local-port`
    - 안내 `.help`: "터널을 쓰면 위의 Endpoint·Port는 bastion에서 보이는 DB 주소입니다."
  - 터널을 켜면 SSL 모드의 `verify-full` option을 `disabled`로 바꾼다. 이미 verify-full이면 `verify-ca`로 바꾸고, SSL 모드 아래에 Global Constraints의 문구를 보여준다.
  - 검증 규칙(blur와 저장)
    - 호스트는 필수이고 `-`로 시작하면 안 된다.
    - 사용자는 `-`로 시작하면 안 된다.
    - 포트와 고정 로컬 포트는 1~65535다.
    - keyFile이면 경로가 필수다.
  - `readForm()`에 `ssh`를 넣는다(꺼져 있으면 null). save 호출에 `sshPassword: {kind:'keep'|'set'}`를 추가한다.
  - 저장한 뒤에는 비밀값 칸을 비우고, 스냅샷(변경 감지)에 SSH 칸도 포함한다.
- [ ] **Step 2: 목록**
  - 터널을 쓰는 행의 엔드포인트 칸 앞에 `<span class="badge ssh">SSH</span>`를 붙인다.
  - 칸의 `title`은 `"<endpoint> via <ssh host>"`이다.
  - 배지 색은 중립 계열을 쓰고, 다크·라이트 모두 대비 4.5:1 이상으로 계산해 확인한다.
- [ ] **Step 3: 브라우저 확인**(목업)
  - 터널을 켜고 끌 때 칸이 펼쳐지고 접히는지
  - 인증 방식별로 칸이 바뀌는지
  - verify-full이 비활성되고 자동으로 바뀌는지
  - 저장 payload에 `ssh`와 `sshPassword`가 들어가는지
  - 바깥 클릭과 Esc 규칙이 유지되는지
  - 다크·라이트 스크린샷
- [ ] **Step 4: 커밋**: `feat(desktop): 편집 팝업에 SSH 터널 설정, 목록에 SSH 표시`

### Task 6: E2E 검증과 문서

**Files:** Modify `README.md` (데스크톱 절과 CLI 플래그 표), `desktop/src-tauri/src/tunnel.rs`(ignored E2E 테스트)

- [ ] **Step 1: ignored 테스트 `tunnel_e2e_against_env`**
  - env `TD_E2E_SSH_HOST/PORT/USER/PASSWORD`와 `TD_E2E_DB_HOST/PORT`가 있을 때만 실행한다.
  - 실제 `ssh_binary()`로 터널을 연다. password 인증에는 현재 테스트 바이너리를 askpass로 쓸 수 없으므로 askpass 경로는 앱 실행으로 확인한다. 이 테스트는 agent·키 인증만 다룬다.
  - TCP로 연결되는지 확인하고, drop 후 포트가 해제되는지 확인한다.
- [ ] **Step 2: Docker 종단 확인**(수동, 결과를 기록)
  1. 사용자 정의 네트워크를 만들고 `mysql:8.4`와 sshd 컨테이너를 같은 네트워크에 띄운다. sshd 포트는 `127.0.0.1:2222`에만 publish하고, 비밀번호와 공개키 인증을 모두 켠다.
  2. 앱과 같은 인자로 확인한다. 디버그 빌드 `td-export-desktop`을 askpass로 지정하고 `ssh`를 실행한 뒤 CLI를 실행한다.
     - 비밀번호 인증으로 xlsx가 생성되는지
     - 키 인증(BatchMode)으로 생성되는지
     - 틀린 비밀번호면 빠르게 실패하는지
     - 같은 프로필 두 개를 연달아 실행해도 서로 다른 로컬 포트를 쓰고, 끝나면 ssh 프로세스가 남지 않는지(`pgrep ssh`)
     - 결과 파일 이름이 `--source-label` 값(`mysql`)으로 나오는지
  3. 확인이 끝나면 컨테이너와 네트워크를 지운다.
- [ ] **Step 3: README**
  - CLI 표에 `--source-label`을 추가한다.
  - 데스크톱 절에 "SSH 터널(bastion)" 항목을 추가한다.
    - 시스템 OpenSSH가 필요하다.
    - 지원하는 인증 방식
    - 호스트 키 정책(accept-new)
    - 터널에서 verify-full을 쓸 수 없는 이유
    - 로컬 포트를 자동 또는 고정으로 고를 수 있다.
    - Windows의 SSH_ASKPASS 동작은 확인하지 못했다.
- [ ] **Step 4: 커밋**: `docs: SSH 터널 사용법·제약 문서화`
