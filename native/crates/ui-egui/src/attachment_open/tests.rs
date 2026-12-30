// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Opening an attachment from the window: what is opened, what is asked first, what is refused,
//! and the browser's download in its place (#126).

use std::sync::{Arc, Mutex};

use mailcraft_engine::Session;
use mailcraft_model::Attachment;
use serde_json::json;

use crate::{MailApp, Services};

/// Wednesday 2026-10-14 16:00 UTC.
const NOW: i64 = 1_791_993_600;

type Opened = Arc<Mutex<Vec<(String, Vec<u8>)>>>;

/// The sample mailbox with a message carrying `names`, and a host that notes what it is asked to
/// open. The message's id comes back too.
/// What a file of this name starts with, so that nothing is asked about it; "hello" for the rest.
fn content(name: &str) -> Vec<u8> {
    match name.rsplit('.').next() {
        Some("pdf") => b"%PDF-hello".to_vec(),
        Some("jpg") => b"\xff\xd8\xffhello".to_vec(),
        _ => b"hello".to_vec(),
    }
}

fn app(names: &[&str]) -> (MailApp, u64, Opened) {
    let mut app = MailApp::new(Session::at(mailcraft_engine::sample::mailbox(NOW, 0), NOW, 0), Services::default());
    app.autosave = false;
    let id = app.session.rows().first().map(|r| r.id).unwrap();
    let m = app.session.mailbox.message_mut(id).unwrap();
    m.attachments = names.iter().map(|n| Attachment::new(*n, "application/octet-stream", content(n))).collect();
    app.run("mail.select", json!({"id": id})).unwrap();
    let opened: Opened = Default::default();
    let sink = opened.clone();
    app.services.open_file = Some(Box::new(move |name, bytes| {
        sink.lock().unwrap().push((name.to_string(), bytes.to_vec()));
        Ok(())
    }));
    (app, id, opened)
}

#[test]
fn an_ordinary_file_is_opened_under_a_safe_name() {
    let (mut a, id, opened) = app(&["../../report.pdf"]);
    let r = a.run("mail.openAttachment", json!({"id": id, "index": 0})).unwrap();
    assert_eq!((r["name"].as_str(), r["opened"].as_bool()), (Some("report.pdf"), Some(true)));
    assert_eq!(*opened.lock().unwrap(), vec![("report.pdf".to_string(), content("report.pdf"))]);
}

#[test]
fn programs_and_scripts_are_refused_and_nothing_is_opened() {
    let (mut a, id, opened) = app(&["setup.exe", "invoice.pdf.js", "run.sh", "README"]);
    for index in 0..4 {
        let e = a.run("mail.openAttachment", json!({"id": id, "index": index})).unwrap_err();
        assert!(e.contains("doesn't open") && e.contains("Save As"), "{e}");
        // Said in a box, as the owner did it by hand.
        assert!(crate::refusal_worth_a_box("mail.openAttachment", &e));
    }
    // A script asking without the window's question is refused too.
    assert!(a.execute("mail.openAttachment", json!({"id": id, "index": 0})).is_err());
    assert!(opened.lock().unwrap().is_empty());
    // Saving them is still the owner's choice.
    assert!(a.execute("mail.saveAttachment", json!({"id": id, "index": 0})).is_ok());
}

#[test]
fn macros_and_web_pages_are_asked_about_first() {
    let (mut a, id, opened) = app(&["budget.xlsm", "page.html"]);
    for index in 0..2 {
        let r = a.run("mail.openAttachment", json!({"id": id, "index": index})).unwrap();
        assert_eq!(r["pending"], "confirm");
        let Some(crate::dialogs::Dialog::Confirm { ask, .. }) = &a.dialog else { panic!("no question") };
        assert_eq!(ask.title, "Opening Mail Attachment");
        a.dialog = None;
    }
    assert!(opened.lock().unwrap().is_empty());
    // Once the owner said yes, it opens.
    a.run("mail.openAttachment", json!({"id": id, "index": 0, "confirmed": true})).unwrap();
    assert_eq!(opened.lock().unwrap().len(), 1);
}

#[test]
fn the_browser_downloads_instead_and_nothing_breaks_without_a_host() {
    let (mut a, id, _) = app(&["photo.jpg"]);
    a.services.open_file = None;
    // No host at all: said, not crashed.
    let e = a.run("mail.openAttachment", json!({"id": id, "index": 0})).unwrap_err();
    assert!(e.contains("Save As"), "{e}");
    let got: Opened = Default::default();
    let sink = got.clone();
    a.services.download = Some(Box::new(move |name, bytes| {
        sink.lock().unwrap().push((name.to_string(), bytes.to_vec()));
        Ok(())
    }));
    let r = a.run("mail.openAttachment", json!({"id": id, "index": 0})).unwrap();
    assert_eq!(r["downloaded"], true);
    assert_eq!(got.lock().unwrap().len(), 1);
}

#[test]
fn junk_params_are_refused() {
    let (mut a, id, opened) = app(&["report.pdf"]);
    for p in [
        json!({}),
        json!({"id": id}),
        json!({"id": id, "index": 7}),
        json!({"id": id, "index": -1}),
        json!({"id": id, "index": u64::MAX}),
        json!({"id": u64::MAX, "index": 0}),
        json!({"id": "x", "index": "y"}),
        json!(null),
        json!([1, 2]),
    ] {
        let _ = a.run("mail.openAttachment", p.clone());
        let _ = a.execute("mail.openAttachment", p);
    }
    assert!(opened.lock().unwrap().is_empty());
}

#[test]
fn a_file_that_is_not_what_its_name_says_is_asked_about() {
    // "hello" in both: no zip, and a text may hold anything.
    let (mut a, id, opened) = app(&["letter.docx", "notes.txt"]);
    let r = a.run("mail.openAttachment", json!({"id": id, "index": 0})).unwrap();
    assert_eq!(r["pending"], "confirm");
    let Some(crate::dialogs::Dialog::Confirm { ask, .. }) = &a.dialog else { panic!("no question") };
    assert_eq!(ask.title, "Suspicious File Detected");
    assert!(ask.text.contains("letter.docx"), "{}", ask.text);
    a.dialog = None;
    assert!(opened.lock().unwrap().is_empty());
    a.run("mail.openAttachment", json!({"id": id, "index": 1})).unwrap();
    a.run("mail.openAttachment", json!({"id": id, "index": 0, "confirmed": true})).unwrap();
    assert_eq!(opened.lock().unwrap().len(), 2);
}

/// Where Wine may be, a disguised Windows program goes to the host, which refuses it, without a
/// question that would promise to open it.
#[test]
#[cfg(all(unix, not(target_os = "macos")))]
fn a_disguised_windows_program_is_not_offered_to_be_opened() {
    let (mut a, id, _) = app(&["report.pdf"]);
    let m = a.session.mailbox.message_mut(id).unwrap();
    m.attachments = vec![Attachment::new("report.pdf", "application/pdf", b"MZ\x90\0\x03\0".to_vec())];
    assert!(super::question(&a, &json!({"id": id, "index": 0})).is_none());
}
