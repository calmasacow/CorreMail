// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: MunkiMail contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Local organisation commands. No moves, protocol flags, categories or server rules.
use super::bad;
use crate::{CmdResult, CommandSpec, Module, Session, p};
use mailcraft_model::munki::{Destination, SenderVerdict, View, sender_key};
use serde_json::{Value, json};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("munki.view", "MunkiMail View", "Navigation", view)
            .reads()
            .params(r#"{"view":"me_box"|"buffers"|"feeds"|"trails"|"round2its"|"asides","account"?:number|null}"#),
        CommandSpec::new("munki.screen", "Screen Sender", "Mail", screen)
            .params(r#"{"id":number,"destination":"imbox"|"screener"|"feed"|"paper_trail"|"dismiss"} — local, account-specific sender decision"#),
        CommandSpec::new("munki.route", "File Locally", "Mail", route)
            .params(r#"{"id":number,"destination":"imbox"|"feed"|"paper_trail"|"screener"}"#),
        CommandSpec::new("munki.stack", "Set Local Stack", "Mail", stack).params(r#"{"id":number,"stack":"reply_later"|"set_aside","value"?:bool}"#),
    ]
}
fn view(s: &mut Session, v: &Value) -> CmdResult {
    let view: View =
        serde_json::from_value(v.get("view").cloned().ok_or_else(|| bad("view is required"))?).map_err(|_| bad("unknown MunkiMail view"))?;
    let account = if v.get("account").is_none_or(Value::is_null) { None } else { p::id_strict(v, "account")? };
    if account.is_some_and(|a| !s.mailbox.accounts.iter().any(|i| i.id == a)) {
        return Err(bad("account does not exist"));
    }
    s.view.munki = Some(view);
    s.view.munki_account = account;
    s.view.module = Module::Mail;
    s.view.gmail = None;
    s.view.search.clear();
    s.sel.messages.clear();
    Ok(json!({"view":view,"account":account}))
}
fn id(s: &Session, v: &Value) -> Result<u64, crate::CmdError> {
    let id = p::id_strict(v, "id")?.ok_or_else(|| bad("id is required"))?;
    if s.mailbox.message(id).is_none() {
        return Err(bad("message does not exist"));
    }
    Ok(id)
}
fn destination(v: &Value) -> Result<Destination, crate::CmdError> {
    serde_json::from_value(v.get("destination").cloned().ok_or_else(|| bad("destination is required"))?).map_err(|_| bad("unknown destination"))
}
fn screen(s: &mut Session, v: &Value) -> CmdResult {
    let id = id(s, v)?;
    let m = s.mailbox.message(id).ok_or_else(|| bad("message does not exist"))?;
    let key = sender_key(m.account, &m.from.email);
    if key.len() > 512 || (s.mailbox.munki.senders.len() >= 100_000 && !s.mailbox.munki.senders.contains_key(&key)) {
        return Err(bad("sender decisions exceed limit"));
    }
    if m.from.email.is_empty() {
        return Err(bad("sender has no email address"));
    }
    let decision =
        if v.get("destination").and_then(Value::as_str) == Some("dismiss") { SenderVerdict::Dismiss } else { SenderVerdict::Allow(destination(v)?) };
    s.mailbox.munki.senders.insert(key, decision);
    Ok(json!({"id":id,"decision":decision}))
}
fn route(s: &mut Session, v: &Value) -> CmdResult {
    let id = id(s, v)?;
    let d = destination(v)?;
    s.mailbox.munki.messages.entry(id).or_default().destination = Some(d);
    Ok(json!({"id":id,"destination":d}))
}
fn stack(s: &mut Session, v: &Value) -> CmdResult {
    let id = id(s, v)?;
    let name = p::req_str(v, "stack")?;
    if !matches!(name, "reply_later" | "set_aside") {
        return Err(bad("unknown stack"));
    }
    if v.get("value").is_some_and(|v| !v.is_boolean()) {
        return Err(bad("value must be true or false"));
    }
    let local = s.mailbox.munki.messages.entry(id).or_default();
    let flag = if name == "reply_later" { &mut local.reply_later } else { &mut local.set_aside };
    *flag = p::bool(v, "value").unwrap_or(!*flag);
    Ok(json!({"id":id,"value":*flag}))
}
