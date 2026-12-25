// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: Corre contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
//! The journal's password (`mailcraft_openpgp::password`). It is given by the window alone, to
//! [`Session::open_diary`]: no command takes it, and nothing of it is saved with the mailbox.
//! An encrypted page's text is its title's line and then what it says; its subject says neither.

use std::sync::Arc;

use mailcraft_model::diary::is_sealed;
use mailcraft_model::{Id, Message};
use mailcraft_openpgp::password::{Error, Sealer};

use super::diary::{Page, page, write};
use super::fail;
use crate::{CmdError, Session};

/// Fewest characters of a new password: whoever has the pages can try passwords at leisure.
pub const MIN_PASSWORD: usize = 8;

/// How the journal stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiaryLock {
    /// Not encrypted.
    Off,
    /// To be encrypted, with no page yet that a password could be checked against.
    Unset,
    /// Encrypted, and the password hasn't been given.
    Locked,
    /// Encrypted, and open until the program closes.
    Open,
}

/// An encrypted message's armoured text.
fn sealed_text(s: &Session, id: Id) -> Option<String> {
    s.loaded_message_where(id, |_| false).ok().map(|m| m.body.text.clone())
}

pub(super) fn open(s: &Session, m: &Message) -> Result<(String, String), CmdError> {
    let sealer = s.diary_sealer.as_ref().ok_or_else(|| fail("the journal is locked: open it with its password in Corre"))?;
    let whole = s.loaded_message_where(m.id, |_| false)?;
    let text = sealer.open(&whole.body.text).map_err(|e| match e {
        Error::WrongPassword => fail("this journal page was encrypted with another password"),
        _ => fail("this journal page is damaged"),
    })?;
    let (title, text) = text.split_once('\n').unwrap_or((&text, ""));
    Ok((title.to_string(), text.to_string()))
}

/// What encrypts a page about to be written; `None` when the journal isn't encrypted.
pub(super) fn sealer(s: &Session) -> Result<Option<Arc<Sealer>>, CmdError> {
    if !s.mailbox.diary_sealed() {
        return Ok(None);
    }
    s.diary_sealer.clone().map(Some).ok_or_else(|| fail("the journal is locked: open it with its password in Corre"))
}

pub(super) fn seal(sealer: &Sealer, page: &Page) -> Result<String, CmdError> {
    sealer.seal(&format!("{}\n{}", page.title, page.text)).map_err(|_| fail("the journal page couldn't be encrypted"))
}

impl Session {
    pub fn diary_lock(&self) -> DiaryLock {
        if !self.mailbox.diary_sealed() {
            DiaryLock::Off
        } else if self.diary_sealer.is_some() {
            DiaryLock::Open
        } else if self.mailbox.diary_entries().iter().any(|e| e.heads.iter().any(|m| is_sealed(&m.message_id))) {
            DiaryLock::Locked
        } else {
            DiaryLock::Unset
        }
    }

    /// Open the journal with its password; one that isn't encrypted is from now on. Pages that
    /// aren't encrypted, or that only the password given before opens, are encrypted with this
    /// one, and Send/Receive replaces them on the server.
    ///
    /// (The derivation takes about a tenth of a second for each key there is, as a rule one.)
    pub fn open_diary(&mut self, password: &str) -> Result<(), CmdError> {
        let heads: Vec<(String, Id, String)> =
            self.mailbox.diary_entries().iter().flat_map(|e| e.heads.iter().map(|m| (e.key.to_string(), m.id, m.message_id.clone()))).collect();
        let sealed = heads.iter().filter(|(_, _, revision)| is_sealed(revision)).count();
        let texts: Vec<String> = heads.iter().filter(|(_, _, r)| is_sealed(r)).filter_map(|(_, id, _)| sealed_text(self, *id)).collect();
        if sealed > 0 && texts.is_empty() {
            return Err(fail("the journal's pages couldn't be read"));
        }
        if sealed == 0 && password.chars().count() < MIN_PASSWORD {
            return Err(fail("use at least 8 characters"));
        }
        let new = Sealer::new(password, texts.iter().map(String::as_str)).map_err(|e| match e {
            Error::WrongPassword => fail("that isn't the journal's password"),
            _ => fail("the journal couldn't be encrypted"),
        })?;
        // What the new password doesn't open, read as it can be now.
        let mut again: Vec<(String, String, Page)> = Vec::new();
        for (key, id, revision) in heads {
            if is_sealed(&revision) && sealed_text(self, id).is_some_and(|t| new.open(&t).is_ok()) {
                continue;
            }
            if let Some(page) = self.mailbox.message(id).and_then(|m| page(self, m).ok()) {
                again.push((key, revision, page));
            }
        }
        let was = self.diary_sealer.replace(Arc::new(new));
        if again.is_empty() && self.mailbox.journal_sealed {
            return Ok(());
        }
        let before = self.mailbox.clone();
        self.mailbox.journal_sealed = true;
        for (key, revision, page) in again {
            if let Err(e) = write(self, &key, &page, &[revision]) {
                (self.mailbox, self.diary_sealer) = (before, was);
                return Err(e);
            }
        }
        // Undo would bring the readable pages back.
        self.forget_history();
        self.mailbox_changed();
        Ok(())
    }
}
