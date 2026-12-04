# td-export 데스크톱 GUI (Tauri) 설계

## 의도

지금 td-export는 CLI 플래그와 대화형 프롬프트로만 쓸 수 있다. CLI는 그대로 두고, 같은 입력값을
폼에 채워 실행하는 데스크톱 앱을 Tauri로 추가한다. 자주 쓰는 DB 접속 정보를 목록으로 저장해 두고,
선택한 DB나 전체 DB의 정의서를 한 번에 생성할 수 있게 한다. CLI에서 보이던 진행 로그는 앱에서도
실시간으로 보여야 한다.

## 목표 / 비목표 / 실패 기준

- **목표**
  - CLI에 `--output-dir` 플래그와 `TD_EXPORT_PASSWORD` 환경변수를 추가한다. 둘 다 CLI만으로도 쓸 수 있다.
  - 앱은 접속 프로필을 저장·수정·삭제할 수 있다. 비밀번호는 OS 키체인에 저장한다.
  - 프로필 목록에서 체크한 항목이나 전체를 골라 한 번에 정의서를 생성한다. 실행 중에는 진행 로그를 보여준다.
- **비목표 (이번 범위에서 제외)**
  - 실행 취소 버튼
  - 결과 폴더 열기
  - 프로필 가져오기·내보내기
  - 데스크톱 앱 릴리즈 CI와 코드 서명
  - CLI 출력 형식 변경
  - 다크/라이트 전환 (다크 고정)
- **실패 기준**
  - 기존 CLI 동작(플래그, 프롬프트, 출력 바이트)이 바뀌는 경우
  - 비밀번호가 명령줄 인자, 로그, 에러 메시지, 프로필 JSON 파일에 남는 경우
  - 앱이 입력 대기 상태로 멈추는 경우
  - 일괄 실행에서 한 항목이 실패했을 때 나머지가 중단되는 경우

## 접근 방식 (검토한 것)

| 방식 | 내용 | 트레이드오프 |
|---|---|---|
| **A. 사이드카 (채택)** | 앱이 번들한 `td-export` 바이너리를 인자와 환경변수로 실행하고 stdout/stderr를 받아 표시한다 | 로직이 CLI 한 곳에만 있고 변경이 가장 작다. 대신 플랫폼별 바이너리를 번들해야 하고 진행 상황을 텍스트로만 받는다 |
| B. 라이브러리 직접 호출 | `run.rs`와 `WARNINGS`를 lib로 옮기고 앱이 직접 호출한다 | 번들이 단순하고 이벤트를 구조화할 수 있다. 대신 리팩터링 범위가 크다 (전역 경고 카운터, tracing 구독자) |

사용자가 A를 골랐다. CLI에 추가되는 기능이 자동화에도 쓸모 있다는 점이 근거다.

일괄 실행은 사이드카를 프로필마다 한 번씩 순차로 실행해서 구현한다. `WARNINGS` 같은 프로세스 전역 상태가
실행마다 새로 시작되므로 결과도 깨끗하게 분리된다.

**비밀번호 저장 방식** (사용자 선택: OS 키체인)

| 방식 | 판단 |
|---|---|
| **OS 키체인 (채택)** | macOS 키체인, Windows 자격 증명 관리자, Linux Secret Service에 저장하고 JSON에는 비밀번호를 두지 않는다. 전체 일괄 생성을 한 번에 끝낼 수 있다 |
| 매번 입력 | 프로필 N개를 일괄 생성하면 N번 입력해야 해서 일괄 기능의 의미가 줄어든다 |
| JSON에 함께 저장 | 디스크에 평문이나 약한 암호화로 남아서 탈락했다 |

## CLI 변경

### `--output-dir <DIR>`
- 출력 파일(xlsx/md/sql, cross-schema 파일 포함)을 이 디렉터리에 쓴다. 미지정이면 지금처럼 현재 디렉터리에 쓴다.
- 구현: Exporter가 상대 경로로 파일을 쓰므로, 설정을 확정한 뒤 `std::env::set_current_dir(dir)`로 작업 디렉터리를 바꾼다.
- `--ssl-ca`의 상대 경로는 원래 현재 디렉터리 기준으로 해석한다. 작업 디렉터리를 바꾸기 전에 `std::path::absolute`로 절대 경로로 만든다.
- 디렉터리가 없거나 디렉터리가 아니면 명확한 에러로 실패한다. 자동 생성은 하지 않는다 (builder 판단).

### `TD_EXPORT_PASSWORD` 환경변수
- 이 변수가 설정되어 있으면(빈 문자열 포함) 비밀번호 프롬프트를 건너뛰고 그 값을 쓴다. 설정되어 있지 않으면 지금처럼 에코 없이 프롬프트로 받는다.
- `--password` 같은 플래그는 만들지 않는다. 명령줄 인자는 `ps`와 셸 히스토리에 남기 때문이다.
- 값은 `Password` 래퍼로 감싼다. 기존 마스킹 규칙을 그대로 따른다.
- README의 "비밀번호는 프롬프트로만" 문구를 고친다.

## 데스크톱 앱

### 구조
- 위치: `desktop/` (`desktop/src-tauri`, `desktop/ui`)
- `desktop/src-tauri`는 독립 Cargo 프로젝트다 (자체 `[workspace]`). 루트 크레이트의 CI, MSRV, 릴리즈 워크플로에는 영향을 주지 않는다.
- **지원 OS (사용자 선택)**: macOS, Windows, Linux 셋 다 지원 대상이다.
  - 사이드카 준비 스크립트는 OS와 관계없이 도는 Node 스크립트(`desktop/scripts/prepare-sidecar.mjs`) 하나로 만든다.
    - `rustc -vV`로 호스트 triple을 구한다.
    - Windows에서는 `.exe`를 처리한다.
    - Tauri CLI는 npm devDependency `@tauri-apps/cli`로 쓴다 (`npm run tauri dev|build`). Node가 이미 필요하기 때문이다.
  - `keyring` 백엔드는 OS별로 켠다: macOS 키체인, Windows 자격 증명 관리자, Linux Secret Service. 4.x의 feature 이름은 docs.rs에서 확인한다.
  - 세 OS 빌드 검증용 GitHub Actions 워크플로(`.github/workflows/desktop.yml`)를 추가한다.
    - `desktop/**`나 `src/**`가 바뀔 때 macOS, Windows, Ubuntu에서 `tauri build --no-bundle`과 앱 Rust 테스트를 돌린다.
    - 릴리즈와 서명은 하지 않는다.
    - Ubuntu에는 Tauri가 요구하는 webkit2gtk 등의 시스템 패키지를 설치한다.
  - 실제 동작(키체인 저장, 일괄 실행)은 macOS에서 수동으로 확인한다. Windows와 Linux는 CI 빌드·테스트까지만 확인하고, 실행 확인은 사용자 몫으로 README에 적는다.
  - macOS의 서명하지 않은 개발 빌드는 다시 빌드할 때마다 키체인 허용 창이 다시 뜰 수 있다. 개발 중에만 생기는 현상으로 받아들인다.
- 의존성은 작성 시점의 최신 stable을 쓴다. 3.x는 알파라서 쓰지 않는다.
  - `tauri` 2.13, `tauri-plugin-shell` 2.6, `tauri-plugin-dialog` 2.9
  - `keyring` 4.2 (3.x와 API가 다를 수 있으니 docs.rs를 확인)
  - `serde`/`serde_json`
- 프런트엔드는 번들러 없는 정적 HTML/CSS/JS다. `withGlobalTauri`로 `window.__TAURI__`를 쓴다.

### 접속 프로필 저장
- 파일 위치: 앱 설정 디렉터리(`app_config_dir()`)의 `profiles.json`
- 프로필 필드:
  - `id`: UUID 또는 타임스탬프 기반
  - `name`: 표시 이름, 필수, 중복 불가
  - `dbType`, `endpoint`, `port`, `user`
  - `database`: PostgreSQL일 때
  - `targetDb`, `exceptTables`: 쉼표 문자열
  - `sslMode`, `sslCa`
  - `skipDefiner`
- 비밀번호는 `keyring`에 저장한다. 서비스는 `td-export`, 계정 키는 프로필 `id`다. 프로필을 삭제하면 키체인 항목도 함께 지운다.
- **비밀번호 상태 (내 판단)**: 새 프로필은 저장할 때 항상 키체인 항목을 만든다. 빈 값도 그대로 저장해서, 비밀번호 없는 로컬 DB도 실행할 수 있게 한다.
  - 편집할 때 비밀번호 칸을 비우면 "유지"로 처리한다.
  - "비밀번호 비우기" 버튼으로 빈 값을 명시적으로 저장할 수 있다.
  - 실행할 때 키체인 항목이 없으면(외부에서 지워진 경우) 그 프로필만 "비밀번호가 저장되어 있지 않음"으로 실패 처리하고 다음 프로필로 넘어간다.
  - 그래서 `save_profile`의 비밀번호 인자는 `Keep | Set(String)` 두 상태다. 빈 값으로 바꾸는 것은 `Set("")`이다.
- 목록 파일은 임시 파일에 쓴 뒤 rename한다. 저장 도중 앱이 죽어도 기존 목록이 깨지지 않는다.
- 파일이 깨져서 읽을 수 없으면 덮어쓰지 않는다. 에러를 보여주고 `profiles.json.bak`으로 백업을 남긴다.
- Tauri 커맨드: `list_profiles`, `save_profile(profile, password?)`, `delete_profile(id)`
  - `save_profile`에서 `password`가 `None`이면 기존 키체인 값을 유지한다. 수정할 때 비밀번호 칸을 비워 두면 바뀌지 않는다는 뜻이다.
  - 비밀번호는 프런트엔드로 돌려주지 않는다. 키체인 값은 실행할 때 Rust 쪽에서만 읽는다.

### 사이드카 실행
- 바이너리는 `externalBin: ["binaries/td-export"]`로 번들한다.
- 루트에서 `cargo build --release`로 만든 바이너리를 `desktop/src-tauri/binaries/td-export-<target-triple>`로 복사하는 스크립트를 둔다. 복사한 바이너리는 gitignore한다.
- 커맨드 `run_batch(profile_ids, output_format, output_dir, strict, on_event: Channel)`
  - 프로필 하나씩 순차로 사이드카를 실행한다.
  - **결과 폴더 (사용자 선택)**: 앱이 `<output_dir>/<프로필 이름>/`을 만들고(`create_dir_all`) 이 경로를 `--output-dir`로 넘긴다.
    - 같은 호스트를 가리키는 프로필끼리 결과 파일을 덮어쓰지 않게 하기 위해서다. CLI 파일명은 바꾸지 않는다.
    - 폴더 이름에서 파일 시스템에 쓸 수 없는 문자(`/ \ : * ? " < > |`, 제어 문자)는 `_`로 바꾼다.
    - 앞뒤 공백과 `.`은 지운다. `.`이나 `..` 같은 경로 조작은 금지한다.
  - 프로필마다 인자 배열을 만든다. 셸은 거치지 않는다.
  - 키체인에서 읽은 비밀번호를 `TD_EXPORT_PASSWORD`로, `NO_COLOR=1`을 환경변수로 넘긴다.
  - stdin은 닫는다.
  - 채널 이벤트: `started{id}`, `line{id, stream, text}`, `finished{id, exitCode}`, `batchDone{ok, failed}`
  - 한 프로필이 실패하거나 키체인 항목이 없어도 다음 프로필로 넘어간다.
  - 동시에 두 개의 일괄 실행은 허용하지 않는다. 실행 중 상태를 Rust 쪽에서 잡고 있다가 두 번째 요청은 에러로 거절한다.
- 프런트엔드에는 shell 권한을 주지 않는다. 임의의 명령 실행 경로를 만들지 않기 위해서다. 다이얼로그 권한(폴더·파일 선택)만 준다.

### 프로필 → CLI 매핑
| 항목 | CLI | 비고 |
|---|---|---|
| 출력 포맷 (실행 시 선택) | `--output` | 기본 markdown |
| DB 종류 | `--db-type` | |
| Endpoint / User | `--endpoint` / `--user` | 필수 |
| Port | `--port` | 비우면 DB 종류별 기본값(3306/5432)을 명시해 넘긴다 |
| Password | env `TD_EXPORT_PASSWORD` | 키체인 값. 빈 값도 그대로 넘긴다 |
| Database | `--database` | PostgreSQL일 때 필수 |
| 대상 스키마 / 제외 테이블 | `--target-db` / `--except-tables` | 비면 플래그를 생략한다 (아래 참고) |
| SSL 모드 / CA 파일 | `--ssl-mode` / `--ssl-ca` | CA 파일은 verify-ca·verify-full일 때만 |
| skip-definer | `--skip-definer` | 프로필별 |
| strict (실행 시 선택) | `--strict` | 일괄 실행 전체에 적용 |
| 저장 폴더 (실행 시 선택) | `--output-dir` | 필수. 기본값은 다운로드 폴더 |

**비어 있는 대상 스키마와 제외 테이블**: 플래그를 생략하면 CLI가 프롬프트로 묻는다. stdin이 닫혀 있어서
빈 줄을 읽게 되고, 기본값(전체/없음)으로 진행한다. 기존 `parse_comma_separated("")` 동작과 같다. 구현할 때
이 경로를 테스트로 꼭 확인한다. 확인이 안 되면 CLI가 빈 문자열 플래그를 "전체"로 받도록 하는 식으로 바꾼다.
이미 `filter(|v| !v.is_empty())` 뒤에 프롬프트로 가는 구조라서 builder 판단이 필요하다.

## UI 디자인 (ui-ux-pro-max 결과 기반)

`ui-ux-pro-max --design-system "developer tool database desktop utility"` 결과에서 스타일, 색, 타이포그래피만
가져온다. 함께 나온 "FAQ 랜딩" 패턴과 스크롤 GSAP 모션은 데스크톱 단일 화면 도구에 맞지 않아서 버렸다.

### 스타일
- Minimalism & Swiss Style, 다크 기본(도구 성격상 다크를 기본으로 권장)
- 그리드 기반이고 장식은 없다
- 밀도는 중간 이상(8–32px 간격 스케일)

### 색 토큰 (CSS 변수로만 사용, 컴포넌트에 hex 직접 사용 금지)
| 역할 | 값 |
|---|---|
| `--color-background` | `#0F172A` |
| `--color-card` | `#1B2336` |
| `--color-muted` | `#272F42` |
| `--color-foreground` | `#F8FAFC` |
| `--color-muted-foreground` | `#94A3B8` |
| `--color-border` | `#475569` |
| `--color-primary` / `--color-secondary` | `#1E293B` / `#334155` |
| `--color-accent` (실행·성공) / `--color-on-accent` | `#22C55E` / `#0F172A` |
| `--color-destructive` (실패·삭제) | `#EF4444` |
| `--color-ring` (포커스) | `#FFFFFF` |
| 경고(WARN 로그) | `#F59E0B` (팔레트에 없어서 추가, builder 판단) |

### 타이포그래피
- 본문 IBM Plex Sans 16px/1.5
- 헤딩·로그·코드성 값(엔드포인트, 패턴)은 JetBrains Mono
- **폰트 파일은 앱에 번들한다** (OFL 라이선스 woff2). Google Fonts CDN을 쓰지 않는 이유는 오프라인 환경에서 깨지지 않게 하고, CSP를 `self`로 유지하기 위해서다.

### 레이아웃
```
┌ td-export ──────────────────────────────────────────────────────┐
│ 접속 목록                 [+ 추가] │ 프로필 편집                 │
│ ☑ 전체 선택 (3)                    │ [MySQL] PostgreSQL  ← 탭    │
│ ┌───────────────────────────────┐  │ 이름     [prod-mysql      ] │
│ │☑ prod-mysql  MySQL  db1:3306  │  │ Endpoint [db1      ] Port[ ]│
│ │☐ stg-pg      PG     db2/app   │  │ User [admin] Password [••••]│
│ │☑ local       MySQL  127.0.0.1 │  │ 대상 스키마 [         ]     │
│ └───────────────────────────────┘  │ 제외 테이블 [tmp_%    ]     │
│                                    │ SSL [prefer▾] CA [선택…]    │
│ 출력 (•)MD ( )Excel ( )SQL         │ □ skip-definer              │
│ 저장 폴더 [~/Downloads] [선택…]    │      [삭제]        [저장]   │
│ □ strict                           │                             │
│ [ 선택 2개 생성 ]  [ 전체 생성 ]   │                             │
├ 실행 로그 ──────────────── 2/3 완료 · 실패 0 ───────────────────┤
│ ▶ prod-mysql                                                    │
│ INFO DB Connect Success                                         │
│ WARN public.big_tbl slow extract: 1.32s                         │
│ ✓ prod-mysql 완료 (exit 0)                                      │
│ ▶ local …                                                       │
└─────────────────────────────────────────────────────────────────┘
```
- 화면 하나를 좌·우·하 세 영역으로 나눈다.
  - 왼쪽: 목록과 실행 설정
  - 오른쪽: 선택한 프로필 편집
  - 아래: 로그
- **DB 종류는 편집 패널 위의 탭(MySQL | PostgreSQL)으로 고른다** (사용자 요청). 탭마다 입력 폼을 나눈다.
  - PostgreSQL 탭: Database 칸을 보이고, 대상 목록 라벨을 "대상 스키마"로 쓴다.
  - MySQL 탭: skip-definer를 보이고(MySQL 전용), 대상 목록 라벨을 "대상 DB"로 쓴다.
  - 포트 기본값 표시도 탭에 따라 바뀐다.
  - 탭은 WAI-ARIA tabs 패턴을 따른다. 좌우 화살표·Home·End로 이동하며 바로 선택된다.
- 목록 행을 클릭하면 오른쪽에서 편집하고, 체크박스는 일괄 실행 대상을 고른다. 두 동작을 분리한 이유는 편집하려다 실행 대상이 바뀌는 사고를 막기 위해서다.
- 최소 창 크기는 960×640이다. 그보다 좁아지면 편집 패널을 목록 아래로 내린다.

### 상호작용·접근성 규칙 (ui-ux-pro-max UX 가이드라인 반영)
- **폼 검증**: 각 필드에 보이는 `<label>`을 둔다 (placeholder로 라벨을 대신하지 않는다). 검증은 blur 시점에 한다. 에러는 필드 바로 아래에 `aria-describedby`로 연결한다. 저장에 실패하면 폼 위에 에러 요약(`role="alert"`)을 띄우고 포커스를 거기로 옮긴다.
- **일괄 선택**: 전체 선택 체크박스와 행별 체크박스를 둔다. 실행 버튼 라벨에 선택 개수를 표시한다("선택 2개 생성"). 선택이 0개이면 버튼을 비활성화한다.
- **진행 표시**: 로그 헤더에 "N/M 완료 · 실패 K"를 표시한다. 이 요약 하나만 `role="status" aria-atomic="true"`로 알린다. 로그 줄 자체는 live region이 아니다 (스크린리더가 폭주하지 않게).
- **로그**: 프로필별 구분선을 넣는다. WARN/ERROR는 색과 함께 텍스트 접두어로도 구분한다 (색에만 의존하지 않음). 사용자가 위로 스크롤하면 자동 스크롤을 멈춘다.
- **실행 중 상태**: 실행 버튼과 프로필 저장·삭제를 비활성화하고, 버튼에 진행 중 표시를 한다.
- **삭제**: 확인 다이얼로그를 띄운다. 키체인 항목도 함께 지워진다는 점을 문구에 넣는다.
- **기본 품질**:
  - 대비 4.5:1 이상
  - 포커스 링을 제거하지 않는다 (`--color-ring`)
  - 모든 동작을 키보드로 할 수 있다
  - 아이콘은 SVG(Lucide)만 쓰고 이모지는 쓰지 않는다
  - 아이콘만 있는 버튼에는 `aria-label`을 단다
  - hover 전환은 150–250ms
  - `prefers-reduced-motion`을 존중한다
  - 클릭 가능한 요소는 `cursor: pointer`, 최소 32px 높이

## 검증
- CLI 단위/통합 테스트
  - `TD_EXPORT_PASSWORD` 유무에 따라 프롬프트를 생략하는지
  - `--output-dir`가 없는 경로이면 에러로 끝나는지
  - `--output-dir` 사용 시 `--ssl-ca` 상대 경로를 유지하는지
  - stdin이 닫혀 있을 때 비어 있는 대상 스키마와 제외 테이블이 기본값으로 진행되는지
- 앱 Rust 쪽 단위 테스트
  - 프로필 → 인자 배열 변환: 비밀번호가 인자에 없는지, PostgreSQL 전용 필드, 기본 포트
  - `profiles.json` 원자적 저장과 깨진 파일 처리
  - 비밀번호가 JSON에 직렬화되지 않는지
- 앱 Rust 쪽 단위 테스트 추가: 프로필 이름 → 폴더 이름 정리(경로 조작 차단)
- 수동 확인 (macOS): 로컬 MySQL과 PostgreSQL 프로필 2개 이상을 일괄 실행한다. 하나는 일부러 잘못된 비밀번호로 둔다. 실패가 격리되는지, 로그와 요약, 파일 생성을 확인한다.

## builder에게 맡기는 것
- CLI 프롬프트 문구가 stdout에 줄바꿈 없이 찍혀서, 로그 첫 줄 앞에 붙어 보일 수 있다 (대상 스키마·제외 테이블을 비운 경우). 앱에서 이를 정리하는 방법
- 바이너리 복사 스크립트의 형태(셸 스크립트 또는 `beforeBuildCommand`)
- 앱 아이콘(Tauri 기본 아이콘으로 시작)
- 프로필 `id` 생성 방식
- 세부 간격과 컴포넌트 모양 (위 토큰과 규칙 안에서)

---

## 2차 변경 (2026-12-04, 사용자 요청): 앱 이름·아이콘·환경·화면 재구성

### 결정 사항 (사용자 답변)
- **앱 이름**: 창 제목과 설치 이름은 **Table Definer**로 바꾼다. CLI 이름 `td-export`와 앱 식별자 `dev.teinam.td-export`는 그대로 둔다. 식별자를 바꾸면 설정 폴더가 바뀌어 저장된 프로필을 잃는다.
- **앱 아이콘**: DB 테이블 모양의 아이콘이다. 둥근 사각형 안에 강조색 헤더 행, 데이터 행, 첫 열의 키 표시를 넣는다. 배경은 중간 톤 남색에 은은한 테두리를 둬서 밝은 Dock과 어두운 Dock 모두에서 보이게 한다. OS별 모드 아이콘은 Tauri 번들이 지원하지 않아 디자인 하나로 만든다.
- **테마**: OS 설정(`prefers-color-scheme`)을 자동으로 따른다. 앱 안에 전환 버튼은 없다.
- **환경**: `prd` / `stg` / `dev` 중 하나를 고르고, 선택하지 않아도 된다. 태그와는 별도 필드다. 기존 프로필처럼 값이 없으면 "미지정"이다. 색은 prd 빨강, stg 주황, dev 초록이다.
- **태그**: 여러 개를 자유롭게 입력한다(shop, 정산 등). 추천 태그는 없다.
- **목록**: 상단에 한 줄짜리 표로 보여준다. 열은 선택, 이름(=DB명, PostgreSQL이면 database를 작게 붙임), 기종, 엔드포인트, PORT, 태그, 편집이다.
  - 보기 전환 `[환경별 | 전체]`를 둔다. 앱을 켤 때마다 **환경별**로 시작한다.
  - 환경별 보기는 prd → stg → dev → 미지정 순이다. 그룹 헤더에 그룹 선택 체크박스, 개수, 접기·펼치기가 있다.
  - 전체 보기는 그룹 없이 한 목록이고, 이름 옆에 환경 배지를 단다.
- **저장 설정 박스**: 목록 아래에 둔다. 저장 방식(출력 포맷), strict, 저장 경로, 실행 버튼이 들어간다.
- **실행 순서**: prd → stg → dev → 미지정 순이고, 같은 환경 안에서는 목록 순서를 따른다.

### 팝업
- **추가·편집 팝업**: 모달이다. 지금의 MySQL | PostgreSQL 탭 폼에 환경 선택과 태그 입력을 더하고, 삭제 버튼도 팝업 안에 둔다.
  - 바깥을 클릭해도 닫히지 않는다.
  - "취소"와 "저장"으로 닫는다. Esc는 "취소"와 같다.
  - 입력하던 내용이 있을 때 취소하거나 Esc를 누르면 닫기 전에 한 번 확인한다.
- **실행 로그 팝업**: 생성을 누를 때만 뜨는 모달이다.
  - 실행 중에는 닫기 버튼이 비활성이고 Esc로도 닫히지 않는다.
  - 끝나도 자동으로 닫히지 않는다. 결과 요약을 보여주고 사람이 "닫기"를 눌러야 닫힌다.
  - 로그 패널은 화면에서 없앤다.

### 라이트 테마 토큰 (다크는 기존 값 유지)

| 역할 | 라이트 |
|---|---|
| background | `#F8FAFC` |
| card | `#FFFFFF` |
| muted | `#F1F5F9` |
| foreground | `#0F172A` |
| muted-foreground | `#475569` |
| border | `#CBD5E1` |
| primary / secondary | `#E2E8F0` / `#E2E8F0` |
| accent / on-accent | `#16A34A` / `#FFFFFF` |
| destructive | `#DC2626` |
| warning | `#B45309` |
| ring | `#0F172A` |

글자색과 배경색 조합은 모두 대비 4.5:1 이상이어야 한다.

---

## 3차 변경 (2026-12-04, 사용자 요청): SSH 터널(bastion) 접속

### 의도
bastion(점프 서버) 뒤에 있는 DB도 프로필로 저장해 두고 정의서를 생성할 수 있게 한다. 터널을 쓰는 프로필은 앱이 실행 직전에 SSH 로컬 포워딩을 열고 끝나면 닫는다. 로컬 포트는 프로필마다 자동으로 따로 잡아서 세션끼리 겹치지 않게 한다. 자동 할당은 옵션이고, 고정 포트도 고를 수 있다.

### 결정 사항 (사용자 답변)
- **터널 방식**: 시스템 `ssh` 명령(OpenSSH)을 쓴다. macOS·Linux 기본 ssh, Windows 10 이상의 내장 OpenSSH다. SSH 라이브러리는 내장하지 않는다.
- **인증**: 세 가지를 모두 지원한다.
  - ① ssh-agent·`~/.ssh/config`: 별칭, IdentityFile, ProxyJump 포함
  - ② 키 파일 직접 지정
  - ③ SSH 비밀번호
  - 비밀번호와 키 암호(passphrase)는 `SSH_ASKPASS`로 넘긴다(아래 참고).
- **범위**: 앱이 여는 터널만 다룬다. 사용자가 직접 연 터널은 지금처럼 Endpoint `127.0.0.1`과 그 포트로 저장하면 된다.
- **호스트 키**: `StrictHostKeyChecking=accept-new`를 쓴다. 처음 보는 서버는 자동으로 신뢰해 known_hosts에 추가하고, 이후 키가 바뀌면 거부한다. 사용자가 1번을 골랐다.

### 프로필 필드 (Rust `Profile.ssh: Option<SshTunnel>`, serde default None — 기존 파일 호환)

| 필드 | 값 |
|---|---|
| `host` | bastion 호스트 또는 `~/.ssh/config` 별칭 (필수) |
| `port` | SSH 포트, 기본 22 (`Option<u16>`) |
| `user` | SSH 사용자. 비우면 ssh 기본값이나 config를 따른다 (`Option<String>`) |
| `auth` | `agent` \| `keyFile` \| `password` |
| `keyFile` | `auth=keyFile`일 때 필수 (경로) |
| `localPort` | `None`이면 자동 할당, `Some(n)`이면 고정 |

- SSH 비밀번호와 키 암호는 키체인에 저장한다. 서비스는 `td-export`, 계정은 `<프로필 id>:ssh`다. DB 비밀번호와 같은 `Keep | Set` 규칙을 따르고, 프로필을 삭제하면 함께 지운다. 키체인을 먼저 지우는 순서도 같다.
- 터널을 쓰면 프로필의 Endpoint·Port는 **bastion에서 보이는 DB 주소**로 해석한다.

### 실행 흐름 (프로필 하나)
1. **로컬 포트**
   - 자동: `127.0.0.1:0`에 bind해서 OS가 준 포트를 받고 바로 닫는다.
   - 고정: 그 값을 쓴다.
2. **ssh 실행**:
   ```
   ssh -N -T -o ExitOnForwardFailure=yes -o StrictHostKeyChecking=accept-new
       -o ServerAliveInterval=30 -o ConnectTimeout=15
       -L 127.0.0.1:<로컬포트>:<DB Endpoint>:<DB Port>
       [-p <SSH포트>] [-l <user>] [-i <keyFile> -o IdentitiesOnly=yes] <host>
   ```
   - 포워딩은 항상 `127.0.0.1`에만 bind한다. 다른 기기에 노출하지 않는다(보안 가이드).
   - 인자 배열로 실행하고 셸은 거치지 않는다. 비밀번호는 인자에 넣지 않는다.
   - `auth=password`이면 `-o PreferredAuthentications=password,keyboard-interactive`를 붙인다.
3. **준비 확인**: `127.0.0.1:<로컬포트>`로 TCP 연결이 되면 준비된 것이다. 최대 20초 기다리고, 그 전에 ssh가 끝나면 실패다.
4. **자동 포트 재시도**: 포트가 이미 쓰여 ssh가 포워딩에 실패하면 새 포트로 최대 3번 다시 시도한다. 고정 포트는 재시도하지 않는다.
5. **CLI 실행**: `--endpoint 127.0.0.1 --port <로컬포트> --source-label <라벨>`을 넘긴다. 나머지 인자는 기존과 같다.
6. **종료**: CLI가 끝나면 성공이든 실패든 ssh를 종료한다(kill). 앱 쪽에서 실행이 취소돼도 kill_on_drop으로 종료한다.
7. **로그**: ssh의 stderr 줄을 로그 팝업에 `[ssh] ...`로 보여준다.

### 비밀번호·키 암호 전달 (SSH_ASKPASS)
- ssh 환경변수에 다음을 넣는다.
  - `SSH_ASKPASS=<앱 실행 파일>`
  - `SSH_ASKPASS_REQUIRE=force`
  - `DISPLAY` (없으면 `:0`. 구버전 호환)
  - `TD_DEFINER_ASKPASS=1`
  - `TD_DEFINER_SSH_SECRET=<키체인 값>`
- 앱 실행 파일은 `TD_DEFINER_ASKPASS=1`일 때 창을 띄우지 않는다. `TD_DEFINER_SSH_SECRET`을 표준 출력으로 내보내고 바로 끝난다. main 맨 앞에서 분기한다.
- 비밀번호 값은 DB 비밀번호처럼 자식 프로세스 환경변수로만 전달한다. 같은 사용자 권한에서만 보이고, 1차에서 받아들인 수준과 같다.
- ssh는 askpass를 비밀번호, 키 암호, 호스트 키 확인(yes/no)에도 쓴다. 호스트 키 확인은 `accept-new` 때문에 묻지 않는다. 키가 바뀐 경우에는 ssh가 거부하고 끝난다.
- `auth=agent`이면 askpass를 쓰지 않는다. 대신 `-o BatchMode=yes`로 대화형 질문을 막고, 필요한 정보가 없으면 바로 실패하게 한다.

### CLI 변경: `--source-label <TEXT>`
- 출력 파일 이름의 `{endpoint}` 부분(`source_label`)을 이 값으로 바꾼다. 파일 이름 정리 규칙(금지 문자, 장치 이름, 길이)은 그대로 적용한다. 파일 내용에는 엔드포인트가 들어가지 않으므로 이름만 바뀐다.
- 앱은 터널을 쓸 때 직접 접속했을 때와 같은 라벨을 넘긴다. 형식은 `<DB Endpoint>[_<DB Port>(기본 포트가 아니면)][@<database>]`이고, 결과 파일 이름이 실행할 때마다 바뀌지 않게 하려는 것이다.
- 미지정 시 지금과 같다.

### 화면
- 편집 팝업에 **"SSH 터널 사용"** 체크박스를 둔다. 켜면 SSH 칸이 펼쳐진다.
  - 호스트, 포트, 사용자
  - 인증 방식 세그먼트: agent·config / 키 파일 / 비밀번호
  - 키 파일 선택: 키 파일 방식일 때만
  - SSH 비밀번호 또는 키 암호: 키 파일·비밀번호 방식일 때만. 편집할 때 비워 두면 유지한다.
  - 로컬 포트: 자동 / 고정 [숫자]
  - 안내 문구: "터널을 쓰면 Endpoint·Port는 bastion에서 보이는 DB 주소입니다"
- 목록 행에는 터널을 쓰는 프로필 엔드포인트 앞에 `SSH` 배지를 달고, 엔드포인트 칸 title에 `via <bastion>`을 표시한다.

### 검증 기준
- 단위 테스트
  - ssh 인자 생성: 인증 방식별 옵션, 127.0.0.1 bind, 비밀번호가 인자에 없음
  - `--source-label` 라벨 계산
  - 기존 JSON 호환(ssh 키 없음)
  - 자동 포트 할당이 연속 호출에서도 0이 아닌 포트를 주는지
  - askpass 분기
- 통합 확인: Docker로 sshd 컨테이너(비밀번호와 키 인증)를 띄우고, 그 뒤의 MySQL에 앱과 같은 방식으로 터널을 열어 CLI 실행에 성공하는지 확인한다. 두 프로필을 연달아 실행해 포트가 겹치지 않는지도 본다.
- 확인 범위는 macOS다. Windows 내장 OpenSSH의 SSH_ASKPASS 동작은 확인하지 못한다고 README에 적는다.

### 비목표
- 다단계 점프를 화면에서 따로 설정하는 것 (`~/.ssh/config`의 ProxyJump로 처리)
- 사용자가 직접 연 터널의 수명 관리
- SSH 키 생성·등록

### 추가 결정 (리뷰어 확인 후)
- **터널 + verify-full (사용자 결정)**: 터널을 켜면 SSL 모드 `verify-full`을 고를 수 없게 하고 저장 검증에서도 거절한다. 이유는 CLI가 127.0.0.1로 접속해서 인증서 호스트 이름이 항상 맞지 않기 때문이다. `verify-ca`(CA 서명만 검증)는 허용한다. 안내 문구: "SSH 터널에서는 호스트 이름 검증(verify-full)을 쓸 수 없습니다. verify-ca를 쓰세요."
- **SSH 비밀값 규칙 (내 판단)**
  - 키체인 항목 `<id>:ssh`는 선택이다.
  - `keyFile` 방식에서 항목이 없거나 비어 있으면 암호 없는 키로 보고 askpass 없이 `BatchMode=yes`로 실행한다. 암호가 필요한 키였다면 ssh가 바로 실패하고 로그에 이유가 남는다.
  - `password` 방식에서 항목이 없으면 그 프로필만 "SSH 비밀번호가 저장되어 있지 않습니다"로 실패 처리하고 다음 프로필로 넘어간다.
  - 터널을 끄거나 인증을 `agent`로 바꿔 저장하면 남은 `<id>:ssh` 항목을 지운다.
  - `save_profile`은 `sshPassword: PasswordUpdate`(Keep | Set) 인자를 하나 더 받는다.
- **고정 포트 사전 검사 (내 판단)**: ssh를 띄우기 전에 그 포트에 bind해 본다. 이미 쓰이고 있으면 "로컬 포트 N 이 사용 중입니다"로 실패 처리한다. 다른 프로세스가 그 포트를 잡고 있으면 준비 확인 접속이 엉뚱한 서비스에 붙을 수 있어서다.
- **인자 안전 (내 판단)**
  - SSH `host`·`user`가 `-`로 시작하면 저장 검증에서 거절한다. ssh 옵션으로 해석되는 것을 막기 위해서다.
  - `host` 앞에는 `--`를 넣지 않는다. ssh는 `--` 뒤의 인자를 원격 명령으로 보기 때문이다.
  - DB Endpoint가 IPv6이면 `-L`에서 대괄호로 감싼다.
- **사용 중 포트 사전 조사 (사용자 요청)**: 포트를 할당하기 전에 그 포트를 이미 쓰는지 확인한다.
  - `127.0.0.1`·`0.0.0.0`·`::1`·`::` 네 곳에 모두 bind할 수 있어야 하고, `127.0.0.1`·`::1`로 접속했을 때 응답이 없어야 쓸 수 있는 포트로 본다. macOS는 `0.0.0.0`이나 `::1`에서 쓰는 포트도 `127.0.0.1` bind가 성공하기 때문이다.
  - 자동 할당은 OS가 준 후보 중 이 검사를 통과하고, 다른 프로필의 고정 로컬 포트가 아닌 첫 포트를 쓴다. 후보는 최대 32개까지 본다.
  - 고정 포트도 같은 검사를 한다.
- **포트 충돌 판별 (내 판단)**: ssh stderr에 `Address already in use` 또는 `cannot listen to port`가 있으면 포트 충돌로 보고 자동 포트를 다시 시도한다.

---

## 4차 변경 (2026-12-04, 사용자 요청): 메뉴·About·설정(언어·업데이트 확인)

### 결정 사항 (사용자 답변·승인)
- **메뉴**: 직접 구성한다.
  - macOS 앱 메뉴: `Table Definer 정보 / 설정… ⌘, / 서비스 / 가리기 / 기타 가리기 / 모두 보기 / 종료`
  - macOS `편집` 메뉴: 실행 취소·다시 실행·잘라내기·복사·붙여넣기·전체 선택. 입력칸 단축키용이다.
  - macOS `윈도우` 메뉴: 최소화·확대
  - Windows·Linux: `파일 > 설정… / 종료`, `도움말 > Table Definer 정보`
  - 메뉴 문구는 선택한 언어를 따르고, 언어를 바꾸면 메뉴를 다시 만든다.
- **About**: 앱 아이콘, 이름 `Table Definer`, 버전, 그 아래 저장소 주소 `https://github.com/TeiNam/table-define-exporter`, 저작권 `© 2026 teinam · MIT`를 보여준다.
  - macOS는 표준 About 창의 credits에 저장소 주소를, copyright에 저작권을 넣는다. Linux는 website, Windows는 Tauri 기본 About 대화상자를 쓴다.
- **버전**: 앱 버전을 CLI 버전과 같은 번호로 맞춘다. 지금은 0.1.52다.
  - `tauri.conf.json`의 version을 지우고 `desktop/src-tauri/Cargo.toml` 버전을 따르게 한다.
  - 릴리즈 CI의 bump 단계가 루트와 데스크톱의 Cargo.toml 버전을 함께 올린다.
- **설정 창**: 메뉴의 "설정…" 또는 ⌘,로 여는 모달이다. 바깥 클릭으로 닫히지 않는다.
  - **언어**: 한국어 / English. 처음 실행할 때는 OS 언어를 따른다(`navigator.language`가 `ko`로 시작하면 한국어, 아니면 English). 바꾸면 화면, 메뉴, 앱 오류 문구가 바로 바뀐다. CLI가 찍는 로그 줄은 번역하지 않는다.
  - **업데이트 확인**: 현재 버전을 표시하고, `[업데이트 확인]` 버튼과 `☑ 시작할 때 자동 확인`(기본 켜짐)을 둔다.
    - GitHub의 최신 릴리즈(`/repos/TeiNam/table-define-exporter/releases/latest`)의 `tag_name`과 앱 버전을 semver로 비교한다.
    - 새 버전이 있으면 "새 버전 vX 가 있습니다"와 `[다운로드 페이지 열기]`를 보여준다. 누르면 릴리즈 `html_url`을 기본 브라우저로 연다.
    - 자동 확인이 켜져 있으면 시작할 때 한 번 확인하고, 새 버전이 있을 때만 상단 헤더에 "새 버전 vX" 링크를 띄운다. 오류가 나도 조용히 무시한다.
  - **저장**: 앱 설정 폴더의 `settings.json`에 `{ language, checkUpdatesOnStartup }`를 원자적으로 저장한다(profiles.json과 같은 방식).
- **네트워크·보안**
  - 바깥으로 나가는 요청은 GitHub API 하나다.
  - User-Agent는 일반 이름 `table-definer`이고 개인 정보는 보내지 않는다.
  - 요청은 Rust 쪽에서 한다. CSP는 바꾸지 않는다.
  - 브라우저로 여는 주소는 Rust 커맨드에서 `https://github.com/TeiNam/table-define-exporter/`로 시작하는지 확인한 뒤에만 연다. 프런트엔드에 opener 권한은 주지 않는다.
- **알려진 제약**: 지금 릴리즈에는 CLI 압축 파일만 올라간다. 데스크톱 설치 파일을 올리는 CI는 이번 범위가 아니다.

---

## 5차 변경 (2026-12-04, 사용자 요청): SSH 접속 목록(공유 bastion)

### 결정 사항 (사용자 답변)
- **목적**: 여러 DB 프로필이 같은 bastion을 쓰는 경우가 많다. SSH 접속 정보를 따로 목록으로 저장해 두고, DB 프로필에서는 직접 입력하거나 저장된 것을 골라 쓴다. 직접 입력하는 방식은 그대로 남긴다.
- **불러오기 = 연결(참조)**: 프로필은 저장된 SSH 접속의 id를 가리킨다.
  - bastion 주소·포트·사용자·인증·키 파일·비밀번호를 한 곳에서 바꾸면, 그 접속을 쓰는 모든 프로필에 바로 반영된다.
  - SSH 비밀번호·키 암호는 키체인에 접속마다 한 번만 저장한다. 계정은 `ssh-conn:<접속 id>`이다.
  - 로컬 포트(자동/고정)는 프로필마다 따로 정한다. 같은 bastion을 쓰는 프로필끼리 포트가 겹치지 않게 하기 위해서다.
  - 프로필이 쓰고 있는 SSH 접속은 삭제할 수 없다. 쓰는 프로필 이름을 보여주고 거절한다.
- **관리 위치**: 메뉴바 "SSH 접속 관리…"에서 연다.
  - 팝업에서 목록 추가·편집·삭제를 한다. 목록 열은 이름 · 호스트 · 포트 · 사용자 · 인증 · 사용 중인 프로필 수다.
  - 바깥 클릭으로 닫히지 않는다.
  - 프로필 편집 팝업의 SSH 영역에는 `직접 입력 | 저장된 접속` 선택을 둔다. 직접 입력 상태에서는 "새 SSH 접속으로 저장" 버튼으로 입력한 값을 목록에 올릴 수 있다. 올린 뒤에는 그 접속을 가리키도록 바뀐다.

### 데이터
- `ssh_connections.json` (앱 설정 폴더)
  - 형식: `[{ id, name, host, port, user, auth, keyFile }]`
  - 원자적으로 저장하고, 깨진 파일은 백업하고 덮어쓰지 않는다(profiles.json과 같은 방식).
  - 이름은 필수이고, 대소문자를 무시하고 중복을 금지한다. 검증 규칙은 기존 `validate_ssh`와 같다(`-`로 시작하는 host·user 거절, keyFile이면 경로 필수).
- `Profile.ssh`는 다음 둘 중 하나다.
  - 직접 입력: 기존 `SshTunnel` 그대로. 기존 파일과 호환된다.
  - 연결: `{ connectionId, localPort }`
  - serde untagged 또는 별도 필드 `sshConnectionId: Option<String>` 중 구현이 단순한 쪽을 고른다(구현자 판단). 기존 profiles.json은 그대로 읽혀야 한다.
- **실행**: 프로필이 연결을 가리키면 실행할 때 `ssh_connections.json`에서 찾아 `SshTunnel`을 만든다. 로컬 포트는 프로필 값을 쓴다. 비밀값은 `ssh-conn:<id>` 키체인 항목이다.
  - 가리키는 접속이 없으면(지워졌거나 파일이 손상됨) 그 프로필만 "SSH 접속을 찾을 수 없습니다"로 실패한다.
- **목록 표시**: DB 목록의 SSH 배지 title은 `<endpoint> via <접속 이름>(<host>)`이다.
- 언어 설정(4차)의 번역 대상에 이 화면도 포함한다.

---

## 6차 변경 (2026-12-04, 사용자 요청·승인): 접속 테스트 버튼

- **CLI**
  - `--check-connection`을 추가한다. 설정을 확정한 뒤 접속하고, 스키마 목록을 조회해 `Connection OK: N schemas`를 INFO로 출력한 다음 종료 코드 0으로 끝낸다. 파일은 만들지 않는다. 실패하면 기존과 같이 ERROR와 종료 코드 1이다.
  - `--connect-timeout <SECS>`를 추가한다. 커넥션 풀 획득 시간 제한이며, 지정하지 않으면 지금처럼 sqlx 기본값(30초)을 쓴다.
- **앱**
  - 추가·편집 팝업 하단 왼쪽에 `[접속 테스트]` 버튼을 두고, 결과는 옆의 `role="status"` 영역에 보여준다.
  - 저장하지 않은 지금 폼 값을 그대로 쓴다. 커맨드는 `test_connection(profile, password, sshPassword)`이다.
  - **DB 비밀번호**: 칸에 입력한 값이 있으면 그 값을 쓴다. 비어 있으면 저장된 프로필은 키체인 값을, 새 프로필은 빈 값을 쓴다. "비밀번호 비우기"를 눌렀다면 빈 값이다.
  - **SSH**: 실행할 때와 같은 방식으로 터널을 연다(직접 입력 또는 저장된 접속).
    - 직접 입력: SSH 비밀번호 칸에 입력한 값이 있으면 그 값을, 없으면 저장된 `<id>:ssh` 값을 쓴다.
    - 저장된 접속: `ssh-conn:<id>` 값을 쓴다.
  - CLI 실행 인자는 build_args에 `--check-connection --connect-timeout 10`을 더하고, `--output-dir`는 OS 임시 폴더로 준다. 테스트가 끝나면 터널을 닫는다.
  - **결과**: 성공하면 "연결 성공 — 스키마 N개", 실패하면 CLI ERROR 줄이나 ssh 실패 이유의 마지막 줄을 보여준다. 테스트하는 동안 버튼은 비활성이고 라벨은 "테스트 중…"이다.
  - 비밀번호는 지금처럼 자식 프로세스 환경변수로만 넘긴다.
