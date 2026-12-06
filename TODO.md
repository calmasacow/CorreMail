# TODO

- [ ] Remove the MunkiMail upgrade path once every install has started Corre at least once:
  `mailcraft_control_key::LEGACY_SETTINGS_NAMES`, `secrets.rs` `LEGACY_SERVICE`, and
  `mailcraft_names::LEGACY_HEADER_PREFIXES` (keep that one longer: old mail keeps its headers).
- [ ] The macOS build is Apple Silicon only; add `--arch universal` if Intel Macs matter.
- [ ] Release builds have no Microsoft or Google OAuth client IDs (`native/.cargo/config.toml`), so
  those sign-ins need IDs entered in settings.
