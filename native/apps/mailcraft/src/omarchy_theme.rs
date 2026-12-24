// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
//! The Omarchy desktop's theme, for File › Options › Interface theme › "Follow Omarchy": its
//! colours are read at start and followed, so that `omarchy theme set` recolours the window live.

use std::io::Read as _;
use std::path::Path;
use std::time::Duration;

use mailcraft_ui_egui::theme::{Omarchy, set_omarchy};

/// Where Omarchy keeps the current theme's colours, in the home folder: now, and before it moved.
const PLACES: [&str; 2] = [".local/state/omarchy/current/theme/colors.toml", ".config/omarchy/current/theme/colors.toml"];
/// The most that is read of the file; a real one is under a kilobyte.
const CAP: u64 = 64 * 1024;
// ponytail: looks every second; a file watcher (inotify) if that ever shows up in a power profile.
const EVERY: Duration = Duration::from_secs(1);

/// The current theme's colours: none when this isn't Omarchy, and for the moment in which Omarchy
/// swaps one theme's folder for the next.
pub fn read(home: &Path) -> Option<Omarchy> {
    PLACES.iter().find_map(|place| {
        let mut text = String::new();
        std::fs::File::open(home.join(place)).ok()?.take(CAP).read_to_string(&mut text).ok()?;
        Omarchy::parse(&text)
    })
}

/// Give the window the desktop's theme, and every change of it from a thread of its own. Does
/// nothing where Omarchy isn't.
pub fn follow(ctx: &egui::Context) {
    let Some(home) = std::env::var_os("HOME").map(std::path::PathBuf::from) else { return };
    let Some(mut shown) = read(&home) else { return };
    set_omarchy(ctx, shown);
    let ctx = ctx.clone();
    let spawned = std::thread::Builder::new().name("omarchy theme".into()).spawn(move || {
        loop {
            std::thread::sleep(EVERY);
            if let Some(now) = read(&home).filter(|now| *now != shown) {
                shown = now;
                set_omarchy(&ctx, now);
            }
        }
    });
    if let Err(e) = spawned {
        log::debug!("the Omarchy theme is not followed: {e}");
    }
}
