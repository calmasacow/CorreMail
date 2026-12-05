# Repository Guidelines

## Project Structure

- `native/` is the active desktop Rust workspace, forked from Mailcraft. The launcher lives in `native/apps/mailcraft/`, the egui interface in `native/crates/ui-egui/`, and shared commands in `native/crates/engine/`. Assets live in `native/assets/`. Read `native/AGENTS.md` before editing this workspace and `native/MUNKIMAIL.md` for fork behavior.
- The root Cargo workspace contains the earlier Tauri and GPUI clients in `apps/desktop/` and `apps/gpui/`, plus shared mail libraries in `crates/munki-*/`. The Tauri frontend is in `apps/desktop/src/`, with app icons in `apps/desktop/src-tauri/icons/`.

## Build and Run

- Run `./run-munkimail` from the root to launch the active client without sample data.
- Run `cargo build --locked -p mailcraft --bin munkimail` from `native/` to build the active client.
- For Tauri changes, run `npm ci` in `apps/desktop/`, then `npm run tauri -- dev` for the desktop app or `npm run build` for TypeScript checking and the production frontend bundle.

## Coding Style and Tests

- Use four-space Rust indentation and snake_case for functions and modules. Run `cargo fmt --all -- --check` from the workspace you changed. Match the Tauri frontend's two-space indentation.
- In `native/`, run `cargo xtask ci` for formatting, Clippy, tests, and repository checks. Put Rust tests in `tests.rs`, `*_tests.rs`, or `tests/`. Use synthetic mail and fake servers. Add regression tests for crash and data-loss fixes.
- In the root workspace, run `cargo test --workspace --locked`. Integration tests live in crate-level `tests/` directories. In `apps/desktop/`, run `npm test` for frontend contract checks and `npm run test:ui` for Playwright smoke tests after installing Chromium.

## Commits and Pull Requests

Use short imperative subjects, as in `Add MunkiMail application and desktop clients`. Follow the task-ID convention in `native/AGENTS.md` for native commits. Keep pull requests focused, link related issues, and include verification commands and screenshots for visible changes.
