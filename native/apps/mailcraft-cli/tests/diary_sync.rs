// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: Corre contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
//! The journal between two computers: two sessions on one in-process fake IMAP server, with
//! `mailcraft-net` in between. Nothing leaves this machine; every word is invented.
#![cfg(not(target_arch = "wasm32"))]
#![allow(dead_code)]

#[path = "../../../crates/net/src/fake.rs"]
mod fake;

use fake::{Fake, FakeImap, FakeMailbox, ImapWorld};
use mailcraft_engine::Session;
use mailcraft_engine::cmd::account::{apply_sync, sync_request};
use mailcraft_model::{Id, Mailbox};
use serde_json::{Value, json};

const PASSWORD: &str = "hunter2";

fn server(uidplus: bool) -> FakeImap {
    let mailbox = |raw: &str, flags: &str, uid_validity| FakeMailbox {
        raw: raw.into(),
        flags: flags.into(),
        uid_validity,
        messages: Vec::new(),
        refuse_open: false,
        next_uid: 0,
    };
    Fake::imap(ImapWorld {
        user: "ada@example.org".into(),
        password: PASSWORD.into(),
        can_move: true,
        uidplus,
        mailboxes: vec![mailbox("INBOX", "\\HasNoChildren", 11), mailbox("Trash", "\\HasNoChildren \\Trash", 12)],
        ..Default::default()
    })
}

struct Computer {
    s: Session,
    account: Id,
}

impl Computer {
    fn new(imap: &FakeImap) -> Computer {
        let mut s = Session::at(Mailbox::with_local_account("", ""), 1_800_000_000, 0);
        let host = |port: u16| json!({"host": "127.0.0.1", "port": port, "security": "none"});
        let account = s.run("account.add", &json!({"email": "ada@example.org", "incoming": host(imap.port), "outgoing": host(1)})).unwrap()["id"]
            .as_u64()
            .unwrap();
        s.run("diary.setup", &json!({"account": account})).unwrap();
        Computer { s, account }
    }
    fn sync(&mut self) -> Vec<String> {
        let mut request = sync_request(&self.s, self.account).unwrap();
        request.password = PASSWORD.into();
        let result = mailcraft_net::sync(&request);
        let errors = result.errors.clone();
        apply_sync(&mut self.s, result).unwrap();
        errors
    }
    fn ok(&mut self) {
        assert_eq!(self.sync(), Vec::<String>::new());
    }
    fn run(&mut self, id: &str, v: Value) -> Value {
        self.s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"))
    }
    fn write(&mut self, text: &str) -> Value {
        self.run("diary.save", json!({"text": text}))["entry"].clone()
    }
    fn edit(&mut self, entry: &Value, text: &str) {
        self.run("diary.save", json!({"entry": entry, "text": text}));
    }
    /// What the entry says, each version, and its state.
    fn says(&mut self, entry: &Value) -> (Vec<String>, String) {
        let got = self.run("diary.get", json!({"entry": entry}));
        let mut all: Vec<String> = got["versions"].as_array().unwrap().iter().map(|v| v["body"].as_str().unwrap().to_string()).collect();
        all.sort();
        (all, got["state"].as_str().unwrap().to_string())
    }
}

fn one(text: &str) -> (Vec<String>, String) {
    (vec![text.to_string()], "synced".to_string())
}

fn there(imap: &FakeImap) -> usize {
    imap.world().mailbox("Journal").messages.iter().filter(|m| !m.has("\\Deleted")).count()
}

#[test]
fn an_entry_goes_both_ways_and_one_copy_is_left() {
    for uidplus in [true, false] {
        let imap = server(uidplus);
        let (mut a, mut b) = (Computer::new(&imap), Computer::new(&imap));
        let text = "Grüße from the *ridge*.  \n\n- tea\n- a very long line ".to_string() + &"and on ".repeat(200) + "end\n\n    From here";
        let entry = a.write(&text);
        a.ok();
        b.ok();
        b.ok();
        assert_eq!(b.says(&entry), one(&text), "uidplus {uidplus}");
        b.edit(&entry, "Changed on B");
        for _ in 0..3 {
            b.ok();
            a.ok();
        }
        assert_eq!((a.says(&entry), b.says(&entry)), (one("Changed on B"), one("Changed on B")));
        assert_eq!(there(&imap), 1, "uidplus {uidplus}");
        for c in [&a, &b] {
            let named = c.s.mailbox.folders.iter().filter(|f| f.name.starts_with("Journal")).count();
            assert_eq!(named, 1, "one Journal folder, whoever made it");
        }
        a.run("diary.delete", json!({"entry": entry}));
        for _ in 0..2 {
            a.ok();
            b.ok();
        }
        assert_eq!((there(&imap), b.run("diary.list", json!({}))["total"].as_u64()), (0, Some(0)));
    }
}

#[test]
fn changed_on_both_nothing_is_lost_until_the_owner_says() {
    let imap = server(true);
    let (mut a, mut b) = (Computer::new(&imap), Computer::new(&imap));
    let entry = a.write("First");
    a.ok();
    b.ok();
    a.edit(&entry, "On A");
    b.edit(&entry, "On B");
    for _ in 0..3 {
        a.ok();
        b.ok();
    }
    let both = (vec!["On A".to_string(), "On B".to_string()], "conflict".to_string());
    assert_eq!((a.says(&entry), b.says(&entry)), (both.clone(), both));
    a.run("diary.resolve", json!({"entry": entry, "keep": "both"}));
    for _ in 0..3 {
        a.ok();
        b.ok();
    }
    assert_eq!((b.run("diary.list", json!({}))["total"].as_u64(), there(&imap)), (Some(2), 2));
    assert_eq!(b.says(&entry).0.len(), 1);
}

#[test]
fn a_failed_upload_keeps_the_old_text_and_is_tried_again() {
    let imap = server(true);
    let mut a = Computer::new(&imap);
    let entry = a.write("First");
    a.ok();
    a.edit(&entry, "Second");
    imap.world().refuse.push("APPEND".into());
    assert!(!a.sync().is_empty());
    assert_eq!(there(&imap), 1);
    assert_eq!(a.says(&entry), (vec!["Second".into()], "waiting".into()));
    imap.world().refuse.clear();
    // Taken by the server, and the answer lost.
    imap.world().hang_up_after = Some("APPEND".into());
    a.sync();
    imap.world().hang_up_after = None;
    a.edit(&entry, "Third");
    for _ in 0..4 {
        a.ok();
    }
    assert_eq!((a.says(&entry), there(&imap)), (one("Third"), 1));
}

#[test]
fn every_entry_comes_down_whatever_the_limit() {
    let imap = server(true);
    let mut a = Computer::new(&imap);
    for n in 0..12 {
        a.write(&format!("Day {n}"));
    }
    a.ok();
    let mut b = Computer::new(&imap);
    b.s.prefs.sync_limit = 5;
    b.ok();
    b.ok();
    assert_eq!(b.run("diary.list", json!({}))["total"], 12);
}

#[test]
fn an_encrypted_journal_opens_on_the_other_computer_with_its_password() {
    use mailcraft_engine::cmd::diary_lock::DiaryLock;
    const PHRASE: &str = "an invented phrase";
    let imap = server(true);
    let (mut a, mut b) = (Computer::new(&imap), Computer::new(&imap));
    let entry = a.write("Readable words");
    a.ok();
    b.ok();
    a.s.open_diary(PHRASE).unwrap();
    for _ in 0..3 {
        a.ok();
        b.ok();
    }
    let on_server = |imap: &FakeImap| {
        let mut world = imap.world();
        let left = world.mailbox("Journal").messages.iter().filter(|m| !m.has("\\Deleted"));
        left.map(|m| String::from_utf8_lossy(&m.body).into_owned()).collect::<Vec<String>>()
    };
    let raw = on_server(&imap);
    assert!(raw.len() == 1 && raw[0].contains("BEGIN PGP MESSAGE") && !raw[0].contains("Readable"), "{raw:?}");
    assert_eq!(b.s.diary_lock(), DiaryLock::Locked);
    b.s.open_diary(PHRASE).unwrap();
    assert_eq!(b.says(&entry), one("Readable words"));
    let long = "Grüße from the ridge.\n\n    From here ".to_string() + &"and on ".repeat(3000) + "end";
    b.edit(&entry, &long);
    for _ in 0..3 {
        b.ok();
        a.ok();
    }
    assert_eq!((a.says(&entry), there(&imap)), (one(&long), 1));
    assert!(!on_server(&imap)[0].contains("ridge"));
}
