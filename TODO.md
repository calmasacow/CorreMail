# TODO

- [ ] Revisit the header search `/` keyboard shortcut badge. It is unintuitive; consider showing shortcut hints in hover tooltips instead. Leave the current UI unchanged for now.

## Maintenance

- [x] Pin Rust toolchain (`rust-toolchain.toml` 1.99.0, `rust-version = "1.98"`).
- [x] `cargo update`, `dirs` 7, `base64` 0.23, `rusqlite` 0.43 (SQLite CVE), `quick-xml` 0.41 (DoS advisories).
- [x] npm patches; `vite` 8, `typescript` 7.
- [x] Rust edition 2024.
- [x] GitHub Actions v7, Dependabot, `cargo audit` in CI.
- [x] Removed abandoned GPUI app (preserved on `gpui` branch).
- [ ] `solid-js` 2: wait for stable `vite-plugin-solid` 3 (only `3.0.0-next` exists).
- [ ] `cargo audit` unmaintained warnings (non-failing, no upstream fix): `chrono`/`chrono-tz`, `pin-utils`, `zbus*`/`zvariant*` (via keyring/notify).
- [ ] Decide on `apps/desktop/src-tauri/gen/schemas/*`: generated; commit all platforms or gitignore.
- [x] MunkiMail -> Corre data migration on first launch (data dir, keychain, theme). Server keywords/state folder never written (local views), so nothing server-side.
- [ ] Remove `migrate_legacy` + `munkimail-theme` fallback once all installs have upgraded.
