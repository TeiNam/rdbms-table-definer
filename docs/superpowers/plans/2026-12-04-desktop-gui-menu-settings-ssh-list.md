# 메뉴·About·설정(언어·업데이트) + SSH 접속 목록 구현 계획

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 다음을 추가한다.
- 직접 구성한 메뉴와 Table Definer About(아이콘·버전·저장소 주소)
- 설정 창(한국어/English, 업데이트 확인)
- 메뉴에서 여는 SSH 접속 목록. 프로필이 참조로 연결한다.

**Architecture:**
- Rust 쪽 새 모듈
  - `json_store.rs`: 원자적 JSON 파일 저장소. profiles·settings·ssh 접속이 함께 쓴다.
  - `i18n.rs`: 현재 언어(전역)와 `tr(ko, en)`
  - `settings.rs`, `menu.rs`, `update.rs`, `ssh_conn.rs`
- 화면 쪽: `js/i18n.js` 사전과 `data-i18n` 속성으로 문구를 바꾼다. 설정 팝업과 SSH 접속 관리 팝업을 추가하고, 메뉴 이벤트는 Tauri event로 받는다.

**Tech Stack:** 기존과 같다. 추가 의존성은 둘이다.
- `ureq` 3.5(HTTPS GET, rustls 기본)
- `tauri-plugin-opener` 2.7(Rust 쪽에서만 URL 열기. 프런트엔드 권한은 주지 않는다)

**Spec:** `docs/superpowers/specs/2026-12-04-desktop-gui-design.md`의 "4차 변경", "5차 변경" 절

## Global Constraints
- 저장소 주소: `https://github.com/TeiNam/table-define-exporter`. 릴리즈 API: `https://api.github.com/repos/TeiNam/table-define-exporter/releases/latest`. User-Agent: `table-definer`
- 브라우저로 여는 URL은 `https://github.com/TeiNam/table-define-exporter/`로 시작해야 한다. 아니면 거절한다.
- About의 copyright는 `© 2026 teinam · MIT`이고, credits(macOS)와 website(Linux)는 저장소 주소다.
- 앱 버전 = 루트 CLI 버전(지금 0.1.52)이다. 앱 식별자 `dev.teinam.td-export`는 바꾸지 않는다.
- 설정 기본값: `checkUpdatesOnStartup = true`. language는 저장돼 있지 않으면 화면이 OS 언어(`navigator.language`가 `ko`로 시작하면 `ko`, 아니면 `en`)로 정해 저장한다.
- 모든 팝업은 바깥 클릭으로 닫히지 않는다. 새 팝업(설정, SSH 접속 관리)은 Esc와 닫기 버튼으로 닫힌다.
- 다른 팝업이 열려 있으면 메뉴의 "설정…"과 "SSH 접속 관리…"는 무시한다. 팝업이 겹치지 않게 하려는 것이다.
- SSH 접속 비밀값의 키체인 계정은 `ssh-conn:<접속 id>`다. 프로필 직접 입력 방식의 계정 `<프로필 id>:ssh`는 그대로다.
- 번역 대상은 화면 문구, 메뉴, 앱(Rust 데스크톱) 오류 문구다. CLI 로그 줄은 번역하지 않는다.
- 기존 파일(`profiles.json`, 키체인 항목)은 그대로 읽혀야 한다.

## Review Focus
1. **SSH 접속을 쓰는 프로필이 있는데 그 접속을 지우는 경우**: 거절하고, 어느 프로필이 쓰는지 이름을 보여준다. Task 5 `delete_connection_in_use_is_rejected`
2. **프로필이 가리키는 SSH 접속이 없는 경우**(파일 손상, 수동 편집): 그 프로필만 실패하고 다음 프로필로 넘어간다. Task 6 `resolve_missing_connection_errors`
3. **업데이트 확인이 오프라인이거나, rate limit(403)이거나, 태그 형식이 이상한 경우**: 앱이 죽지 않는다. 수동 확인은 오류 문구를 보여주고, 자동 확인은 조용히 넘어간다. Task 4 `parse_release_*`, `is_newer_*`
4. **팝업이 열린 상태에서 메뉴로 설정이나 SSH 관리를 여는 경우**: 팝업이 겹치지 않는다. Task 8 브라우저 확인
5. **언어를 바꾼 직후**: 이미 그려진 목록, 버튼 라벨, 메뉴, 이후의 Rust 오류 문구까지 모두 바뀐 언어로 나온다. Task 2 `tr_follows_current_language`, Task 7·8 브라우저 확인

---

### Task 1: 앱 버전을 CLI 버전과 맞춤

**Files:** Modify:
- `desktop/src-tauri/Cargo.toml`: version을 `0.1.52`로 바꾸고 Cargo.lock을 갱신한다.
- `desktop/src-tauri/tauri.conf.json`: `"version"` 키를 지운다. 그러면 Cargo 버전을 쓴다.
- `.github/workflows/release.yml`: bump 단계에서 루트와 같은 awk로 `desktop/src-tauri/Cargo.toml`을 바꾼다. `desktop/src-tauri/Cargo.lock`의 `name = "td-export-desktop"` 다음 version 줄도 바꾸고, 세 파일을 커밋한다.

- [ ] **Step 1: 테스트** (`desktop/src-tauri/src/lib.rs` tests): `desktop_version_matches_cli_version`
  - `include_str!("../../../Cargo.toml")`에서 첫 `version = "…"`을 읽는다.
  - 그 값이 `env!("CARGO_PKG_VERSION")`과 같아야 한다.
- [ ] **Step 2: 실패 확인** → 버전을 바꾼다 → 통과 확인: `cd desktop/src-tauri && cargo test --lib desktop_version`
- [ ] **Step 3: release.yml 수정**
  - awk로 바꾼 결과를 로컬에서 확인한다. 임시 사본에 같은 awk를 적용해 `0.1.53`이 되는지 본다.
  - `git add Cargo.toml Cargo.lock desktop/src-tauri/Cargo.toml desktop/src-tauri/Cargo.lock`
- [ ] **Step 4: 커밋**: `chore: 데스크톱 앱 버전을 CLI 버전과 맞추고 릴리즈 bump 에 포함`

### Task 2: JSON 저장소 통합·i18n 코어·설정 저장

**Files:**
- Create: `desktop/src-tauri/src/json_store.rs`, `i18n.rs`, `settings.rs`
- Modify: `profile.rs`(ProfileStore를 `JsonStore<Vec<Profile>>`로 바꿈), `commands.rs`, `lib.rs`(커맨드 등록), 모든 Rust 사용자 문구

**Interfaces:**
- Produces:

```rust
// json_store.rs — 기존 ProfileStore 동작(없으면 기본값, 깨지면 .bak 복사 후 오류, tmp→rename 저장)을 그대로 일반화
pub struct JsonStore<T> { path: PathBuf, _t: PhantomData<T> }
impl<T: Serialize + DeserializeOwned + Default> JsonStore<T> {
    pub fn new(path: PathBuf) -> Self; pub fn load(&self) -> Result<T, String>; pub fn save(&self, value: &T) -> Result<(), String>;
}
pub type ProfileStore = JsonStore<Vec<Profile>>; // profile.rs 에서 재노출 — 기존 호출부 변경 최소화

// i18n.rs
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)] #[serde(rename_all = "lowercase")]
pub enum Lang { Ko, En }
pub fn set_lang(lang: Lang); pub fn lang() -> Lang;
pub fn tr(ko: &str, en: &str) -> String; // 현재 언어 쪽을 돌려준다

// settings.rs
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)] #[serde(rename_all = "camelCase")]
pub struct Settings { pub language: Option<Lang>, #[serde(default = "yes")] pub check_updates_on_startup: bool }
impl Default for Settings { /* language None, check_updates_on_startup true */ }
#[tauri::command] pub fn get_settings(app: AppHandle) -> Settings;          // 읽기 실패 시 기본값(앱을 막지 않음)
#[tauri::command] pub fn save_settings(app: AppHandle, settings: Settings) -> Result<Settings, String>; // 저장 + set_lang + 메뉴 재구성(Task 3)
```

- 현재 언어는 운영 코드에서는 전역 `AtomicU8`이다. `#[cfg(test)]`에서는 `thread_local!`로 둔다. 병렬 테스트끼리 언어가 섞이지 않게 하려는 것이다.
- 시작할 때 `lib.rs` setup에서 settings를 읽어 language가 Some이면 `set_lang`한다.
- 문구 변환: `desktop/src-tauri/src`에서 테스트·주석이 아닌 한국어 문자열 리터럴을 모두 `tr("…", "…")`로 바꾼다.
  - 확인 명령: `rg -n '"[^"]*[가-힣][^"]*"' src --glob '!**/tests**'`. 대상은 tests 모듈 밖이다.
  - 영어 문구는 같은 뜻으로 짧게 쓴다. 예: `"로컬 포트 {p} 이 사용 중입니다"` → `"Local port {p} is already in use"`
  - 기존 테스트는 한국어 기본값(`Lang::Ko`)이라 그대로 통과해야 한다.
- 설정 파일이 깨진 경우: `get_settings`는 기본값을 돌려준다. 다음 `save_settings`가 덮어쓴다. settings는 잃어도 되는 값이고, `.bak`은 JsonStore가 남긴다.

- [ ] **Step 1: 테스트**
  - `json_store_roundtrip_and_corrupt_backup`: 기존 profile 테스트를 옮겨 일반화한다.
  - `tr_follows_current_language`: 기본은 ko이고, `set_lang(En)` 뒤에는 en이다.
  - `settings_default_checks_updates`: 기본값의 `check_updates_on_startup`이 true다.
  - `settings_json_without_flag_defaults_true`: `{"language":"en"}`이면 true다.
  - `profile_validate_message_in_english`: `set_lang(En)` 뒤에 Endpoint가 빈 프로필을 validate하면 영어 문구다.
- [ ] **Step 2: 실패 확인** → 구현 → `cargo test --lib && cargo clippy --all-targets -- -D warnings`
- [ ] **Step 3: 커밋**: `feat(desktop): JSON 저장소 통합, 앱 문구 한국어/영어, 설정 저장`

### Task 3: 메뉴·About

**Files:** Create `desktop/src-tauri/src/menu.rs`. Modify `lib.rs`(setup에서 메뉴 설정, `on_menu_event`), `settings.rs`(save 뒤 `app.set_menu(build_menu(app)?)`)

**Interfaces:**
- Produces:

```rust
pub const REPO_URL: &str = "https://github.com/TeiNam/table-define-exporter";
pub const MENU_SETTINGS: &str = "settings";          // 이벤트 이름: "menu://settings"
pub const MENU_SSH: &str = "ssh-connections";        // 이벤트 이름: "menu://ssh-connections"
pub fn about_metadata(version: &str, icon: Option<Image<'static>>) -> AboutMetadata<'static>;
pub fn menu_labels() -> MenuLabels; // 현재 언어 기준 라벨 묶음 (pure, 테스트 대상)
pub fn build_menu<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Menu<R>>;
```

- about_metadata의 값
  - name `Table Definer`, version `CARGO_PKG_VERSION`
  - copyright `© 2026 teinam · MIT`
  - credits(macOS)와 website(Linux)는 REPO_URL, website_label은 `GitHub`
  - icon은 `app.default_window_icon()`
- macOS 메뉴(cfg target_os = "macos")
  - 앱 메뉴: About / 구분선 / 설정…(accelerator `CmdOrCtrl+,`, id MENU_SETTINGS) / SSH 접속 관리…(id MENU_SSH) / 구분선 / Services / 구분선 / Hide / Hide Others / Show All / 구분선 / Quit
  - 편집 메뉴: Undo / Redo / 구분선 / Cut / Copy / Paste / Select All
  - 윈도우 메뉴: Minimize / Zoom
- 그 밖의 OS
  - 파일 메뉴: 설정… / SSH 접속 관리… / 구분선 / Quit
  - 편집 메뉴: 위와 같다.
  - 도움말 메뉴: About
- 라벨(ko / en)
  - "Table Definer 정보" / "About Table Definer"
  - "설정…" / "Settings…"
  - "SSH 접속 관리…" / "SSH Connections…"
  - "편집" / "Edit", "윈도우" / "Window", "파일" / "File", "도움말" / "Help"
  - 시스템 항목(Undo 등)은 Tauri predefined 기본 문구를 쓴다.
- `on_menu_event`: id가 MENU_SETTINGS나 MENU_SSH이면 `app.emit("menu://<id>", ())`

- [ ] **Step 1: 테스트**
  - `about_metadata_has_repo_and_version`: credits와 website가 REPO_URL이고, version이 CARGO_PKG_VERSION이고, name이 `Table Definer`다.
  - `menu_labels_follow_language`: ko는 "설정…", en은 "Settings…"
- [ ] **Step 2: 실패 확인** → 구현 → `cargo test --lib && cargo clippy …`
- [ ] **Step 3: 실제 확인**: `npm run tauri dev`로 메뉴바에 "Table Definer"가 나오는지 본다. About 창에 아이콘·버전·주소가 나오는지 macOS 스크린샷(`screencapture -l` 또는 수동)으로 확인하고, 안 되면 사용자 확인 항목으로 남긴다.
- [ ] **Step 4: 커밋**: `feat(desktop): 메뉴바와 About(아이콘·버전·저장소 주소)`

### Task 4: 업데이트 확인

**Files:**
- Create: `desktop/src-tauri/src/update.rs`
- Modify:
  - `Cargo.toml`: `ureq = "3.5"`, `tauri-plugin-opener = "2.7"`. 설치 전에 crates.io에서 최신 stable을 다시 확인한다.
  - `lib.rs`: plugin 등록과 커맨드 등록. capability는 바꾸지 않는다.

**Interfaces:**
- Produces:

```rust
pub const RELEASES_API: &str = "https://api.github.com/repos/TeiNam/table-define-exporter/releases/latest";
#[derive(Serialize, Clone, Debug, PartialEq)] #[serde(rename_all = "camelCase")]
pub struct UpdateInfo { pub current: String, pub latest: String, pub url: String, pub has_update: bool }
pub fn parse_version(tag: &str) -> Option<(u64, u64, u64)>; // "v0.1.60" / "0.1.60" → Some, 그 밖 None
pub fn is_newer(latest: &str, current: &str) -> bool;      // 둘 다 파싱돼야 true 가능
pub fn parse_release(json: &str) -> Result<(String, String), String>; // (tag_name, html_url)
pub fn is_allowed_url(url: &str) -> bool;                   // REPO_URL + "/" 로 시작
#[tauri::command] pub async fn check_update() -> Result<UpdateInfo, String>; // spawn_blocking 안에서 ureq GET (timeout 10s, UA "table-definer", Accept application/vnd.github+json)
#[tauri::command] pub fn open_release_page(app: AppHandle, url: String) -> Result<(), String>; // is_allowed_url 아니면 Err
```

- [ ] **Step 1: 테스트**
  - `parse_version_accepts_v_prefix`: `v0.1.60`과 `0.1.60`은 Some이다. `"latest"`, `"v1.2"`, `"v1.2.3-rc1"`은 None이다. 사전 릴리즈는 비교하지 않는다.
  - `is_newer_compares_numerically`: `("v0.1.100","0.1.52")`는 true, `("v0.1.52","0.1.52")`는 false, `("garbage","0.1.52")`는 false
  - `parse_release_reads_tag_and_url`: 샘플 JSON `{"tag_name":"v0.1.60","html_url":"https://github.com/TeiNam/table-define-exporter/releases/tag/v0.1.60"}`
  - `parse_release_rejects_missing_fields`: rate limit 응답 `{"message":"API rate limit exceeded"}`이면 Err
  - `is_allowed_url_only_repo`: 저장소 릴리즈 URL은 true다. `https://github.com/evil/x`, `https://github.com/TeiNam/table-define-exporter.evil.com/`, `javascript:alert(1)`은 false다.
- [ ] **Step 2: 실패 확인** → 구현 → `cargo test --lib && cargo clippy …`
- [ ] **Step 3: 실제 확인**: `check_update`를 ignored 테스트로 실제 GitHub API에 한 번 호출해 현재 최신 태그를 받아 오는지 본다. 결과만 기록하고 커밋하지 않는다.
- [ ] **Step 4: 커밋**: `feat(desktop): GitHub 릴리즈 기반 업데이트 확인`

### Task 5: SSH 접속 목록 백엔드

**Files:** Create `desktop/src-tauri/src/ssh_conn.rs`. Modify `profile.rs`, `commands.rs`, `secrets.rs`, `lib.rs`

**Interfaces:**
- Produces:

```rust
// ssh_conn.rs
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)] #[serde(rename_all = "camelCase")]
pub struct SshConnection { pub id: String, pub name: String, pub host: String, pub port: Option<u16>,
    pub user: Option<String>, pub auth: SshAuth, pub key_file: Option<PathBuf> }
impl SshConnection {
    pub fn validate(&self, others: &[SshConnection]) -> Result<(), String>; // 이름 필수·대소문자 무시 중복 금지 + validate_ssh 와 같은 host/user/port/keyFile 규칙
    pub fn tidy(self) -> Self;
    pub fn tunnel(&self, local_port: Option<u16>) -> SshTunnel;
}
pub type SshConnStore = JsonStore<Vec<SshConnection>>; // app_config_dir()/ssh_connections.json
#[tauri::command] pub fn list_ssh_connections(app) -> Result<Vec<SshConnection>, String>;
#[tauri::command] pub fn save_ssh_connection(app, connection: SshConnection, password: PasswordUpdate) -> Result<SshConnection, String>;
#[tauri::command] pub fn delete_ssh_connection(app, id: String) -> Result<(), String>;
pub fn users_of(id: &str, profiles: &[Profile]) -> Vec<String>; // 이 접속을 쓰는 프로필 이름
// secrets.rs
pub fn ssh_conn_account(conn_id: &str) -> String; // "ssh-conn:<id>"
// profile.rs — 연결 방식
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)] #[serde(rename_all = "camelCase")]
pub struct SshLink { pub connection_id: String, pub local_port: Option<u16> }
// Profile 에 추가: #[serde(default)] pub ssh_link: Option<SshLink>,
```

- `Profile::validate`
  - `ssh`와 `ssh_link`가 둘 다 Some이면 거절한다.
  - `ssh_link`가 있으면 `local_port != Some(0)`이어야 하고, verify-full은 거절한다(기존 문구).
- 프로필 저장 시 SSH 비밀값 규칙(`ssh_secret_action`): 링크로 바꾸면 `ssh == None`이 되므로 프로필 자신의 `<id>:ssh`는 Delete된다. 기존 규칙 그대로다.
- `save_ssh_connection`: 새 접속이고 Keep이면 키체인을 건드리지 않는다. 비밀값은 선택이다(키 파일 방식). agent이면 `ssh-conn:<id>`를 Delete한다.
- `delete_ssh_connection`: `users_of`가 비어 있지 않으면 `tr("이 SSH 접속을 쓰는 프로필이 있어 삭제할 수 없습니다: {names}", …)`로 거절한다. 비어 있으면 키체인을 먼저 지우고 JSON을 저장한다.
- 프로필 삭제는 그대로다(접속은 남는다).

- [ ] **Step 1: 테스트**
  - `connection_validate_rules`: 빈 이름, 중복 이름(대소문자 무시), `-` 호스트, keyFile인데 경로 없음
  - `profile_rejects_both_manual_and_link`
  - `profile_link_rejects_verify_full`
  - `loads_profile_without_ssh_link`: 3차 형식 JSON
  - `delete_connection_in_use_is_rejected`: 주입식 함수(`remove_connection(store, profiles, id, delete_secret)`)로 테스트한다. 거절 문구에 프로필 이름이 있어야 하고, 파일은 그대로여야 한다.
  - `delete_unused_connection_deletes_secret_first`
- [ ] **Step 2: 실패 확인** → 구현 → `cargo test --lib && cargo clippy …`
- [ ] **Step 3: 커밋**: `feat(desktop): SSH 접속 목록 저장소와 프로필 연결`

### Task 6: 실행 흐름에 SSH 접속 연결 반영

**Files:** Modify `desktop/src-tauri/src/runner.rs`, `ssh_conn.rs`

**Interfaces:**
- Produces: `pub fn resolve_tunnel(p: &Profile, conns: &[SshConnection]) -> Result<Option<(SshTunnel, String)>, String>`
  - 직접 입력이면 `Some((p.ssh.clone(), ssh_account(&p.id)))`
  - 연결이면 `Some((conn.tunnel(link.local_port), ssh_conn_account(&conn.id)))`
  - 접속이 없으면 `Err(tr("SSH 접속을 찾을 수 없습니다", "SSH connection not found"))`
  - 없으면 `None`
- `run_batch`
  - `SshConnStore`를 한 번 읽는다. 읽기 실패는 연결 프로필에서만 실패로 처리한다.
  - `reserved`는 직접 입력과 연결 양쪽의 고정 local_port를 모두 모은다.
- `run_profile`: `resolve_tunnel` 결과로 기존 터널 흐름을 탄다. Password 인증인데 비밀값이 없으면 기존 문구로 실패한다.
- 목록 표시용으로 `list_profiles` 결과는 그대로 두고, 화면이 `list_ssh_connections`와 합쳐서 그린다.

- [ ] **Step 1: 테스트**
  - `resolve_manual_tunnel`
  - `resolve_linked_tunnel_uses_profile_local_port`: 접속 host가 tunnel.host가 되고, `local_port`는 프로필 값이다.
  - `resolve_missing_connection_errors`
  - `reserved_ports_include_linked`: 순수 함수 `reserved_ports(&[Profile]) -> Vec<u16>`
- [ ] **Step 2: 실패 확인** → 구현 → `cargo test --lib && cargo clippy …`
- [ ] **Step 3: 커밋**: `feat(desktop): 연결된 SSH 접속으로 터널 실행`

### Task 7: 화면 i18n

**Files:**
- Create: `desktop/ui/js/i18n.js`
- Modify: `index.html`(모든 고정 문구에 `data-i18n="key"`, placeholder와 aria-label은 `data-i18n-attr="placeholder:key;aria-label:key"`), `js/*.js`(동적 문구를 `t(key, params)`로)

**Interfaces:**
- Produces:

```js
export const LANGS = ["ko", "en"];
export function detectLang(navLang) // "ko-KR" → "ko", 그 밖 → "en"
export function setLang(lang)        // 현재 언어 변경 + document.documentElement.lang + applyI18n(document)
export function getLang()
export function t(key, params = {})  // "{n}" 치환, 키 없으면 key 그대로(개발 중 발견용)
export function applyI18n(root)      // data-i18n / data-i18n-attr 적용
```

- 사전에는 기존 화면 문구 전부와 새 문구(설정, SSH 접속 관리)를 넣는다. 키는 `area.name` 형식이다(예: `editor.title.new`, `run.selected`).
- 언어를 바꾸면 `setState({})`로 목록과 버튼을 다시 그린다. 열려 있는 팝업의 고정 문구는 applyI18n으로 바뀐다.
- 영어 화면에서도 레이아웃이 깨지지 않는지 960px 폭에서 확인한다.

- [ ] **Step 1: 사전과 함수 작성** + `node --check`
- [ ] **Step 2: 브라우저 확인**(목업): `__TAURI__.core.invoke("get_settings")`가 `{language:"en"}`이면 첫 화면이 영어다. 확인 기준은 다음과 같다.
  - 모든 버튼, 라벨, 도움말, 빈 목록 문구, 로그 팝업 요약이 영어다.
  - `document.body.innerText`에 한글이 남지 않는다. 사용자 데이터는 제외한다.
  - ko로 바꾸면 한글이 다시 나온다.
- [ ] **Step 3: 커밋**: `feat(desktop): 화면 문구 한국어/영어`

### Task 8: 설정 팝업·업데이트 표시·메뉴 이벤트

**Files:** Create `desktop/ui/js/settings.js`. Modify `index.html`, `js/app.js`, `styles.css`

- [ ] **Step 1: 설정 팝업 `<dialog id="settings-dialog">`**
  - 언어 라디오(한국어/English): 바꾸면 즉시 `save_settings`를 호출하고 `setLang`한다.
  - 현재 버전: `check_update`를 호출하지 않아도 보여야 하므로, 시작할 때 `get_version` 커맨드(`CARGO_PKG_VERSION`)로 받는다. 이 커맨드는 Task 4에 함께 추가한다.
  - `[업데이트 확인]` 버튼
    - 진행 중이면 버튼을 비활성화한다.
    - 결과 영역(`role="status"`)에 다음 셋 중 하나를 보여준다.
      - "최신 버전입니다"
      - "새 버전 vX 가 있습니다" + `[다운로드 페이지 열기]`(`open_release_page`)
      - 오류 문구
  - `☑ 시작할 때 자동 확인`: 바꾸면 즉시 저장한다.
  - 닫기 버튼과 Esc로 닫힌다.
- [ ] **Step 2: 시작 흐름**(`app.js`)
  1. `get_settings`를 호출한다. language가 없으면 `detectLang(navigator.language)`로 정하고 `save_settings`한다.
  2. `setLang`
  3. `checkUpdatesOnStartup`이면 `check_update`를 백그라운드로 호출한다. `hasUpdate`일 때만 헤더에 `<button class="update-badge">`를 띄운다. 문구는 `t("update.badge",{v})`이고, 누르면 다운로드 페이지를 연다. 오류는 무시한다.
- [ ] **Step 3: 메뉴 이벤트**
  - `tauri.event.listen("menu://settings", …)`와 `"menu://ssh-connections"`를 받는다.
  - `document.querySelector("dialog[open]")`이 있으면 무시한다.
  - 권한은 `core:default`에 event가 포함되는지 확인한다. 빠져 있으면 `core:event:default`를 추가하고, 이를 Ruling으로 기록한다.
- [ ] **Step 4: 브라우저 확인**(목업)
  - 설정 팝업에서 언어를 바꾸면 화면 전체가 즉시 바뀌는지
  - 자동 확인 토글이 저장되는지
  - 업데이트 확인의 세 가지 결과(최신, 새 버전, 오류)
  - 헤더 배지가 hasUpdate일 때만 나오는지
  - 편집 팝업이 열린 상태에서 `menu://settings`를 보내면 설정이 열리지 않는지
  - 바깥 클릭으로 닫히지 않는지
  - 다크·라이트 스크린샷
- [ ] **Step 5: 커밋**: `feat(desktop): 설정 팝업(언어·업데이트 확인)과 메뉴 연결`

### Task 9: SSH 접속 관리 팝업·편집 팝업 연결

**Files:** Create `desktop/ui/js/ssh-connections.js`. Modify `index.html`, `js/editor.js`, `js/list.js`, `js/state.js`(state에 `sshConnections`), `styles.css`

- [ ] **Step 1: 관리 팝업 `<dialog id="ssh-dialog">`**
  - 목록 표: 이름 · 호스트 · 포트 · 사용자 · 인증 · 사용 중(프로필 수) · 편집
  - `+ 추가`를 누르면 같은 팝업 안의 편집 폼으로 바뀐다. 폼 필드는 이름, 호스트, 포트, 사용자, 인증 세그먼트, 키 파일, 비밀번호/키 암호다. 검증 규칙은 3차와 같고 이름은 필수다.
  - 삭제: 사용 중이면 버튼을 비활성화하고 title에 프로필 이름을 보여준다. 서버 거절 문구도 보여준다.
  - 바깥 클릭으로 닫히지 않고, 편집 중 Esc나 취소를 누르면 변경 확인을 한다(편집 팝업과 같은 규칙).
- [ ] **Step 2: 프로필 편집 팝업 SSH 영역**
  - "SSH 터널 사용" 아래에 세그먼트 `직접 입력 | 저장된 접속`을 둔다.
  - 저장된 접속: `<select id="f-ssh-conn">`(이름 — host)과 프로필별 로컬 포트(자동/고정)만 보인다. 직접 입력 필드는 숨긴다.
  - 직접 입력: 기존 필드를 그대로 쓰고 `[새 SSH 접속으로 저장]` 버튼을 둔다.
    - 누르면 이름을 묻는 작은 입력(같은 팝업 안의 인라인 입력)을 띄운다.
    - `save_ssh_connection`(비밀번호 칸 값 포함)을 호출한다.
    - 성공하면 모드를 "저장된 접속"으로 바꾸고 그 접속을 선택한다.
  - `readForm()`: 저장된 접속이면 `ssh: null, sshLink: {connectionId, localPort}`, 직접 입력이면 지금과 같다.
  - 저장된 접속이 0개면 "저장된 접속" 선택지를 비활성화하고 안내 문구를 보여준다.
- [ ] **Step 3: 목록**: 연결 프로필의 SSH 배지 title은 `<endpoint> via <접속 이름>(<host>)`이다.
- [ ] **Step 4: 브라우저 확인**(목업)
  - 추가, 편집, 삭제
  - 사용 중인 접속은 삭제가 막히는지
  - 직접 입력 → "새 SSH 접속으로 저장" → 연결 모드로 바뀌고 payload가 `sshLink`인지
  - 연결 모드에서 verify-full이 비활성인지
  - 영어 화면
  - 다크·라이트 스크린샷
- [ ] **Step 5: 커밋**: `feat(desktop): SSH 접속 관리 팝업과 프로필 연결`

### Task 10: 문서·종단 확인

**Files:** Modify `README.md`, `docs/…/design.md`(확인 결과)

- [ ] **Step 1: README**
  - 메뉴와 About 설명
  - 설정 창: 언어, 업데이트 확인. 자동 확인은 기본 켜짐이고 GitHub API만 호출한다.
  - SSH 접속 관리: 참조 방식, 삭제 제한, 비밀값 저장 위치
  - 알려진 제약: 릴리즈에 아직 데스크톱 설치 파일이 없다.
- [ ] **Step 2: 실제 앱 확인**: `npm run tauri dev`로 아래를 확인하고 결과를 기록한다. 자동화가 안 되는 부분은 사용자 확인 항목으로 둔다.
  - 메뉴 문구(ko/en 전환 포함)
  - About 창
  - ⌘,로 설정이 열리는지
  - SSH 접속 관리 메뉴
- [ ] **Step 3: 연결 SSH E2E**(선택): Docker sshd를 다시 띄워, 연결 방식 프로필을 `resolve_tunnel` → `open_tunnel` → CLI 순서로 실행해 본다. 기존 E2E 테스트에 연결 경로 단계를 추가한다.
- [ ] **Step 4: 커밋**: `docs: 메뉴·설정·SSH 접속 관리 문서화`
