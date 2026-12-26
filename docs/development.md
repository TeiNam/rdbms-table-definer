# Development

[← README](../README.md) · **English** · [한국어](development.ko.md)

## Build from Source

Prerequisite: Rust 1.100 or later (stable).

```bash
cargo build --release
# Result: target/release/td-export
```

## Test and Check

```bash
# Run tests (unit + integration + property-based)
cargo test --all-features

# Check formatting
cargo fmt --check

# Lint
cargo clippy --all-targets --all-features -- -D warnings

# Coverage (requires cargo-llvm-cov)
cargo llvm-cov --all-features

# Dependency security audit (requires cargo-audit: cargo install cargo-audit --locked)
cargo audit
```

## Pre-Push Checklist

Checking locally what CI blocks on reduces round trips. Before pushing, pass the following in order:

```bash
cargo fmt --check                                       # 1. Formatting
cargo clippy --all-targets --all-features -- -D warnings # 2. Lint (warnings are errors)
cargo test --all-features                               # 3. Full test suite
cargo audit                                             # 4. Security audit
```

- **When updating dependencies**: After `cargo update`, always run `cargo build` to confirm MSRV (1.100) compatibility. If a new version requires a newer Rust (for example, a transitive crate that requires edition 2024), the CI MSRV job breaks.
- **When changing the edition or MSRV**: Update the notation in `Cargo.toml`, the Rust matrix in the CI workflow, and the READMEs (`README.md`, `README.ko.md`, `README.ja.md`) together.
- **Cargo.lock version format**: Your local cargo may rewrite the lock as v4. The CI MSRV must be able to read that format (lock v4 requires Cargo 1.78+).

## MSRV

**Minimum Supported Rust Version**: 1.100 (Rust edition 2024, based on the latest stable)

## CI/CD

- **Pull requests**: `cargo fmt` / `clippy` / `test` on Rust 1.100 and stable, `cargo-llvm-cov` on stable (65% line coverage gate, excluding files that need a database connection), and `cargo audit`. When the desktop app or the CLI source changes, the app is also built and unit-tested on macOS, Windows, and Linux.
- **Release**: A push to `main` that changes code bumps the patch version and creates a `v*` tag. The tag starts `.github/workflows/release.yml`, which builds the CLI for 4 platforms (Linux, macOS ×2, Windows) and the desktop installers (macOS aarch64, Windows, Linux) and publishes a GitHub Release.
  - A push that changes only Markdown files, `docs/`, or `LICENSE` does not release.
  - Do not bump the version or create tags by hand. If a tag with the next number already exists, it is skipped (for example, with an orphan tag `v0.1.53`, the next release is `v0.1.54`).

## Run and Build the Desktop App

Prerequisites:

- Rust 1.100 or later (stable)
- Node.js 22 or later
- Linux only: the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) (webkit2gtk 4.1 and others) and a Secret Service implementation (gnome-keyring, KWallet, and so on)

```bash
cd desktop
npm ci
npm run tauri dev     # Run in development (release-builds the root CLI and copies it as a sidecar)
npm run tauri build   # Build the installers
```
