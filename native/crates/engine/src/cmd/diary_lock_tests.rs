// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: Corre contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
use mailcraft_model::Mailbox;
use serde_json::{Value, json};

use super::diary_lock::DiaryLock;
use crate::Session;

const PASSWORD: &str = "an invented phrase";
const NOW: i64 = 1_800_000_000;

fn journal() -> Session {
    let mut s = Session::at(Mailbox::with_local_account("", ""), NOW, 0);
    let server = json!({"host": "127.0.0.1", "port": 1, "security": "none"});
    let a = s.run("account.add", &json!({"email": "ada@example.org", "incoming": server, "outgoing": server})).unwrap()["id"].clone();
    s.run("diary.setup", &json!({"account": a})).unwrap();
    s
}

fn body(s: &mut Session, entry: &Value) -> String {
    s.run("diary.get", &json!({"entry": entry})).unwrap()["versions"][0]["body"].as_str().unwrap().to_string()
}

/// The same mailbox as the next start has it.
fn restarted(s: &Session) -> Session {
    let kept = serde_json::to_string(&s.mailbox).unwrap();
    assert!(!kept.contains(PASSWORD));
    Session::at(serde_json::from_str(&kept).unwrap(), NOW, 0)
}

#[test]
fn a_password_hides_every_page_there_is_and_every_one_after() {
    let mut s = journal();
    let old = s.run("diary.save", &json!({"title": "Oldtitle", "text": "Oldwords"})).unwrap()["entry"].clone();
    // As if it were on the server.
    let id = s.mailbox.messages.values().next().unwrap().id;
    s.mailbox.message_mut(id).unwrap().uid = 4;
    assert_eq!(s.diary_lock(), DiaryLock::Off);
    assert!(s.open_diary("short").is_err());
    assert_eq!(s.diary_lock(), DiaryLock::Off);
    s.open_diary(PASSWORD).unwrap();
    assert_eq!(s.diary_lock(), DiaryLock::Open);
    assert!(s.run("edit.undo", &json!({})).is_err(), "no way back to the readable page");
    let new = s.run("diary.save", &json!({"text": "Newwords\n\nmore"})).unwrap()["entry"].clone();
    // The one the server has goes once the encrypted one is there.
    let account = s.mailbox.journal_account.unwrap();
    for m in s.mailbox.messages.values().filter(|m| m.uid == 0).map(|m| m.id).collect::<Vec<_>>() {
        s.mailbox.message_mut(m).unwrap().uid = u32::try_from(m).unwrap() + 100;
    }
    s.mailbox.tidy_diary(account);
    for m in s.mailbox.messages.values() {
        let all = format!("{} {} {:?}", m.subject, m.body.text, m.body.html);
        assert!(m.subject == "Journal" && !all.contains("words") && !all.contains("Oldtitle"), "{all}");
    }
    assert_eq!((body(&mut s, &old), body(&mut s, &new)), ("Oldwords".into(), "Newwords\n\nmore".into()));
    let found = s.run("diary.list", &json!({"query": "oldtitle"})).unwrap();
    assert_eq!((found["total"].as_u64(), found["entries"][0]["subject"].as_str()), (Some(1), Some("Oldtitle")));

    let mut s = restarted(&s);
    assert_eq!(s.diary_lock(), DiaryLock::Locked);
    let messages = s.mailbox.messages.len();
    assert!(s.run("diary.save", &json!({"text": "Readable"})).is_err(), "never written readable");
    assert!(s.run("diary.get", &json!({"entry": old})).is_err());
    assert_eq!(s.run("diary.list", &json!({})).unwrap()["entries"][0]["locked"], true);
    assert!(s.open_diary("another password").is_err());
    assert_eq!((s.diary_lock(), s.mailbox.messages.len()), (DiaryLock::Locked, messages));
    let rev = s.rev();
    s.open_diary(PASSWORD).unwrap();
    assert_eq!((body(&mut s, &old).as_str(), s.mailbox.messages.len(), s.rev()), ("Oldwords", messages, rev), "opening changes nothing");
}

#[test]
fn pages_of_two_passwords_become_pages_of_one() {
    let mut s = journal();
    s.open_diary(PASSWORD).unwrap();
    let a = s.run("diary.save", &json!({"text": "One"})).unwrap()["entry"].clone();
    // From another computer, where a journal was begun with another password.
    let mut other = journal();
    other.open_diary("quite another one").unwrap();
    let b = other.run("diary.save", &json!({"text": "Two"})).unwrap()["entry"].clone();
    let mut m = mailcraft_model::Message::clone(other.mailbox.messages.values().next().unwrap());
    (m.id, m.uid) = (0, 7);
    s.mailbox.add_message(m).unwrap();
    assert!(s.run("diary.get", &json!({"entry": b})).is_err());
    assert!(s.open_diary("neither of the two").is_err());
    assert_eq!(body(&mut s, &a), "One", "still open");
    s.open_diary("quite another one").unwrap();
    assert_eq!((body(&mut s, &a), body(&mut s, &b)), ("One".into(), "Two".into()));
    let mut s = restarted(&s);
    s.open_diary("quite another one").unwrap();
    assert_eq!(body(&mut s, &a), "One");
}

#[test]
fn a_journal_with_no_page_yet_stays_to_be_encrypted() {
    let mut s = journal();
    s.open_diary(PASSWORD).unwrap();
    let mut s = restarted(&s);
    assert_eq!(s.diary_lock(), DiaryLock::Unset);
    assert!(s.run("diary.save", &json!({"text": "x"})).is_err());
}
