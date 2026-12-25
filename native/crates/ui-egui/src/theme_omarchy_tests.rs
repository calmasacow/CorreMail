// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Following the Omarchy desktop's theme: its file, the choice, and the window at a change. That
//! its colours can be read is checked with every other palette's (`theme_contrast_tests.rs`).

use egui::{Color32, ThemePreference};
use mailcraft_engine::Session;
use serde_json::json;

use super::{Appearance, Omarchy, Tokens, omarchy, set_omarchy};
use crate::{MailApp, Services};

/// Made-up themes of the kinds there are: usual, black on white, one loud colour, and colours
/// that can't be told apart.
pub const THEMES: [(&str, &str); 5] = [
    ("night", NIGHT),
    ("paper", PAPER),
    ("loud", "background = \"#0b0c16\"\nforeground = \"#ddf7ff\"\naccent = \"#82fb9c\"\nred = \"#50f872\""),
    ("plain", "mode = \"light\"\nbackground = \"#ffffff\"\nforeground = \"#000000\"\naccent = \"#6e6e6e\""),
    ("mud", "background = \"#201c1c\"\nforeground = \"#2a2424\"\naccent = \"#201c1c\"\nred = \"#201c1c\"\ngreen = \"#211d1d\""),
];
const NIGHT: &str = "mode = \"dark\"\n\n# ink\naccent = \"#7aa2f7\" # blue\nbackground = \"#1a1b26\"\nforeground = \"#a9b1d6\"\nred = \"#f7768e\"\n";
const PAPER: &str = "mode = \"light\"\naccent = \"#205ea6\"\nbackground = \"#fffcf0\"\nforeground = \"#100f0f\"\nyellow = \"#d0a215\"\n";

#[test]
fn a_themes_file_is_read() {
    let night = Omarchy::parse(NIGHT).unwrap();
    assert_eq!((night.dark, night.background, night.accent), (true, Color32::from_rgb(0x1a, 0x1b, 0x26), Color32::from_rgb(0x7a, 0xa2, 0xf7)));
    assert!(!Omarchy::parse(PAPER).unwrap().dark);
    // Without a mode, by the background; the older themes' numbered colours.
    let old = Omarchy::parse("background = '#fafafa'\nforeground = #111111\ncolor4 = \"#0000ff\"").unwrap();
    assert_eq!((old.dark, old.accent), (false, Color32::from_rgb(0, 0, 255)));
}

#[test]
fn junk_is_no_theme() {
    for junk in [
        "",
        "=",
        "background",
        "background = \"#1a1b26\"",
        "background = \"#1a1b2\"\nforeground = \"#éé\"",
        "background = \"\nforeground = '",
        "\0\u{fffd}=#",
    ] {
        assert_eq!(Omarchy::parse(junk), None, "{junk:?}");
    }
}

#[test]
fn it_is_offered_only_on_omarchy() {
    let ctx = egui::Context::default();
    assert!(Appearance::choices(&ctx).all(|a| a != Appearance::Omarchy));
    set_omarchy(&ctx, Omarchy::parse(NIGHT).unwrap());
    assert!(Appearance::choices(&ctx).any(|a| a == Appearance::Omarchy));
}

#[test]
fn the_window_follows_the_desktops_theme() {
    const NOW: i64 = 1_791_993_600;
    let mut app = MailApp::new(Session::at(mailcraft_engine::sample::mailbox(NOW, 0), NOW, 0), Services::default());
    app.autosave = false;
    let ctx = egui::Context::default();
    let preference = |ctx: &egui::Context| ctx.options(|o| o.theme_preference);
    app.execute("ui.theme", json!({"value": "omarchy"})).unwrap();
    app.logic(&ctx);
    assert_eq!(omarchy(&ctx), None);
    assert_eq!(
        (preference(&ctx), Tokens::light().stamp()),
        (ThemePreference::Light, Tokens::get(&ctx).stamp()),
        "as the system where there is no Omarchy"
    );

    let mut last = Tokens::get(&ctx).stamp();
    for (text, wanted) in [(NIGHT, ThemePreference::Dark), (THEMES[2].1, ThemePreference::Dark), (PAPER, ThemePreference::Light)] {
        let colors = Omarchy::parse(text).unwrap();
        set_omarchy(&ctx, colors);
        app.logic(&ctx);
        assert_eq!(preference(&ctx), wanted);
        ctx.run_ui(egui::RawInput::default(), |_| {}).drop_without_applying_deltas();
        let now = Tokens::get(&ctx);
        assert_eq!(now.accent, colors.tokens().accent);
        assert_ne!(now.stamp(), last, "text that is kept laid out is laid out again");
        last = now.stamp();
    }

    // High contrast keeps its own colours, in the desktop's light or dark.
    app.execute("ui.highContrast", json!({"on": true})).unwrap();
    app.logic(&ctx);
    assert!(Tokens::get(&ctx).high_contrast);
    // Any other choice lets go of the desktop's colours.
    app.execute("ui.highContrast", json!({"on": false})).unwrap();
    app.execute("ui.theme", json!({"value": "light"})).unwrap();
    app.logic(&ctx);
    assert_eq!(Tokens::get(&ctx).stamp(), Tokens::light().stamp());
}
