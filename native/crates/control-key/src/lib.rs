// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
//! The control channel's key file, one rule for the app (which writes it) and the MCP bridge
//! (which reads it): `<settings>/control-key.local-<port>`. See `docs/control-protocol.md`, Keys.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::path::{Path, PathBuf};

pub mod proof;
#[cfg(test)]
mod proof_tests;
#[cfg(test)]
mod tests;

/// The name of the app's settings folder: `Corre` on macOS and Windows, `corre` elsewhere.
pub const SETTINGS_NAME: &str = if cfg!(any(target_os = "macos", windows)) { "Corre" } else { "corre" };

/// Earlier names of the settings folder, newest first.
/// [`migrate_settings`] moves the first that exists into place. ponytail: drop once no Corre
/// install is left.
pub const LEGACY_SETTINGS_NAMES: &[&str] = if cfg!(any(target_os = "macos", windows)) { &["MunkiMail"] } else { &["munkimail-native"] };

/// The folder the settings folders live in: macOS `~/Library/Application Support`, Windows
/// `%APPDATA%`, otherwise `$XDG_CONFIG_HOME` or `~/.config`.
fn settings_parent() -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"))
    } else if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
    }
}

/// The app's settings folder (preferences, logs, key files, the mailbox): [`SETTINGS_NAME`] in
/// [`settings_parent`].
pub fn settings_dir() -> Option<PathBuf> {
    settings_parent().map(|p| p.join(SETTINGS_NAME))
}

/// Move an earlier version's settings folder into place, once: when [`settings_dir`] doesn't exist
/// yet and a folder under one of the [`LEGACY_SETTINGS_NAMES`] does, it is renamed (one move on the
/// same disk, so it is all or nothing). Returns the folder moved. Run before anything writes
/// settings (logging included).
pub fn migrate_settings() -> std::io::Result<Option<PathBuf>> {
    match settings_parent() {
        Some(parent) => migrate_settings_in(&parent),
        None => Ok(None),
    }
}

/// [`migrate_settings`] for the settings folders in `parent`.
pub fn migrate_settings_in(parent: &Path) -> std::io::Result<Option<PathBuf>> {
    let to = parent.join(SETTINGS_NAME);
    // `symlink_metadata`: a dangling link at the new name still counts as taken.
    if to.symlink_metadata().is_ok() {
        return Ok(None);
    }
    for name in LEGACY_SETTINGS_NAMES {
        let from = parent.join(name);
        // Only a real folder, never a link, is moved.
        if from.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            std::fs::rename(&from, &to)?;
            return Ok(Some(from));
        }
    }
    Ok(None)
}

/// `<settings>/control-key.local-<port>`: named by the port the app listens on, so a bridge that
/// connects to a port finds the key of the app on that port. (Inside Flatpak the name once held
/// the instance id, which differs for every `flatpak run`, so a bridge run as an instance of its
/// own never found the app's key, #1199.) Only one app can hold a port, so one file per port is
/// enough, and a stale file from an earlier run is replaced when the app starts.
pub fn key_path(settings: &Path, port: u16) -> PathBuf {
    settings.join(format!("control-key.local-{port}"))
}
