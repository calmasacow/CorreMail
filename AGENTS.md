# Repository guidelines

- The app is the Rust workspace in `native/`. Read `native/CLAUDE.md` (also `native/AGENTS.md`)
  before editing it, and `native/CORRE.md` for what this fork changes.
- Build and run from `native/`: `cargo run --release -p mailcraft`.
- Before committing, run `cargo run --locked -p xtask -- ci` in `native/` (fmt, clippy, tests,
  file and layer checks).
- Upstream crate names (`mailcraft-*`) and the `.mailcraft` file format stay as they are, so
  upstream fixes can still be merged. User-visible names say Corre.
- Workflows live in the root `.github/workflows/`; `native/.github/` is upstream's and does
  not run.
