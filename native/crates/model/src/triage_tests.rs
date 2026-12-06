// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
use crate::triage::*;

fn h<'a>(from: &'a str, subject: &'a str) -> Headers<'a> {
    Headers { from, subject, ..Default::default() }
}

#[test]
fn plain_human_mail_reaches_imbox() {
    assert_eq!(suggest(h("jane@example.com", "lunch thursday?")).destination, Destination::Imbox);
}

#[test]
fn receipts_beat_list_headers() {
    // A shipping notice carries List-Unsubscribe but is paperwork,
    // not a newsletter. Regression guard on the ordering in suggest().
    let hs = Headers { has_list_header: true, ..h("ship@store.example", "Your order has shipped!") };
    assert_eq!(suggest(hs).destination, Destination::PaperTrail);
}

#[test]
fn newsletters_go_to_feed() {
    let hs = Headers { has_list_header: true, ..h("news@substack.example", "This week in Rust") };
    assert_eq!(suggest(hs).destination, Destination::Feed);
}

#[test]
fn noreply_never_reaches_imbox() {
    for lp in ["no-reply", "noreply", "donotreply", "do-not-reply", "bounce", "mailer-daemon", "postmaster"] {
        let from = format!("{lp}@bank.example");
        let got = suggest(h(&from, "hello")).destination;
        assert_ne!(got, Destination::Imbox, "{from} was routed to Imbox");
    }
}
