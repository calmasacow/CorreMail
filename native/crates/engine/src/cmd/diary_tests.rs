// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: Corre contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
use mailcraft_model::{Mailbox, Message};
use serde_json::{Value, json};

use crate::{Module, Session};

const NOW: i64 = 1_800_000_000;

fn journal() -> Session {
    let mut s = Session::at(Mailbox::with_local_account("", ""), NOW, 0);
    let server = json!({"host": "127.0.0.1", "port": 1, "security": "none"});
    let a = s.run("account.add", &json!({"email": "ada@example.org", "incoming": server, "outgoing": server})).unwrap()["id"].clone();
    s.run("diary.setup", &json!({"account": a})).unwrap();
    s
}

fn run(s: &mut Session, id: &str, v: Value) -> Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"))
}

#[test]
fn a_page_is_written_changed_found_and_deleted() {
    let mut s = journal();
    let text = "# A walk\n\nRain, then *sun*.  \nHome late.";
    let made = run(&mut s, "diary.save", json!({"text": text, "date": "2026-12-20T21:15"}));
    let got = run(&mut s, "diary.get", json!({"entry": made["entry"]}));
    assert_eq!((got["versions"][0]["body"].as_str(), got["versions"][0]["title"].as_str()), (Some(text), Some("")));
    assert_eq!((got["versions"][0]["subject"].as_str(), got["versions"][0]["date"].as_str()), (Some("A walk"), Some("2026-12-20T21:15")));
    let same = run(&mut s, "diary.save", json!({"entry": made["entry"], "base": made["revision"], "text": text}));
    assert_eq!(same["changed"], false);
    let next = run(&mut s, "diary.save", json!({"entry": made["entry"], "base": made["revision"], "title": "Out", "text": "Snow"}));
    assert_ne!(next["revision"], made["revision"]);
    let all = run(&mut s, "diary.list", json!({"query": "SNOW out"}));
    assert_eq!(
        (all["total"].as_u64(), all["entries"][0]["date"].as_str(), all["entries"][0]["state"].as_str()),
        (Some(1), Some("2026-12-20T21:15"), Some("waiting"))
    );
    assert_eq!(run(&mut s, "diary.list", json!({"from": "2026-12-21"}))["total"], 0);
    // The one before was never sent: it is gone, and one upload waits.
    assert_eq!((s.mailbox.messages.values().count(), s.mailbox.queued.len()), (1, 1));
    run(&mut s, "diary.delete", json!({"entry": made["entry"]}));
    assert_eq!(run(&mut s, "diary.list", json!({}))["total"], 0);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(run(&mut s, "diary.list", json!({}))["total"], 1);
}

#[test]
fn what_makes_no_page_is_refused_and_changes_nothing() {
    let mut s = Session::at(Mailbox::with_local_account("", ""), NOW, 0);
    assert!(s.run("diary.save", &json!({"text": "x"})).is_err(), "no account chosen");
    let local = s.mailbox.accounts[0].id;
    assert!(s.run("diary.setup", &json!({"account": local})).is_err());
    let mut s = journal();
    for v in [
        json!({"text": " \n"}),
        json!({"text": "x", "entry": "../x"}),
        json!({"text": "x", "base": "y"}),
        json!({"text": "x".repeat(1024 * 1024 + 1)}),
    ] {
        assert!(s.run("diary.save", &v).is_err());
    }
    assert_eq!(s.mailbox.messages.values().count(), 0);
    run(&mut s, "view.journal", json!({}));
    assert_eq!(s.view.module, Module::Journal);
}

#[test]
fn an_old_base_is_a_conflict_until_resolved_and_other_mail_is_left_alone() {
    let mut s = journal();
    let account = s.mailbox.journal_account.unwrap();
    let folder = s.mailbox.diary_folder(account).unwrap();
    let mail = s.mailbox.add_message(Message { folder, message_id: "x@example.org".into(), uid: 9, ..Default::default() }).unwrap();
    let conflict = |s: &mut Session| {
        let a = run(s, "diary.save", json!({"text": "one"}));
        // As if it were on the server, and changed from two places.
        let id = s.mailbox.messages.values().map(|m| m.id).max().unwrap();
        s.mailbox.message_mut(id).unwrap().uid = u32::try_from(id).unwrap();
        run(s, "diary.save", json!({"entry": a["entry"], "base": a["revision"], "text": "two"}));
        run(s, "diary.save", json!({"entry": a["entry"], "base": a["revision"], "text": "three"}));
        let got = run(s, "diary.get", json!({"entry": a["entry"]}));
        assert_eq!((got["state"].as_str(), got["versions"].as_array().unwrap().len()), (Some("conflict"), 2));
        got
    };
    let c = conflict(&mut s);
    run(&mut s, "diary.resolve", json!({"entry": c["entry"], "keep": c["versions"][1]["revision"]}));
    let got = run(&mut s, "diary.get", json!({"entry": c["entry"]}));
    assert_eq!((got["versions"].as_array().unwrap().len(), got["versions"][0]["body"].as_str()), (1, Some("three")));
    let c = conflict(&mut s);
    run(&mut s, "diary.resolve", json!({"entry": c["entry"], "keep": "both"}));
    assert_eq!(run(&mut s, "diary.list", json!({}))["total"], 3);
    s.mailbox.tidy_diary(account);
    assert!(s.mailbox.message(mail).is_some());
}

#[test]
fn many_unsent_edits_still_replace_what_the_server_has() {
    let mut s = journal();
    let first = run(&mut s, "diary.save", json!({"text": "0"}));
    let id = s.mailbox.messages.values().next().unwrap().id;
    s.mailbox.message_mut(id).unwrap().uid = 4;
    let mut base = first["revision"].clone();
    for n in 1..=120 {
        base = run(&mut s, "diary.save", json!({"entry": first["entry"], "base": base, "text": n.to_string()}))["revision"].clone();
    }
    let got = run(&mut s, "diary.get", json!({"entry": first["entry"]}));
    assert_eq!((got["versions"].as_array().unwrap().len(), got["versions"][0]["body"].as_str()), (1, Some("120")));
}
