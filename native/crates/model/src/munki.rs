// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: MunkiMail contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Local mail organisation. Folder identities and protocol flags stay untouched.
use crate::{FolderKind, Id, Mailbox, Message};
pub use munki_core::triage::{Destination, Headers, SenderVerdict, Suggestion, suggest};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum View {
    #[default]
    MeBox,
    Buffers,
    Feeds,
    Trails,
    Round2its,
    Asides,
}
impl View {
    pub const ALL: [Self; 6] = [Self::MeBox, Self::Buffers, Self::Feeds, Self::Trails, Self::Round2its, Self::Asides];
    pub fn label(self) -> &'static str {
        match self {
            Self::MeBox => "MeBox",
            Self::Buffers => "Buffers",
            Self::Feeds => "Feeds",
            Self::Trails => "Trails",
            Self::Round2its => "Round2its",
            Self::Asides => "Asides",
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LocalMessage {
    pub destination: Option<Destination>,
    pub reply_later: bool,
    pub set_aside: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    #[serde(deserialize_with = "read_senders")]
    pub senders: BTreeMap<String, SenderVerdict>,
    #[serde(deserialize_with = "crate::load_limit::capped_map")]
    pub messages: BTreeMap<Id, LocalMessage>,
}
pub fn sender_key(account: Id, email: &str) -> String {
    format!("{account}:{}", email.trim().to_lowercase())
}
impl State {
    pub fn destination(&self, m: &Message) -> Option<Destination> {
        if let Some(d) = self.messages.get(&m.id).and_then(|v| v.destination) {
            return Some(d);
        }
        match self.senders.get(&sender_key(m.account, &m.from.email)) {
            Some(SenderVerdict::Allow(d)) => Some(*d),
            Some(SenderVerdict::Dismiss) => None,
            None => Some(Destination::Screener),
        }
    }
    pub fn matches(&self, mb: &Mailbox, m: &Message, view: View, account: Option<Id>) -> bool {
        if account.is_some_and(|a| a != m.account) {
            return false;
        }
        let local = self.messages.get(&m.id);
        match view {
            View::Round2its => local.is_some_and(|v| v.reply_later),
            View::Asides => local.is_some_and(|v| v.set_aside),
            _ => {
                if !mb.folder(m.folder).is_some_and(|f| f.kind == FolderKind::Inbox) {
                    return false;
                }
                let wanted = match view {
                    View::MeBox => Destination::Imbox,
                    View::Buffers => Destination::Screener,
                    View::Feeds => Destination::Feed,
                    _ => Destination::PaperTrail,
                };
                self.destination(m) == Some(wanted)
            }
        }
    }
}
pub fn suggestion(m: &Message) -> Suggestion {
    let header = |name: &str| m.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str());
    suggest(Headers {
        from: &m.from.email,
        subject: &m.subject,
        has_list_header: header("List-Id").is_some() || header("List-Unsubscribe").is_some(),
        auto_submitted: header("Auto-Submitted").is_some_and(|v| !v.eq_ignore_ascii_case("no")),
        bulk_precedence: header("Precedence").is_some_and(|v| matches!(v.to_ascii_lowercase().as_str(), "bulk" | "list" | "junk")),
    })
}

fn read_senders<'de, D: serde::Deserializer<'de>>(d: D) -> Result<BTreeMap<String, SenderVerdict>, D::Error> {
    struct Visitor;
    impl<'de> serde::de::Visitor<'de> for Visitor {
        type Value = BTreeMap<String, SenderVerdict>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("bounded sender decisions")
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(self, mut a: A) -> Result<Self::Value, A::Error> {
            let mut out = BTreeMap::new();
            while let Some(key) = a.next_key::<String>()? {
                if out.len() >= 100_000 || key.len() > 512 {
                    return Err(serde::de::Error::custom("sender decisions exceed limit"));
                }
                out.insert(key, a.next_value()?);
            }
            Ok(out)
        }
    }
    d.deserialize_map(Visitor)
}
