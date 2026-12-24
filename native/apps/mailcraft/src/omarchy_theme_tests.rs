// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::omarchy_theme::read;

#[test]
fn the_current_themes_file_is_found_where_omarchy_keeps_it() {
    let home = tempfile::tempdir().unwrap();
    assert_eq!(read(home.path()), None, "not Omarchy");
    for (place, dark) in [(".config", true), (".local/state", false)] {
        let theme = home.path().join(place).join("omarchy/current/theme");
        std::fs::create_dir_all(&theme).unwrap();
        let (paper, ink) = if dark { ("#000000", "#ffffff") } else { ("#ffffff", "#000000") };
        std::fs::write(theme.join("colors.toml"), format!("background = \"{paper}\"\nforeground = \"{ink}\"\n")).unwrap();
        assert_eq!(read(home.path()).map(|o| o.dark), Some(dark), "{place}: the newer place comes first");
    }
    std::fs::write(home.path().join(".local/state/omarchy/current/theme/colors.toml"), [0xff, 0xfe, 0x00]).unwrap();
    assert_eq!(read(home.path()).map(|o| o.dark), Some(true), "one that can't be read is passed over");
}
