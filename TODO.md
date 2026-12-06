# TODO

- [ ] Revisit the header search `/` keyboard shortcut badge. It is unintuitive; consider showing shortcut hints in hover tooltips instead. Leave the current UI unchanged for now.

## Maintenance

- [ ] Pin Rust toolchain: `mail-parser` 1.0.1 needs rustc ≥ 1.98. Add `rust-toolchain.toml` and `rust-version` in `Cargo.toml`; CI uses floating `stable`.
- [ ] `cargo update`: 178 compatible lockfile bumps pending; 29 deps behind a major (`gpui-pre` 0.3.11 → 0.3.15, `dirs` 6 → 7, `base64` 0.22 → 0.23).
- [ ] npm patch bumps: `@playwright/test` 1.65.1, `@tauri-apps/api` 2.12.5, `@tauri-apps/cli` 2.12.6, `solid-js` 1.9.20, `vite` 6.4.6, `vite-plugin-solid` 2.11.17.
- [ ] npm majors (evaluate, breaking): `vite` 6 → 8, `typescript` 5.9 → 7, `solid-js` 1.9 → 2.
- [ ] Rust edition 2021 → 2024 (workspace + `corre-ai`, `corre-auth`, `corre-jmap`, `corre-pim` set their own).
- [ ] Review GitHub Actions versions (`checkout@v4`, `setup-node@v4`, `upload-artifact@v4`); add Dependabot for cargo/npm/actions.
- [ ] Add `cargo audit` to CI (npm audit: 0 vulnerabilities).
- [ ] Decide on `apps/desktop/src-tauri/gen/schemas/*`: generated; commit all platforms or gitignore.
- [ ] Old MunkiMail data not migrated (keychain service, data dir, `$Munki*` IMAP keywords, `MunkiMail/.state`). Add migration if any real installs exist.
