# TODO

- [ ] Revisit the header search `/` keyboard shortcut badge. It is unintuitive; consider showing shortcut hints in hover tooltips instead. Leave the current UI unchanged for now.
- [ ] `solid-js` 2: wait for a stable `vite-plugin-solid` 3 (only `3.0.0-next` exists). Dependabot skips majors.
- [ ] Remove `migrate_legacy` (`backend.rs`) and the `munkimail-theme` fallback (`theme.tsx`) once both Omarchy installs have upgraded.
- [ ] Server-side triage sync (IMAP keywords, `Corre/.state`, JMAP settings) is kept but unreachable: the desktop forces local-only views. Revive it for cross-device sync or delete it.
- [ ] `cargo audit` reports non-failing "unmaintained" warnings with no upstream fix: `chrono`/`chrono-tz` (via `async-imap`/`ical`), `pin-utils`, `zbus*`/`zvariant*` (via keyring/notification).
