// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: Corre contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
use mailcraft_model::Mailbox;
use serde_json::json;

use super::*;
use crate::people_view::testing::{self, Window};

fn window() -> Window {
    let mut w = testing::window_on(Mailbox::with_local_account("", ""), "view.mail");
    let app = w.state_mut();
    let server = json!({"host": "127.0.0.1", "port": 1, "security": "none"});
    let a = app.session.run("account.add", &json!({"email": "ada@example.org", "incoming": server, "outgoing": server})).unwrap()["id"].clone();
    app.session.run("diary.setup", &json!({"account": a})).unwrap();
    app.execute("view.journal", json!({})).unwrap();
    w.run_steps(5);
    w
}

fn total(w: &mut Window) -> u64 {
    w.state_mut().session.run("diary.list", &json!({})).unwrap()["total"].as_u64().unwrap()
}

fn typing(w: &mut Window, text: &str) {
    w.input_mut().events.push(egui::Event::Text(text.into()));
    w.run_steps(3);
}

#[test]
fn open_type_and_leave_is_all_there_is_to_a_page() {
    let mut w = window();
    assert_eq!(total(&mut w), 0, "a page looked at is no page");
    typing(&mut w, "Rain all day");
    assert_eq!(w.state().journal.words.text, "Rain all day", "the cursor is on the page");
    w.state_mut().execute("view.mail", json!({})).unwrap();
    w.run_steps(3);
    assert_eq!(total(&mut w), 1);
    w.state_mut().execute("view.journal", json!({})).unwrap();
    w.run_steps(3);
    assert_eq!(w.state().journal.words.text, "Rain all day");
    typing(&mut w, "!");
    assert_eq!(w.state().journal.words.text, "Rain all day!", "it goes on where it stopped");
    assert!(w.state_mut().close_requested());
    assert_eq!(total(&mut w), 1, "an edit is no second page");
    assert!(!w.state().journal.dirty());
}

#[test]
fn days_turn_pages_and_a_deleted_one_comes_back() {
    let mut w = window();
    typing(&mut w, "Here");
    let today = w.state().session.today();
    with(w.state_mut(), |s, app| s.go(app, today.add_days(-1)));
    w.run_steps(3);
    assert!(w.state().journal.words.text.is_empty());
    typing(&mut w, "Before");
    with(w.state_mut(), |s, app| s.go(app, today));
    assert_eq!(w.state().journal.words.text, "Here");
    assert_eq!(total(&mut w), 2);
    with(w.state_mut(), |s, app| s.delete(app));
    w.run_steps(3);
    assert_eq!(total(&mut w), 1);
    w.state_mut().execute("edit.undo", json!({})).unwrap();
    assert_eq!(total(&mut w), 2);
}

#[test]
fn a_change_from_elsewhere_shows_unless_the_owner_is_typing() {
    let mut w = window();
    typing(&mut w, "One");
    save(w.state_mut());
    let (entry, base) = (w.state().journal.entry.clone(), w.state().journal.base.clone());
    // (As if the first were on the server, so that it isn't simply taken back.)
    let id = w.state().session.mailbox.messages.values().next().unwrap().id;
    w.state_mut().session.mailbox.message_mut(id).unwrap().uid = 3;
    w.state_mut().session.run("diary.save", &json!({"entry": entry, "base": base, "text": "Two"})).unwrap();
    w.run_steps(3);
    assert_eq!(w.state().journal.words.text, "Two");
    typing(&mut w, "x");
    let mine = w.state().journal.words.text.clone();
    let base = w.state().journal.base.clone();
    let id = w.state().session.mailbox.messages.values().map(|m| m.id).max().unwrap();
    w.state_mut().session.mailbox.message_mut(id).unwrap().uid = 4;
    w.state_mut().session.run("diary.save", &json!({"entry": entry, "base": base, "text": "Three"})).unwrap();
    w.run_steps(3);
    assert_eq!(w.state().journal.words.text, mine);
    save(w.state_mut());
    w.run_steps(3);
    assert_eq!(w.state().journal.versions.len(), 2, "both are there to choose from");
}

#[test]
fn marks_go_on_and_off() {
    assert_eq!(marked("a é b", 2, 3, "**"), ("a **é** b".into(), 4, 5));
    assert_eq!(marked("a **é** b", 4, 5, "**"), ("a é b".into(), 2, 3));
    assert_eq!(marked("**x**", 2, 3, "*").0, "***x***");
    assert_eq!(led("one\ntwo", 5, "- "), ("one\n- two".into(), true));
    assert_eq!(led("one\n- two", 7, "- "), ("one\ntwo".into(), false));
    let t = Tokens::get(&egui::Context::default());
    for text in ["", "# A\n**b** *c* 2 * 3 ***\n\n", "####### é*", "*", "** **", "#"] {
        assert_eq!(styled(text, &t, 100.0).text, text, "what is shown is what is there");
    }
}

#[test]
fn the_sidebar_button_opens_it_and_the_way_out_is_always_there() {
    use egui_kittest::kittest::Queryable as _;
    let mut w = window();
    w.state_mut().execute("view.navigationBar", json!({"value": "foot"})).unwrap();
    w.run_steps(3);
    assert!(!crate::nav::foot_in_use(&w.state().session), "the bar stays where there is no foot");
    w.state_mut().execute("view.navigationBar", json!({"value": "bar"})).unwrap();
    w.state_mut().execute("view.mail", json!({})).unwrap();
    w.run_steps(3);
    // The sixth button of the bar down the left edge.
    let at = (0..800).step_by(8).map(|y| egui::pos2(24.0, y as f32)).find(|at| {
        testing::click(&mut w, *at, egui::PointerButton::Primary, 1);
        w.state().session.view.module == mailcraft_engine::Module::Journal
    });
    assert!(at.is_some());
    w.run_steps(3);
    assert!(w.query_by_label("New page").is_some());
}
