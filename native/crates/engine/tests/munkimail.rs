// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: MunkiMail contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Synthetic accounts only. Special views must never change outgoing sync requests.
use mailcraft_engine::cmd::account::{apply_sync, sync_request};
use mailcraft_engine::{Session, list};
use mailcraft_model::sync::{FolderDelta, SyncResult};
use mailcraft_model::{Address, FolderKind, Message};
use serde_json::json;

fn account(s: &mut Session, email: &str) -> u64 {
    s.run("account.add", &json!({"email":email,"incoming":{"host":"imap.example.org"},"outgoing":{"host":"smtp.example.org"}})).unwrap()["id"]
        .as_u64()
        .unwrap()
}
fn deliver(s: &mut Session, account: u64, uid: u32, subject: &str) -> u64 {
    apply_sync(
        s,
        SyncResult {
            account,
            folders: vec![FolderDelta {
                remote: "INBOX".into(),
                kind: FolderKind::Inbox,
                uid_validity: 7,
                uid_seen: uid,
                complete: true,
                new: vec![Message {
                    uid,
                    message_id: format!("{account}-{uid}@example.org"),
                    from: Address::new("Sender", "sender@example.org"),
                    subject: subject.into(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        },
    )
    .unwrap();
    s.mailbox.messages.values().find(|m| m.account == account && m.uid == uid).unwrap().id
}
fn view(s: &mut Session, name: &str, account: Option<u64>) -> Vec<u64> {
    s.run("munki.view", &json!({"view":name,"account":account})).unwrap();
    list::rows(s).into_iter().flat_map(|r| r.members).collect()
}
#[test]
fn screening_stacks_scope_persistence_and_undo_are_local() {
    let mut s = Session::empty();
    let a = account(&mut s, "one@example.org");
    let b = account(&mut s, "two@example.org");
    let first = deliver(&mut s, a, 1, "Invoice 123");
    let other = deliver(&mut s, b, 1, "Hello");
    let request = serde_json::to_value(sync_request(&s, a).unwrap()).unwrap();
    let messages = s.mailbox.messages.clone();
    let folders = s.mailbox.folders.clone();
    assert_eq!(view(&mut s, "buffers", None).len(), 2);
    s.run("munki.screen", &json!({"id":first,"destination":"paper_trail"})).unwrap();
    assert_eq!(view(&mut s, "trails", None), vec![first]);
    assert_eq!(view(&mut s, "buffers", None), vec![other], "same sender, separate account decisions");
    assert!(view(&mut s, "trails", Some(b)).is_empty());
    s.run("munki.stack", &json!({"id":first,"stack":"reply_later","value":true})).unwrap();
    s.run("munki.stack", &json!({"id":first,"stack":"set_aside","value":true})).unwrap();
    assert_eq!(view(&mut s, "round2its", None), vec![first]);
    assert_eq!(view(&mut s, "asides", None), vec![first]);
    assert_eq!(s.mailbox.messages, messages);
    assert_eq!(s.mailbox.folders, folders);
    assert_eq!(serde_json::to_value(sync_request(&s, a).unwrap()).unwrap(), request);
    let bytes = mailcraft_engine::io::write_mailbox(&s.mailbox).unwrap();
    let mb = mailcraft_engine::io::read_mailbox(&bytes).unwrap();
    assert_eq!(mb.munki, s.mailbox.munki);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mailbox.mailcraft");
    mailcraft_engine::store::save(&path, &s.mailbox).unwrap();
    assert_eq!(mailcraft_engine::store::open(&path).unwrap().mailbox.munki, s.mailbox.munki);
    s.run("edit.undo", &json!({})).unwrap();
    assert!(view(&mut s, "asides", None).is_empty());
    assert_eq!(view(&mut s, "round2its", None), vec![first]);
    s.run("munki.screen", &json!({"id":first,"destination":"dismiss"})).unwrap();
    assert!(view(&mut s, "trails", None).is_empty());
    assert!(s.mailbox.message(first).is_some(), "dismiss never deletes");
    let inbox = s.mailbox.folder_of_kind(a, FolderKind::Inbox).unwrap();
    s.run("folder.select", &json!({"id":inbox})).unwrap();
    assert!(s.view.munki.is_none());
    assert!(list::rows(&s).iter().any(|r| r.members.contains(&first)));
}
#[test]
fn view_and_metadata_reject_invalid_input_without_changes() {
    let mut s = Session::empty();
    let a = account(&mut s, "one@example.org");
    let first = deliver(&mut s, a, 1, "Hello");
    for (cmd, value) in [
        ("munki.view", json!({"view":"bad"})),
        ("munki.view", json!({"view":"me_box","account":9999})),
        ("munki.stack", json!({"id":first,"stack":"bad"})),
        ("munki.screen", json!({"id":first,"destination":"bad"})),
        ("munki.route", json!({"id":9999,"destination":"imbox"})),
    ] {
        let before = s.mailbox.clone();
        assert!(s.run(cmd, &value).is_err());
        assert_eq!(s.mailbox, before);
    }
}
#[test]
fn vault_roundtrip_conflicts_links_and_settings_preservation() {
    use mailcraft_engine::vault::Vault;
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join(".obsidian")).unwrap();
    std::fs::write(dir.path().join(".obsidian/app.json"), b"keep exactly").unwrap();
    std::fs::create_dir(dir.path().join("Projects")).unwrap();
    std::fs::write(dir.path().join("Home.md"), "---\ntags: [work]\n---\n# Home\n[[Projects/Plan#Next|the plan]]").unwrap();
    std::fs::write(dir.path().join("Projects/Plan.md"), "# Plan\n[[Home]]").unwrap();
    let mut vault = Vault::open(dir.path()).unwrap();
    assert_eq!(vault.notes.len(), 2);
    assert_eq!(vault.resolve("Home.md", "Projects/Plan#Next|the plan").unwrap(), "Projects/Plan.md");
    assert_eq!(vault.backlinks("Home.md").unwrap(), vec!["Projects/Plan.md"]);
    assert_eq!(vault.search("the plan").unwrap(), vec!["Home.md"]);
    let text = vault.read("Home.md").unwrap();
    vault.save("Home.md", &format!("{text}\nMore"), &text).unwrap();
    assert!(vault.save("Home.md", "overwrite", "stale").is_err());
    assert!(vault.read("../elsewhere.md").is_err());
    assert!(vault.create(".obsidian/hidden.md", "bad").is_err());
    assert!(vault.create("Home.md", "overwrite").is_err());
    assert_eq!(std::fs::read(dir.path().join(".obsidian/app.json")).unwrap(), b"keep exactly");
    vault.create("Projects/New.md", "[[Home]]").unwrap();
    assert_eq!(vault.notes.len(), 3);
    // Concurrent edits by Obsidian are left untouched.
    let old = vault.read("Projects/New.md").unwrap();
    std::fs::write(dir.path().join("Projects/New.md"), "External edit").unwrap();
    assert!(vault.save("Projects/New.md", "Local edit", &old).is_err());
    assert_eq!(vault.read("Projects/New.md").unwrap(), "External edit");
    std::fs::write(dir.path().join("Projects/Other.md"), "").unwrap();
    std::fs::write(dir.path().join("Other.md"), "").unwrap();
    vault.refresh().unwrap();
    assert_eq!(vault.resolve("Projects/New.md", "Other").unwrap(), "Projects/Other.md");
}
#[cfg(unix)]
#[test]
fn vault_never_follows_links_or_overwrites_outside_files() {
    use mailcraft_engine::vault::Vault;
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("Private.md"), "Untouched").unwrap();
    std::os::unix::fs::symlink(outside.path(), dir.path().join("Linked")).unwrap();
    std::os::unix::fs::symlink(outside.path().join("Private.md"), dir.path().join("Shortcut.md")).unwrap();
    let mut vault = Vault::open(dir.path()).unwrap();
    assert!(vault.notes.is_empty());
    assert!(vault.read("Shortcut.md").is_err());
    assert!(vault.create("Linked/Private.md", "overwrite").is_err());
    assert!(vault.save("Shortcut.md", "overwrite", "Untouched").is_err());
    assert_eq!(std::fs::read_to_string(outside.path().join("Private.md")).unwrap(), "Untouched");
}

#[test]
fn sender_can_be_reclassified_for_existing_and_future_mail_in_one_account() {
    let mut s = Session::empty();
    let a = account(&mut s, "one@example.org");
    let b = account(&mut s, "two@example.org");
    let first = deliver(&mut s, a, 1, "First");
    let second = deliver(&mut s, a, 2, "Second");
    let other = deliver(&mut s, b, 1, "Other account");
    let request = serde_json::to_value(sync_request(&s, a).unwrap()).unwrap();
    s.run("munki.screen", &json!({"id":first,"destination":"imbox"})).unwrap();
    assert_eq!(view(&mut s, "me_box", None).len(), 2);
    s.run("munki.screen", &json!({"id":second,"destination":"feed"})).unwrap();
    assert!(view(&mut s, "me_box", None).is_empty());
    let feeds = view(&mut s, "feeds", None);
    assert!(feeds.contains(&first) && feeds.contains(&second));
    assert_eq!(view(&mut s, "buffers", None), vec![other]);
    assert_eq!(serde_json::to_value(sync_request(&s, a).unwrap()).unwrap(), request);
    let future = deliver(&mut s, a, 3, "Future");
    assert!(view(&mut s, "feeds", None).contains(&future));
    s.run("munki.screen", &json!({"id":first,"destination":"screener"})).unwrap();
    assert!(view(&mut s, "feeds", None).is_empty());
    assert_eq!(view(&mut s, "buffers", Some(a)).len(), 3);
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(view(&mut s, "feeds", Some(a)).len(), 3);
}
