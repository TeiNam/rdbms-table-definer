# 개발

[← README](../README.ko.md) · [English](development.md) · **한국어**

## 소스에서 빌드

사전 요구사항: Rust 1.100 이상 (stable).

```bash
cargo build --release
# 결과: target/release/td-export
```

## 테스트와 검사

```bash
# 테스트 실행 (unit + integration + property-based)
cargo test --all-features

# 포맷 확인
cargo fmt --check

# 린트
cargo clippy --all-targets --all-features -- -D warnings

# 커버리지 (cargo-llvm-cov 필요)
cargo llvm-cov --all-features

# 의존성 보안 감사 (cargo-audit 필요: cargo install cargo-audit --locked)
cargo audit
```

## 푸시 전 체크리스트

CI가 막는 항목을 로컬에서 미리 검증하면 왕복을 줄일 수 있다. 푸시 전 다음을 순서대로 통과시킬 것:

```bash
cargo fmt --check                                       # 1. 포맷
cargo clippy --all-targets --all-features -- -D warnings # 2. 린트 (warning=에러)
cargo test --all-features                               # 3. 전체 테스트
cargo audit                                             # 4. 보안 감사
```

- **의존성 업데이트 시**: `cargo update` 후 반드시 `cargo build`로 MSRV(1.100) 호환을 확인한다. 새 버전이 더 높은 Rust를 요구하면(예: edition 2024를 요구하는 transitive crate) CI MSRV 잡이 깨진다.
- **edition/MSRV 변경 시**: `Cargo.toml`, CI 워크플로의 Rust 매트릭스, README 세 개(`README.md`, `README.ko.md`, `README.ja.md`)의 표기를 함께 갱신한다.
- **Cargo.lock 버전 포맷**: 로컬 cargo가 lock을 v4로 다시 쓸 수 있다. CI MSRV가 그 포맷을 읽을 수 있어야 한다(lock v4 → Cargo 1.78+).

## MSRV

**Minimum Supported Rust Version**: 1.100 (Rust edition 2024, 최신 stable 기준)

## CI/CD

- **Pull request**: Rust 1.100과 stable에서 `cargo fmt` / `clippy` / `test`, stable에서 `cargo-llvm-cov`(65% 라인 커버리지 게이트, DB 접속 필요 파일 제외), 그리고 `cargo audit`을 돌립니다. 데스크톱 앱이나 CLI 소스가 바뀌면 macOS·Windows·Linux에서 앱 빌드와 단위 테스트도 확인합니다.
- **Release**: 코드가 바뀐 push가 `main`에 들어오면 patch 버전을 올리고 `v*` 태그를 붙입니다. 태그가 `.github/workflows/release.yml`을 시작해 4개 플랫폼(Linux, macOS ×2, Windows) CLI와 데스크톱 설치 파일(macOS aarch64, Windows, Linux)을 빌드하고 GitHub Release를 만듭니다.
  - Markdown 파일·`docs/`·`LICENSE`만 바뀐 push는 릴리즈하지 않습니다.
  - 버전과 태그를 손으로 올리지 않습니다. 다음 번호의 태그가 이미 있으면 건너뜁니다(예: 고아 태그 `v0.1.53` → `v0.1.54`).

## 데스크톱 앱 실행·빌드

사전 요구사항:

- Rust 1.100 이상 (stable)
- Node.js 22 이상
- Linux만 해당: [Tauri 사전 요구 패키지](https://v2.tauri.app/start/prerequisites/)(webkit2gtk 4.1 등)와 Secret Service 구현(gnome-keyring, KWallet 등)

```bash
cd desktop
npm ci
npm run tauri dev     # 개발 실행 (루트 CLI 를 릴리즈 빌드해 사이드카로 복사)
npm run tauri build   # 설치 파일 생성
```
