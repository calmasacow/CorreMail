// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
//! The colours of the Omarchy desktop's current theme, for File › Options › Interface theme ›
//! "Follow Omarchy". The host reads the theme's `colors.toml`, hands it over with
//! [`set_omarchy`] and does so again whenever the desktop's theme changes. A theme can be
//! anybody's, so its colours are only a start: every ink is moved towards black or white until it
//! can be read on what it is drawn on.

use egui::{Color32, Stroke};

use super::{Palette, Tokens};
use crate::reading::colors::contrast;

/// The least contrast of text, and of icons and the outlines of controls (WCAG 2).
const TEXT: f32 = 4.5;
const GRAPHIC: f32 = 3.0;

/// The colours taken from an Omarchy theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Omarchy {
    pub dark: bool,
    pub background: Color32,
    pub foreground: Color32,
    pub accent: Color32,
    pub red: Color32,
    pub green: Color32,
    pub yellow: Color32,
    pub orange: Color32,
    pub blue: Color32,
    pub magenta: Color32,
}

/// `#rrggbb`, and nothing else.
fn color(value: &str) -> Option<Color32> {
    let digits = value.strip_prefix('#').filter(|d| d.len() == 6 && d.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let [_, r, g, b] = u32::from_str_radix(digits, 16).ok()?.to_be_bytes();
    Some(Color32::from_rgb(r, g, b))
}

impl Omarchy {
    /// Read a `colors.toml` as Omarchy's own scripts do: `key = "value"` lines, the rest skipped.
    /// None without a background and a foreground; another colour that is missing is the older
    /// themes' numbered one, else the built-in palette's.
    pub fn parse(text: &str) -> Option<Omarchy> {
        let get = |key: &str| {
            text.lines().find_map(|line| {
                let (name, value) = line.split_once('=')?;
                let value = value.trim();
                let quoted = value.strip_prefix(['"', '\'']).and_then(|v| v.split(['"', '\'']).next());
                (name.trim().trim_matches(['"', '\'']) == key).then(|| quoted.unwrap_or(value))
            })
        };
        let pick = |names: [&str; 2]| names.into_iter().find_map(|n| get(n).and_then(color));
        let background = pick(["background", "color0"])?;
        let foreground = pick(["foreground", "color7"])?;
        let dark = match get("mode").or_else(|| get("theme_type")) {
            Some("light") => false,
            Some("dark") => true,
            _ => contrast(background, Color32::WHITE) >= contrast(background, Color32::BLACK),
        };
        let base = if dark { Tokens::dark() } else { Tokens::light() };
        let blue = pick(["blue", "color4"]).unwrap_or(base.blue);
        let yellow = pick(["yellow", "color3"]).unwrap_or(base.icon_yellow);
        Some(Omarchy {
            dark,
            background,
            foreground,
            accent: pick(["accent", "color4"]).unwrap_or(blue),
            red: pick(["red", "color1"]).unwrap_or(base.red),
            green: pick(["green", "color2"]).unwrap_or(base.green),
            yellow,
            orange: pick(["orange", "color3"]).unwrap_or(yellow),
            blue,
            magenta: pick(["magenta", "color5"]).unwrap_or(base.icon_purple),
        })
    }

    pub fn theme(&self) -> egui::Theme {
        if self.dark { egui::Theme::Dark } else { egui::Theme::Light }
    }

    /// The interface's tokens in these colours. What a theme says nothing of (shadows, how
    /// strongly a category tints) is the built-in palette's.
    pub fn tokens(&self) -> Tokens {
        let (bg, fg) = (self.background, self.foreground);
        let base = if self.dark { Tokens::dark() } else { Tokens::light() };
        // As in the built-in palettes: a dark window's sheets are lighter than the window, a light
        // window's are the lightest there is.
        let step = |t: f32| bg.lerp_to_gamma(fg, t);
        let (window, panel, surface, ribbon) = if self.dark { (bg, step(0.025), step(0.05), step(0.08)) } else { (step(0.05), step(0.025), bg, bg) };
        let wash = |ink: Color32, t: f32| surface.lerp_to_gamma(ink, t);
        let (soft, selection, today, flagged_row) = (wash(self.accent, 0.20), wash(self.accent, 0.12), wash(self.accent, 0.14), wash(self.red, 0.12));
        let (hover, pressed, pill_quiet) = (wash(fg, 0.10), wash(fg, 0.17), wash(fg, 0.07));
        let papers = [window, panel, surface, ribbon, selection, soft, today, flagged_row, hover, pill_quiet];
        let sheets = [window, panel, surface, ribbon];
        let text = legible(fg, &papers, TEXT);
        let text_dim = legible(step(0.75), &papers, TEXT);
        let ink = |c: Color32| legible(c, &papers, TEXT);
        let input_border = legible(step(0.5), &sheets, GRAPHIC);
        let accent = legible(self.accent, &papers, GRAPHIC);
        let border = wash(fg, 0.17);
        let (red, green, orange, blue) = (ink(self.red), ink(self.green), ink(self.orange), ink(self.blue));
        let (ink_on_dark, ink_on_light) = if self.dark { (text, surface) } else { (surface, text) };
        Tokens {
            title_bar: window,
            ribbon,
            tab_strip: window,
            nav: window,
            canvas: window,
            panel,
            surface,
            border,
            border_strong: wash(fg, 0.32),
            text,
            text_dim,
            text_disabled: legible(step(0.45), &sheets, GRAPHIC),
            icon: text,
            hover,
            pressed,
            input: surface,
            input_border,
            group_label: text_dim,
            status_bar: window,
            flagged_row,
            overdue: red,
            off_hours: panel,
            menu: ribbon,
            blue,
            red,
            green,
            orange,
            icon_red: red,
            icon_yellow: ink(self.yellow),
            icon_green: green,
            icon_purple: ink(self.magenta),
            selection_unfocused: pill_quiet,
            selection_edge_unfocused: wash(fg, 0.35),
            pill_quiet,
            hover_subtle: hover.linear_multiply(0.6),
            hover_nav: panel.lerp_to_gamma(hover, 0.7),
            surface_sunken: surface.linear_multiply(0.55),
            rule: wash(fg, 0.10),
            border_faint: wash(fg, 0.07),
            track: pressed,
            lane: panel,
            ribbon_edge: Stroke::new(1.0, border),
            field_edge: input_border,
            backstage_column: panel,
            backstage_ink: text,
            ink_on_dark,
            ink_on_light,
            ..base
        }
        .with_accent(super::AccentInk {
            accent,
            text: ink(self.accent),
            on_accent: legible(bg, &[accent], TEXT),
            soft,
            soft_text: ink(self.accent),
            selection,
            today,
        })
    }

    /// The palette these colours make: the half the theme is for, beside the built-in other half
    /// (a message shown on a light page in a dark window).
    pub(super) fn palette(&self) -> Palette {
        let mut palette = Palette::builtin();
        *(if self.dark { &mut palette.dark } else { &mut palette.light }) = self.tokens();
        palette
    }
}

/// `ink` moved towards black or white, whichever stands out more on `papers`, until it has at
/// least `min` contrast on each of them (or is black or white).
fn legible(ink: Color32, papers: &[Color32], min: f32) -> Color32 {
    let worst = |c: Color32| papers.iter().map(|p| contrast(c, *p)).fold(f32::INFINITY, f32::min);
    let pole = if worst(Color32::WHITE) >= worst(Color32::BLACK) { Color32::WHITE } else { Color32::BLACK };
    (0..20u8).map(|n| ink.lerp_to_gamma(pole, f32::from(n) / 20.0)).find(|c| worst(*c) >= min).unwrap_or(pole)
}

fn slot() -> egui::Id {
    egui::Id::unique("corre-omarchy-theme")
}

/// The desktop's theme is now `colors`: the host says so at start and at every change.
pub fn set_omarchy(ctx: &egui::Context, colors: Omarchy) {
    ctx.data_mut(|d| d.insert_temp(slot(), colors));
    ctx.request_repaint();
}

/// The desktop's theme; none when this isn't Omarchy.
pub fn omarchy(ctx: &egui::Context) -> Option<Omarchy> {
    ctx.data(|d| d.get_temp(slot()))
}
