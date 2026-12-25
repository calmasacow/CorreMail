// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: Corre contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
//! The owner's journal: each entry an ordinary message in a `Journal` folder of one IMAP account,
//! so that the account's own synchronisation carries it between computers.
//!
//! A message can't be changed on an IMAP server, so an edit is a new message, a *revision*. The
//! `Message-ID` says which entry it is of, and `References` which revisions it replaces. What no
//! other revision replaces is the entry as it is; two of those are an edit made on two computers.
//! Everything read here may have been written by anybody: it is matched, never trusted.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{BuildHasher, Hasher};

use crate::{AccountKind, FolderKind, Id, Mailbox, Message, Queued};

/// What the folder is called, here and on the server.
pub const FOLDER: &str = "Journal";
/// Most earlier revisions one names.
pub const MAX_REFERENCES: usize = 50;
const PREFIX: &str = "corre-journal.";
const DOMAIN: &str = "@corre.invalid";
/// Of a revision encrypted with the owner's password: a Corre that can't read one leaves it alone.
const SEALED: &str = "@sealed.corre.invalid";
const TOKEN: usize = 32;

fn is_token(s: &str) -> bool {
    s.len() == TOKEN && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// 128 bits nobody else has, as an entry or a revision is named by.
pub fn token(salt: u64) -> String {
    // Each `RandomState` is keyed by the system's random bits.
    let half = |n: u64| {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(salt);
        h.write_u64(n);
        h.finish()
    };
    format!("{:016x}{:016x}", half(1), half(2))
}

/// The `Message-ID` of a new revision of `entry`, encrypted (`sealed`) or not.
pub fn revision_id(entry: &str, salt: u64, sealed: bool) -> String {
    format!("{PREFIX}{entry}.{}{}", token(salt), if sealed { SEALED } else { DOMAIN })
}

/// Whether a `Message-ID` names an encrypted revision.
pub fn is_sealed(message_id: &str) -> bool {
    message_id.ends_with(SEALED) && entry_of(message_id).is_some()
}

/// The entry a `Message-ID` names a revision of.
pub fn entry_of(message_id: &str) -> Option<&str> {
    let (entry, nonce) = {
        let rest = message_id.strip_prefix(PREFIX)?;
        rest.strip_suffix(DOMAIN).or_else(|| rest.strip_suffix(SEALED))?.split_once('.')?
    };
    (is_token(entry) && is_token(nonce)).then_some(entry)
}

/// One entry, as the folder has it.
#[derive(Debug)]
pub struct Entry<'a> {
    pub key: &'a str,
    /// What the entry says now: one, or several when it was changed on two computers.
    pub heads: Vec<&'a Message>,
    /// Revisions a head replaces, each with whether such a head is on the server.
    pub replaced: Vec<(&'a Message, bool)>,
}

/// The entries among `messages`; what isn't a revision is left out.
pub fn entries<'a>(messages: impl Iterator<Item = &'a Message>) -> Vec<Entry<'a>> {
    let mut by_key: BTreeMap<&str, Vec<&Message>> = BTreeMap::new();
    for m in messages {
        if let Some(key) = entry_of(&m.message_id) {
            by_key.entry(key).or_default().push(m);
        }
    }
    by_key.into_iter().map(|(key, revisions)| entry(key, revisions)).collect()
}

fn entry<'a>(key: &'a str, mut revisions: Vec<&'a Message>) -> Entry<'a> {
    revisions.sort_by_key(|m| m.id);
    // By id: a revision whose upload was answered late may be here twice.
    let mut by_id: HashMap<&str, Vec<&Message>> = HashMap::new();
    for m in &revisions {
        by_id.entry(m.message_id.as_str()).or_default().push(m);
    }
    let names = |id: &str| -> Vec<&'a str> {
        by_id.get(id).into_iter().flatten().flat_map(|m| m.references.iter().map(String::as_str)).filter(|r| *r != id).collect()
    };
    let named: HashSet<&str> = by_id.keys().flat_map(|id| names(id)).collect();
    // Everything the revision `from` replaces, by its own word and that of those it replaces.
    let reach = |from: &'a str, seen: &mut HashSet<&'a str>| {
        let mut next = vec![from];
        while let Some(id) = next.pop() {
            for r in names(id) {
                if r != from && by_id.contains_key(r) && seen.insert(r) {
                    next.push(r);
                }
            }
        }
    };
    let on_server = |id: &str| by_id.get(id).into_iter().flatten().any(|m| m.uid != 0);
    let (mut heads, mut gone, mut gone_there) = (Vec::new(), HashSet::new(), HashSet::new());
    let mut taken = HashSet::new();
    // Those nothing replaces first; then any left over, which only name each other in a ring:
    // nothing is taken for replaced on the word of what isn't shown.
    let (first, rest): (Vec<&Message>, Vec<&Message>) = revisions.iter().copied().partition(|m| !named.contains(m.message_id.as_str()));
    for m in first {
        if taken.insert(m.message_id.as_str()) {
            heads.push(m);
            reach(&m.message_id, &mut gone);
            if on_server(&m.message_id) {
                reach(&m.message_id, &mut gone_there);
            }
        }
    }
    for m in rest {
        if !gone.contains(m.message_id.as_str()) && taken.insert(m.message_id.as_str()) {
            heads.push(m);
        }
    }
    let replaced =
        revisions.iter().filter(|m| gone.contains(m.message_id.as_str())).map(|m| (*m, gone_there.contains(m.message_id.as_str()))).collect();
    Entry { key, heads, replaced }
}

impl Mailbox {
    /// The account the journal is kept in, while it is one that can keep it.
    pub fn diary_account(&self) -> Option<Id> {
        self.journal_account.filter(|a| self.keeps_diary(*a))
    }

    pub fn keeps_diary(&self, account: Id) -> bool {
        self.account(account).is_some_and(|a| a.kind == AccountKind::Imap)
    }

    /// The journal's folder in `account`: at the top, or in the Inbox, where some servers keep
    /// every folder; the one the server has before one that is only here.
    pub fn diary_folder(&self, account: Id) -> Option<Id> {
        let inbox = self.folder_of_kind(account, FolderKind::Inbox);
        self.folders
            .iter()
            .filter(|f| f.account == account && f.kind == FolderKind::Custom && f.name.eq_ignore_ascii_case(FOLDER))
            .filter(|f| f.parent.is_none() || f.parent == inbox)
            .min_by_key(|f| (f.remote.is_empty(), f.parent.is_some(), f.id))
            .map(|f| f.id)
    }

    /// The journal's entries, in no order.
    pub fn diary_entries(&self) -> Vec<Entry<'_>> {
        let folder = self.diary_account().and_then(|a| self.diary_folder(a));
        folder.map(|f| entries(self.messages_in(f).map(|m| m.as_ref()))).unwrap_or_default()
    }

    /// Whether the journal is encrypted: the owner said so here, or a page of it is. Nothing is
    /// written to such a journal unencrypted.
    pub fn diary_sealed(&self) -> bool {
        let folder = self.diary_account().and_then(|a| self.diary_folder(a));
        self.journal_sealed || folder.is_some_and(|f| self.messages_in(f).any(|m| is_sealed(&m.message_id)))
    }

    /// Have the account's next Send/Receive put revision `id` on the server. One the server won't
    /// take stays where it is.
    pub fn place_diary(&mut self, id: Id) {
        let Some(folder) = self.message(id).map(|m| m.folder) else { return };
        self.place_again(id);
        for q in &mut self.queued {
            if let Queued::PlaceMessage { message, from, .. } = q
                && *message == id
            {
                *from = Some(folder);
            }
        }
    }

    /// After a Send/Receive: revisions replaced by one the server has go, there too, and what
    /// didn't reach the server is to be tried again. Until the new one is on the server the old
    /// one stays, whatever becomes of the upload.
    pub fn tidy_diary(&mut self, account: Id) -> bool {
        if self.diary_account() != Some(account) {
            return false;
        }
        let (mut gone, mut waiting) = (Vec::new(), Vec::new());
        for e in self.diary_entries() {
            gone.extend(e.replaced.iter().filter(|(_, safe)| *safe).map(|(m, _)| m.id));
            waiting.extend(e.heads.iter().filter(|m| m.uid == 0 && m.synced.is_none()).map(|m| m.id));
        }
        let changed = !gone.is_empty() || !waiting.is_empty();
        for id in gone {
            let _ = self.remove_message(id);
        }
        for id in waiting {
            self.place_diary(id);
        }
        changed
    }
}
