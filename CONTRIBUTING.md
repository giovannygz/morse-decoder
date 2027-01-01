# Contributing to Morse Decoder Studio

Thank you for your interest in contributing! This repository follows a **GitFlow** branching model with automated CI checks.

## Branching Model (GitFlow)

- `main`: production branch; automatically deployed to [GitHub Pages](https://giovannygz.github.io/morse-decoder/).
- `develop`: integration branch where all features and bug fixes land first.
- `feature/*` / `fix/*`: short-lived branches created from `develop`.
- `hotfix/*`: urgent fixes branched from `main` (merged back into both `main` and `develop`).

Both `main` and `develop` are protected — direct pushes and force pushes are disabled. Always open a **Pull Request** targeting **`develop`** (unless releasing `develop` → `main` or submitting a hotfix).

## Local Development & Verification

Before opening a Pull Request, run the same checks enforced by CI:

```powershell
# Format check
cargo fmt --all -- --check

# Clippy lints (native + WebAssembly)
cargo clippy --all-targets -- -D warnings
cargo clippy --target wasm32-unknown-unknown -- -D warnings

# Unit and integration tests
cargo test

# Release builds
cargo build --release
trunk build --release
```

## Code & License

- Keep web-only APIs and UI controls gated behind `#[cfg(target_arch = "wasm32")]`.
- Avoid adding external JS/CDN runtime dependencies to the WebAssembly bundle.
- By contributing, you agree that your contributions will be licensed under the **GNU General Public License v3.0 (`GPL-3.0-only`)**.
