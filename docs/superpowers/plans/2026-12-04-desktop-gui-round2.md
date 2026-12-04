# Table Definer 2차 변경 구현 계획

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 데스크톱 앱을 Table Definer로 바꾸고 다음을 추가한다.
- 테이블 모양 아이콘
- 환경(prd/stg/dev)과 태그
- 환경별로 묶는 한 줄 목록
- 편집 팝업과 실행 로그 팝업
- OS를 따르는 다크/라이트 테마

**Architecture:**
- Rust 쪽은 `Profile`에 `environment: Option<Environment>`와 `tags: Vec<String>`만 추가한다. 기존 JSON을 그대로 읽을 수 있게 둘 다 serde default로 둔다.
- 화면은 기존 `desktop/ui` 3파일을 재구성한다. 팝업은 네이티브 `<dialog>.showModal()`을 쓴다. 바깥을 클릭해도 닫히지 않는 게 기본 동작이고, 포커스 가둠도 기본으로 제공된다.
- 아이콘은 SVG 하나를 `tauri icon`에 넣어 모든 크기를 만든다.

**Tech Stack:** 기존과 같다 (Tauri 2.13, 바닐라 JS). 새 의존성은 없다.

**Spec:** `docs/superpowers/specs/2026-12-04-desktop-gui-design.md`의 "2차 변경" 절 (1차 내용도 유효)

## Global Constraints
- 앱 식별자 `dev.teinam.td-export`는 바꾸지 않는다. 설정 폴더가 바뀌어 저장된 프로필을 잃기 때문이다. 사이드카 이름 `td-export`도 그대로 둔다.
- `productName`과 창 제목은 `Table Definer`로 한다.
- 환경 값은 `prd`, `stg`, `dev`만 쓴다. 표시 순서와 실행 순서는 prd → stg → dev → 미지정이다.
- 환경 색: prd `--color-env-prd`(빨강), stg `--color-env-stg`(주황), dev `--color-env-dev`(초록). 색만으로 구분하지 않고 텍스트 배지를 함께 쓴다.
- 라이트 토큰은 spec 표 값을 그대로 쓴다. 다크 토큰은 기존 값을 쓴다. `@media (prefers-color-scheme: light)`로만 전환한다.
- 팝업은 바깥 클릭으로 닫히지 않는다. 실행 로그 팝업은 실행 중에는 닫을 수 없고, 완료 후에도 자동으로 닫히지 않는다.
- 동적 값은 textContent/value로만 넣는다 (innerHTML 금지). CSP `'self'`를 유지하고 인라인 style 속성을 쓰지 않는다.

## Review Focus
1. **기존 `profiles.json`에 `environment`·`tags` 키가 없는 경우**: 그대로 읽혀야 하고 "미지정" 그룹에 들어가야 한다. Task 1 `loads_profile_without_environment_and_tags`.
2. **태그 입력에 공백, 중복(대소문자만 다름), 빈 값, 너무 긴 값이 섞인 경우**: 정리해서 저장하거나 명확히 거절한다. Task 1 `tidy_tags_*`, `validate_rejects_long_tag`.
3. **실행 중 Esc나 시스템 동작으로 로그 팝업이 닫히는 경우**: 진행 상황을 놓친다. `close` 이벤트에서 실행 중이면 다시 연다. Task 3 브라우저 확인 항목.
4. **편집 중 Esc나 취소를 누른 경우**: 입력한 내용이 경고 없이 사라지면 안 된다. 변경이 있으면 확인한다. Task 3 브라우저 확인 항목.
5. **라이트 테마에서 경고·태그·환경 배지의 대비가 부족한 경우**: Task 3에서 토큰 조합 대비를 계산해 4.5:1 이상인지 확인한다.

---

### Task 1: 프로필에 환경과 태그 추가

**Files:**
- Modify: `desktop/src-tauri/src/profile.rs`, `desktop/src-tauri/src/commands.rs` (`save_profile`에서 `tidy()` 호출)

**Interfaces:**
- Produces:

```rust
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Environment { Prd, Stg, Dev }
// Profile 에 추가 (JSON: "environment": "prd"|"stg"|"dev"|null, "tags": [..])
#[serde(default)] pub environment: Option<Environment>,
#[serde(default)] pub tags: Vec<String>,
pub const MAX_TAG_LEN: usize = 32;
impl Profile { pub fn tidy(self) -> Profile }  // 태그 trim → 빈 값 제거 → 대소문자 무시 중복 제거(처음 것 유지)
```

- `validate` 추가 규칙: 태그가 `MAX_TAG_LEN`자(문자 수)를 넘으면 `"태그는 32자 이하여야 합니다"`로 거절한다.
- `save_profile`: `validate` 전에 `profile.tidy()`를 적용한다.

- [ ] **Step 1: 테스트 작성**
  - `loads_profile_without_environment_and_tags`: 1차 형식 JSON(두 키 없음)을 역직렬화하면 `environment == None`, `tags.is_empty()`
  - `environment_serializes_lowercase`: `"environment":"prd"`
  - `tidy_tags_trims_dedupes_and_drops_empty`: `[" shop ", "", "Shop", "정산", "  "]`이면 `["shop", "정산"]`
  - `validate_rejects_long_tag`: 33자는 거절, 32자는 통과
  - 기존 테스트의 `mysql()` 헬퍼에 두 필드 기본값을 넣는다.
- [ ] **Step 2: 실패 확인**: `cd desktop/src-tauri && cargo test --lib profile` → 컴파일 에러
- [ ] **Step 3: 구현** 후 `args.rs` 테스트 헬퍼도 새 필드에 맞춘다. 인자 생성은 바뀌지 않는다. 환경과 태그는 CLI로 넘기지 않는다.
- [ ] **Step 4: 통과 확인**: `cargo test --lib && cargo clippy --all-targets -- -D warnings`
- [ ] **Step 5: 커밋**: `feat(desktop): 프로필에 환경(prd/stg/dev)과 태그 추가`

### Task 2: 앱 이름과 아이콘

**Files:**
- Create: `desktop/src-tauri/icons/icon.svg` (원본)
- Modify: `desktop/src-tauri/icons/*` (생성물), `desktop/src-tauri/tauri.conf.json`, `desktop/ui/index.html`의 `<title>`, `README.md`의 데스크톱 절 이름

- [ ] **Step 1: `icon.svg`** (1024×1024 캔버스)
  - 그림 영역은 가운데 824×824다. macOS 규격 여백이고, 둥근 모서리 반경은 약 185다.
  - 배경은 `#1E3A5F` → `#0F2742` 세로 그라데이션이고, 1px 상당의 밝은 테두리(`#FFFFFF` 18%)를 둔다.
  - 안쪽 테이블 카드는 흰색 92%다.
    - 헤더 행: 강조색 `#22C55E` 띠
    - 데이터 행: 회색 줄 3개
    - 첫 열: 열쇠 모양의 노란 점 `#F59E0B`
  - 작은 크기(32px)에서도 격자가 읽히도록 선은 굵게 한다.
- [ ] **Step 2: 생성**: `cd desktop && npx tauri icon src-tauri/icons/icon.svg -o src-tauri/icons` → icns, ico, png 크기별 파일 생성. 모바일용 폴더(`android/`, `ios/`)가 생기면 지운다.
- [ ] **Step 3: 이름**
  - `tauri.conf.json`: `productName: "Table Definer"`, 창 `title: "Table Definer"`. `identifier`는 그대로 둔다.
  - `index.html`: `<title>Table Definer</title>`과 상단 앱 이름
  - README: 데스크톱 절 제목을 "데스크톱 앱 Table Definer (베타)"로 바꾼다.
- [ ] **Step 4: 확인**
  - `npm run tauri build -- --no-bundle` → 성공
  - `icon.png`를 열어 밝은 배경과 어두운 배경에서 각각 보이는지 확인한다(Playwright로 흰 배경·검은 배경 위에 그려 스크린샷).
- [ ] **Step 5: 커밋**: `feat(desktop): 앱 이름 Table Definer 와 테이블 아이콘`

### Task 3: 화면 재구성 (목록·저장 설정·팝업·테마)

**Files:**
- Rewrite: `desktop/ui/index.html`, `desktop/ui/styles.css`, `desktop/ui/app.js`

**Interfaces:**
- Consumes: Task 1의 `environment`, `tags` 필드, 기존 커맨드 4개(이름·인자 변경 없음)

- [ ] **Step 1: 구조 (`index.html`)**
  - `<header>`: 앱 이름 "Table Definer"
  - `<section id="list">`:
    - 제목, 개수
    - 보기 전환: `role="radiogroup"` 버튼 두 개 `환경별`·`전체`. 기본은 환경별이고 저장하지 않는다.
    - `+ 추가` 버튼
    - `<table>`: 열은 선택 / 이름 / 기종 / 엔드포인트 / PORT / 태그 / 편집이다. 그룹 보기에서는 환경마다 `<tbody>`를 하나씩 두고, 그룹 헤더 행에 다음을 넣는다.
      - 접기 버튼: `aria-expanded`
      - 그룹 체크박스: 일부만 선택되면 `indeterminate`
      - 환경 배지, 개수
  - `<section id="run-settings" class="box">`:
    - 저장 방식 라디오(Markdown/Excel/SQL)
    - strict
    - 저장 경로와 선택 버튼
    - 실행 버튼: "선택 N개 생성", "전체 생성"
  - `<dialog id="editor-dialog" aria-labelledby>`:
    - DB 탭(기존 그대로)
    - 환경 세그먼트: `role="radiogroup"`, `prd`/`stg`/`dev`/`없음`
    - 기존 필드
    - 태그 입력: 칩 목록과 입력칸. Enter나 쉼표로 추가하고, 빈 칸에서 Backspace를 누르면 마지막 칩을 지운다. 칩마다 `aria-label="태그 X 삭제"` 버튼을 단다.
    - 에러 요약
    - 버튼: 삭제(편집일 때만), 비밀번호 비우기(편집일 때만), 취소, 저장
  - `<dialog id="log-dialog" aria-labelledby>`: 제목, `role="status"` 요약("N/M 완료 · 실패 K" → 완료 시 "완료 — 성공 a, 실패 b"), 로그 본문, "닫기" 버튼
- [ ] **Step 2: 동작 (`app.js`)**
  - 열기: `editor.showModal()`, `logDialog.showModal()`
  - 바깥 클릭: `<dialog>`의 기본 동작이 닫지 않는 것이다. `closedby` 속성은 지정하지 않는다.
  - 편집 팝업 Esc(`cancel` 이벤트)와 취소 버튼: 폼 스냅샷과 현재 값을 비교한다. 다르면 `dialog.ask('저장하지 않은 변경이 있습니다. 닫을까요?')`로 확인한다. Esc의 경우 `preventDefault()`로 막은 뒤 확인한다.
  - 로그 팝업:
    - `cancel` 이벤트는 실행 중이면 `preventDefault()`한다.
    - `close` 이벤트가 실행 중에 일어나면 `showModal()`로 다시 연다. WebView가 cancel 방지를 무시하는 경우에 대비한 것이다.
    - 닫기 버튼은 실행 중이면 `disabled`, 끝나면 활성화한다. 자동으로 닫는 코드는 넣지 않는다.
  - 실행 순서: 선택된 id를 환경 순서(prd, stg, dev, 미지정)로 정렬하고, 같은 환경 안에서는 목록 순서를 유지한다. 함수는 `orderForRun(profiles, ids)`다.
  - 그룹 접기 상태: 화면 상태로만 둔다. 접힌 그룹의 체크 상태는 유지한다.
  - 기존 규칙(blur dirty 검증, PG면 skipDefiner false, 저장 후 비밀번호 칸 비움)을 유지한다.
- [ ] **Step 3: 스타일 (`styles.css`)**
  - `:root`는 다크 토큰이다. `@media (prefers-color-scheme: light)`에서 라이트 토큰으로 바꾼다. `color-scheme: light dark`
  - 환경 색 토큰은 다크와 라이트 각각 둔다.
    - prd: `#F87171` / `#B91C1C`
    - stg: `#FBBF24` / `#B45309`
    - dev: `#4ADE80` / `#15803D`
  - 배지는 배경 tint와 같은 계열 글자색을 쓴다.
  - 목록 표 행 높이는 40px 이상이다. 엔드포인트와 PORT는 mono 글꼴이다. 넘치는 이름은 ellipsis로 자르고 `title`로 전체를 보여준다.
  - `dialog::backdrop`은 반투명 배경이다. 팝업 폭은 `min(720px, 92vw)`이고, 로그 팝업 높이는 `min(640px, 86vh)`다.
- [ ] **Step 4: 브라우저 확인** (Tauri API 목업, 1차와 같은 방식). 아래 항목을 모두 확인한다.
  - 다크·라이트 각각 1200·960 폭 스크린샷 (`page.emulateMedia({ colorScheme })`)
  - 그룹 순서가 prd → stg → dev → 미지정인지, 환경이 없는 프로필이 미지정에 들어가는지
  - 그룹 체크박스로 그룹 전체를 선택·해제할 수 있는지, 일부만 선택되면 indeterminate인지
  - 실행 순서: dev, prd 순으로 체크해도 `run_batch` 호출 인자가 prd 먼저인지
  - 편집 팝업
    - 바깥(backdrop) 클릭으로 닫히지 않는지
    - 변경 후 Esc를 누르면 확인 창이 뜨고, 취소하면 그대로 남는지
    - 변경이 없으면 Esc로 바로 닫히는지
  - 로그 팝업
    - 실행 중 Esc와 바깥 클릭으로 닫히지 않는지, 닫기 버튼이 비활성인지
    - 완료 후에도 열려 있는지, 닫기를 눌러야 닫히는지
  - 태그 칩: 추가, 삭제, 중복 무시가 되는지, 저장 호출 인자에 `tags`가 들어가는지
  - 대비: 토큰 조합의 WCAG 대비를 계산해 모두 4.5:1 이상인지 확인한다. 조합은 foreground/background, muted-foreground/card, warning/background, 환경 배지 글자/배지 배경, on-accent/accent이고 다크·라이트 각각이다.
- [ ] **Step 5: 실제 앱 실행 확인**: `npm run tauri dev`로 창이 뜨고 목록이 나오는지 확인한다(로그에 에러 없음).
- [ ] **Step 6: 커밋**: `feat(desktop): 환경별 목록·저장 설정 박스·편집/로그 팝업·라이트 테마`

### Task 4: 문서

**Files:** `README.md` (데스크톱 절)

- [ ] 데스크톱 절에 다음을 반영한다.
  - 환경과 태그
  - 환경별 보기
  - 팝업 동작(바깥 클릭으로 닫히지 않음, 로그는 수동으로 닫기)
  - OS 테마 따라가기
  - 실행 순서(prd → stg → dev → 미지정)
- [ ] 커밋: `docs: Table Definer 화면·환경 기능 문서화`
