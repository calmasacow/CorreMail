// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: Corre contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
//! The special views are local projections above the untouched server folder tree.
use crate::{MailApp, icons, theme::Tokens};
use egui::Ui;
use egui::{Align2, FontId, Rect, Sense, pos2, vec2};
use mailcraft_model::munki::View;
use serde_json::json;

pub fn navigation(app: &mut MailApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    ui.add_space(12.0);
    let (header, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
    ui.painter().text(header.left_center() + vec2(18.0, 0.0), Align2::LEFT_CENTER, tl!("YOUR SPACE"), FontId::proportional(11.0), t.text_dim);
    let heading = ui
        .interact(Rect::from_min_max(header.min, header.max - vec2(32.0, 0.0)), ui.scope_id().with("munki_accounts"), Sense::click())
        .on_hover_text(tl!("Right-click to choose an account"));
    heading.context_menu(|ui| {
        let choices: Vec<_> = std::iter::once((None, tl!("All").to_string()))
            .chain(app.session.mailbox.accounts.iter().map(|a| (Some(a.id), a.email.clone())))
            .collect();
        for (account, label) in choices {
            if ui.selectable_label(app.session.view.munki_account == account, label).clicked() {
                let view = app.session.view.munki.unwrap_or_default();
                let _ = app.run("munki.view", json!({"view":view,"account":account}));
                ui.close();
            }
        }
    });
    let scope =
        app.session.view.munki_account.and_then(|id| app.session.mailbox.account(id)).map(|a| a.email.as_str()).unwrap_or(tl!("All accounts"));
    let (scope_row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
    ui.painter().with_clip_rect(scope_row.shrink2(vec2(18.0, 0.0))).text(
        scope_row.left_center() + vec2(18.0, -2.0),
        Align2::LEFT_CENTER,
        scope,
        FontId::proportional(12.0),
        t.text_dim,
    );
    ui.add_space(4.0);
    for view in View::ALL {
        let count = app
            .session
            .mailbox
            .messages
            .values()
            .filter(|m| app.session.mailbox.munki.matches(&app.session.mailbox, m, view, app.session.view.munki_account))
            .count();
        let selected = app.session.view.munki == Some(view);
        let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::TreeItem, true, selected, tl!(view.label())));
        let row = r.shrink2(vec2(8.0, 2.0));
        if selected || response.hovered() {
            ui.painter().rect_filled(row, 6.0, if selected { t.accent_soft } else { t.hover_nav });
        }
        let ink = if selected { t.accent_soft_text } else { t.text };
        if selected {
            ui.painter().rect_filled(Rect::from_center_size(pos2(row.left() + 2.0, row.center().y), vec2(3.0, 16.0)), 1.5, t.selection_edge);
        }
        let icon = match view {
            View::MeBox => "inbox",
            View::Buffers => "rules",
            View::Feeds => "mail",
            View::Trails => "drafts",
            View::Round2its => "clock",
            View::Asides => "archive",
        };
        icons::paint(ui.painter(), Rect::from_center_size(pos2(r.left() + 28.0, r.center().y), vec2(18.0, 18.0)), icon, ink, ink);
        ui.painter().text(pos2(r.left() + 46.0, r.center().y), Align2::LEFT_CENTER, tl!(view.label()), FontId::proportional(14.0), ink);
        if count > 0 {
            let galley = ui.painter().layout_no_wrap(count.to_string(), FontId::proportional(12.0), ink);
            let badge = Rect::from_center_size(pos2(r.right() - 28.0, r.center().y), vec2((galley.size().x + 12.0).max(22.0), 20.0));
            ui.painter().rect_filled(badge, 10.0, if selected { t.surface } else { t.pill_quiet });
            ui.painter().galley(badge.center() - galley.size() / 2.0, galley, ink);
        }
        if response.clicked() {
            let _ = app.run("munki.view", json!({"view":view,"account":app.session.view.munki_account}));
        }
    }
    ui.add_space(16.0);
    let (divider, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(divider.left() + 18.0..=divider.right() - 18.0, divider.center().y, egui::Stroke::new(1.0, t.border));
    ui.add_space(12.0);
    let (heading, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
    ui.painter().text(heading.left_center() + vec2(18.0, 0.0), Align2::LEFT_CENTER, tl!("SERVER FOLDERS"), FontId::proportional(11.0), t.text_dim);
}
pub fn actions(app: &mut MailApp, ui: &mut Ui) {
    // Only in Corre's own views (MeBox, Buffers…): a server folder's list keeps its own layout.
    if app.session.view.munki.is_none() {
        return;
    }
    let Some(id) = app.session.sel.messages.first().copied() else { return };
    let Some(m) = app.session.mailbox.message(id) else { return };
    let sender = m.from.email.clone();
    let guess = mailcraft_model::munki::suggestion(m);
    let local = app.session.mailbox.munki.messages.get(&id).cloned().unwrap_or_default();
    egui::Panel::top("munki_actions").show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            if app.session.view.munki == Some(View::Buffers) {
                ui.label(tl!("Screen sender:"));
                ui.label(&sender);
                ui.small(guess.reason);
                for (label, destination) in [("MeBox", "imbox"), ("Feeds", "feed"), ("Trails", "paper_trail"), ("Dismiss", "dismiss")] {
                    if ui.button(tl!(label)).on_hover_text(tl!("Remember this sender for this account only. Server mail stays in place.")).clicked() {
                        let _ = app.run("munki.screen", json!({"id":id,"destination":destination}));
                    }
                }
            } else {
                ui.menu_button(tl!("File locally"), |ui| {
                    for (label, destination) in [("MeBox", "imbox"), ("Feeds", "feed"), ("Trails", "paper_trail"), ("Buffers", "screener")] {
                        if ui.button(tl!(label)).clicked() {
                            let _ = app.run("munki.route", json!({"id":id,"destination":destination}));
                            ui.close();
                        }
                    }
                });
            }
            for (label, stack, on) in [("Round2its", "reply_later", local.reply_later), ("Asides", "set_aside", local.set_aside)] {
                if ui.selectable_label(on, tl!(label)).clicked() {
                    let _ = app.run("munki.stack", json!({"id":id,"stack":stack,"value":!on}));
                }
            }
        });
    });
}
