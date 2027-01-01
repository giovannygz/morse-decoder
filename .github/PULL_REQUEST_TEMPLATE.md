## Summary

<!-- Describe what this PR changes and why. -->

## Target Branch (GitFlow)

- [ ] Targets `develop` (for `feature/*`, `fix/*`, docs, or dependency updates)
- [ ] Targets `main` (for `develop` release PRs or `hotfix/*` only)

## Checklist

- [ ] `cargo fmt --all -- --check` passes
- [ ] `cargo clippy --all-targets -- -D warnings` passes
- [ ] `cargo clippy --target wasm32-unknown-unknown -- -D warnings` passes
- [ ] `cargo test` passes
- [ ] `trunk build --release` succeeds (for GUI / web changes)
