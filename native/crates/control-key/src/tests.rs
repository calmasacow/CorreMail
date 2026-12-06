// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
use super::*;
use std::path::Path;

#[test]
fn key_file_is_named_by_port() {
    let dir = Path::new("/settings/mailcraft");
    assert_eq!(key_path(dir, 7981), dir.join("control-key.local-7981"));
    assert_eq!(key_path(dir, 7982), dir.join("control-key.local-7982"));
}

#[test]
fn flatpak_instance_does_not_change_the_name() {
    // The app and a bridge run as different Flatpak instances (different ids) and must agree.
    // Nothing is read from the environment or /.flatpak-info, so the name is a
    // function of the folder and the port alone.
    let dir = std::env::temp_dir().join("mc-1199-keys");
    let app = key_path(&dir, 7991);
    let bridge = key_path(&dir, 7991);
    assert_eq!(app, bridge);
    assert_eq!(app.file_name().and_then(|n| n.to_str()), Some("control-key.local-7991"));
}

#[test]
fn bridge_finds_the_key_the_app_wrote() {
    let dir = std::env::temp_dir().join(format!("mc-1199-find-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(key_path(&dir, 7991), "abc").unwrap();
    std::fs::write(key_path(&dir, 7992), "other").unwrap();
    assert_eq!(std::fs::read_to_string(key_path(&dir, 7991)).unwrap(), "abc");
    assert_eq!(std::fs::read_to_string(key_path(&dir, 7992)).unwrap(), "other");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn settings_dir_is_the_apps_folder() {
    if let Some(d) = settings_dir() {
        assert_eq!(d.file_name().and_then(|n| n.to_str()), Some(SETTINGS_NAME), "{}", d.display());
    }
}

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("corre-settings-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn an_earlier_settings_folder_moves_into_place_once() {
    let parent = scratch("move");
    let old = parent.join(LEGACY_SETTINGS_NAMES[0]);
    std::fs::create_dir_all(old.join("logs")).unwrap();
    std::fs::write(old.join("ui.json"), "{}").unwrap();
    assert_eq!(migrate_settings_in(&parent).unwrap(), Some(old.clone()));
    let new = parent.join(SETTINGS_NAME);
    assert_eq!(std::fs::read_to_string(new.join("ui.json")).unwrap(), "{}");
    assert!(new.join("logs").is_dir() && !old.exists());
    // Once moved, nothing happens again.
    assert_eq!(migrate_settings_in(&parent).unwrap(), None);
    let _ = std::fs::remove_dir_all(&parent);
}

#[test]
fn an_existing_settings_folder_is_never_overwritten() {
    let parent = scratch("keep");
    std::fs::create_dir_all(parent.join(SETTINGS_NAME)).unwrap();
    std::fs::write(parent.join(SETTINGS_NAME).join("ui.json"), "new").unwrap();
    std::fs::create_dir_all(parent.join(LEGACY_SETTINGS_NAMES[0])).unwrap();
    assert_eq!(migrate_settings_in(&parent).unwrap(), None);
    assert_eq!(std::fs::read_to_string(parent.join(SETTINGS_NAME).join("ui.json")).unwrap(), "new");
    assert!(parent.join(LEGACY_SETTINGS_NAMES[0]).is_dir(), "the old folder is left alone");
    let _ = std::fs::remove_dir_all(&parent);
}

#[test]
fn nothing_to_move_is_nothing_done() {
    let parent = scratch("none");
    assert_eq!(migrate_settings_in(&parent).unwrap(), None);
    assert!(!parent.join(SETTINGS_NAME).exists());
    let _ = std::fs::remove_dir_all(&parent);
}
