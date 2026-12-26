# CLAUDE.md

`td-export` — MySQL/PostgreSQL 테이블 정의서를 Excel·Markdown·SQL 로 내보내는 Rust CLI. 소개·설치는 `README.md`, 플래그는 `docs/cli.md`, 출력 형식은 `docs/output-formats.md`.

문서를 고칠 때는 README 세 개(`README.md` 영어 기준, `README.ko.md`, `README.ja.md`)와 `docs/*.md`·`docs/*.ko.md` 짝을 같은 PR 에서 함께 고친다.

## 구조

- `src/db/` — 메타데이터 수집 (`mysql.rs`, `postgres/`, `connect.rs`, `row_helpers.rs`)
- `src/export/` — 출력 포맷 (`excel.rs`, `markdown.rs`, `sql.rs`)
- `src/model.rs` · `identifier.rs` · `secret.rs` · `concurrency.rs` · `run.rs` — 도메인 모델, 식별자 인용, 비밀번호 마스킹, 병렬 수집(`buffered(4)`, 순서 보존), 실행 흐름
- `tests/` — 통합·property 테스트(proptest). `*.proptest-regressions` 는 실패 시드 기록이므로 **커밋한다**

## 불변 제약

- **MSRV 1.100 / edition 2024.** 의존성을 올리면 MSRV 에서 빌드되는지 확인한다. MSRV·edition 을 바꿀 때는 `Cargo.toml`·`.gitea/workflows/ci.yml` 매트릭스·README 를 함께 고친다.
- **출력 바이트 호환.** 원본 Go 구현([sizzlei/TD-EXPORT](https://github.com/sizzlei/TD-EXPORT))과 출력이 바이트 단위로 같아야 한다. 의도된 차이는 `docs/output-formats.md`(와 `.ko.md`) "출력 호환성" 절에 적힌 것뿐이다 — 새 차이를 만들면 그 절에도 추가한다.
- **비밀번호는 CLI 플래그로 받지 않는다** (`rpassword` 프롬프트만 사용). 로그·에러 메시지에 남기지 않는다.
- **버전은 손으로 올리지 않는다.** `main` 에 push 되면 Gitea 의 `.gitea/workflows/release.yml` 이 patch 버전을 올리고(`chore(release): …` 커밋) 태그를 단다. 태그가 GitHub 로 미러링되면 `.github/workflows/release.yml` 이 바이너리를 만들고, 그 릴리즈를 Gitea 가 복사한다. **태그는 GitHub 에서 만들지 않는다** — 다음 미러 때 지워진다.

## 검증 (CI 와 동일 — 푸시 전에 통과시킨다)

```bash
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features
cargo llvm-cov --all-features --fail-under-lines 65   # stable 에서만 돌린다
cargo audit                                           # 무시할 항목은 .cargo/audit.toml 에 사유와 함께 적는다
```

## 하네스

전역 하네스(`rust` + `core`)를 그대로 쓴다. 로컬 `.claude/` 에 다시 설치하면 rules 가 두 번 로드되므로 설치하지 않는다.

- `/rust-review` — 변경분 리뷰(소유권·에러 처리·unsafe)
- `/rust-build` — 빌드·borrow checker 에러를 최소 diff 로 수정
- `/rust-test` — TDD 흐름과 커버리지 확인
- `/plan` → 구현 → `/rust-review` → `/checkpoint` 순서로 진행한다
