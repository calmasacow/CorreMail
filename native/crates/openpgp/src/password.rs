// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: Corre contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Text encrypted with a password (RFC 9580: Argon2, a version 6 symmetric-key encrypted session
//! key, version 2 encrypted data with AES-256 and OCB), as the owner's journal is.
//!
//! The password's derivation is slow on purpose, and a journal has hundreds of pages, so all of
//! them carry one random session key encrypted once with the password: it is derived once, and
//! each page is encrypted under a key of its own made from that one and the page's random salt
//! (RFC 9580 §5.13.2). Any OpenPGP program that knows RFC 9580 opens a page with the password.
//!
//! What is opened may have been written by anybody: only this one form is taken, a derivation's
//! cost and their number are capped, and nothing is given back that doesn't authenticate.

use std::io::{self, Read};
use std::sync::Mutex;

use pgp::armor::{self, BlockType};
use pgp::composed::{Esk, Message, MessageBuilder, PlainSessionKey};
use pgp::crypto::aead::{AeadAlgorithm, ChunkSize};
use pgp::crypto::sym::SymmetricKeyAlgorithm;
use pgp::packet::{PacketTrait, SymKeyEncryptedSessionKey};
use pgp::ser::Serialize;
use pgp::types::{Password, StringToKey};
use rand::rngs::OsRng;

/// Most bytes of text encrypted or opened.
pub const MAX_TEXT: usize = 2 << 20;
/// Most session keys tried with one password: each costs a derivation.
const MAX_KEYS: usize = 16;
/// Argon2 as RFC 9106 §4 recommends where memory is short: 3 passes, 4 lanes, 2^16 KiB (64 MiB).
const ARGON2: (u8, u8, u8) = (3, 4, 16);
/// The costliest derivation done for a page from outside: passes, lanes, and 256 MiB.
const MAX_ARGON2: (u8, u8, u8) = (8, 16, 18);

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("not encrypted with this password")]
    WrongPassword,
    #[error("not something encrypted that can be read, or damaged")]
    Unreadable,
    #[error("too large to encrypt")]
    TooLarge,
    #[error("couldn't be encrypted")]
    Failed,
}

type Tried = Vec<(SymKeyEncryptedSessionKey, Option<PlainSessionKey>)>;

/// What encrypts and opens with one password. Nothing of it shows in `Debug`.
pub struct Sealer {
    password: Password,
    /// The key new texts are encrypted with.
    own: (SymKeyEncryptedSessionKey, PlainSessionKey),
    /// The keys met so far, each with what the password made of it.
    tried: Mutex<Tried>,
}

impl std::fmt::Debug for Sealer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Sealer(..)")
    }
}

/// Bytes that are packets already.
struct Packets(Vec<u8>);

impl Serialize for Packets {
    fn to_writer<W: io::Write>(&self, w: &mut W) -> pgp::errors::Result<()> {
        Ok(w.write_all(&self.0)?)
    }
    fn write_len(&self) -> usize {
        self.0.len()
    }
}

impl Sealer {
    /// For `password`, going on with the key of the first of `there` (texts encrypted already)
    /// that it opens. [`Error::WrongPassword`] when it opens none of them; a new key when there
    /// are none.
    pub fn new<'a>(password: &str, there: impl Iterator<Item = &'a str>) -> Result<Sealer, Error> {
        let password = Password::from(password);
        let mut tried = Tried::new();
        let mut any = false;
        for text in there {
            any = true;
            let Some(Ok((_, esk))) = crate::guard(|| parse(text)) else { continue };
            if let Ok(key) = session_key(&password, &mut tried, &esk) {
                return Ok(Sealer { password, own: (esk, key), tried: Mutex::new(tried) });
            }
        }
        if any {
            return Err(Error::WrongPassword);
        }
        let own = crate::guard(|| new_key(&password)).and_then(Result::ok).ok_or(Error::Failed)?;
        tried.push((own.0.clone(), Some(own.1.clone())));
        Ok(Sealer { password, own, tried: Mutex::new(tried) })
    }

    /// `text`, encrypted, as an armoured OpenPGP message.
    pub fn seal(&self, text: &str) -> Result<String, Error> {
        if text.len() > MAX_TEXT {
            return Err(Error::TooLarge);
        }
        crate::guard(|| seal(&self.own, text)).and_then(Result::ok).ok_or(Error::Failed)
    }

    /// What [`seal`](Self::seal) was given, whole and unchanged.
    pub fn open(&self, armoured: &str) -> Result<String, Error> {
        crate::guard(|| {
            let (message, esk) = parse(armoured)?;
            let key = session_key(&self.password, &mut *self.tried.lock().map_err(|_| Error::Failed)?, &esk)?;
            let mut message = message.decrypt_with_session_key(key).map_err(|_| Error::Unreadable)?;
            if !message.is_literal() {
                return Err(Error::Unreadable);
            }
            // (Read to its end, which is where the last of it is authenticated.)
            let mut text = Vec::new();
            (&mut message).take(MAX_TEXT as u64 + 1).read_to_end(&mut text).map_err(|_| Error::Unreadable)?;
            if text.len() > MAX_TEXT {
                return Err(Error::Unreadable);
            }
            String::from_utf8(text).map_err(|_| Error::Unreadable)
        })
        .unwrap_or(Err(Error::Unreadable))
    }
}

/// An encrypted message with one version 6 key for a password, and that key.
fn parse(armoured: &str) -> Result<(Message<'_>, SymKeyEncryptedSessionKey), Error> {
    // (Armour is a third longer than what it holds.)
    if armoured.len() > MAX_TEXT * 2 {
        return Err(Error::Unreadable);
    }
    let (message, _) = Message::from_string(armoured).map_err(|_| Error::Unreadable)?;
    let esk = match &message {
        Message::Encrypted { esk, .. } => match esk.as_slice() {
            [Esk::SymKeyEncryptedSessionKey(esk @ SymKeyEncryptedSessionKey::V6 { .. })] => esk.clone(),
            _ => return Err(Error::Unreadable),
        },
        _ => return Err(Error::Unreadable),
    };
    Ok((message, esk))
}

/// The session key in `esk`, derived once.
fn session_key(password: &Password, tried: &mut Tried, esk: &SymKeyEncryptedSessionKey) -> Result<PlainSessionKey, Error> {
    if let Some((_, key)) = tried.iter().find(|(e, _)| e == esk) {
        return key.clone().ok_or(Error::WrongPassword);
    }
    let (Some(s2k @ StringToKey::Argon2 { t, p, m_enc, .. }), Some(algorithm)) = (esk.s2k(), esk.sym_algorithm()) else {
        return Err(Error::Unreadable);
    };
    if *t > MAX_ARGON2.0 || *p > MAX_ARGON2.1 || *m_enc > MAX_ARGON2.2 || tried.len() >= MAX_KEYS {
        return Err(Error::Unreadable);
    }
    let key = crate::guard(|| s2k.derive_key(&password.read(), algorithm.key_size()).and_then(|k| esk.decrypt(k))).and_then(Result::ok);
    tried.push((esk.clone(), key.clone()));
    key.ok_or(Error::WrongPassword)
}

fn builder(text: &str) -> MessageBuilder<'static, pgp::composed::DummyReader, pgp::composed::EncryptionSeipdV2> {
    MessageBuilder::from_bytes("", text.as_bytes().to_vec()).seipd_v2(OsRng, SymmetricKeyAlgorithm::AES256, AeadAlgorithm::Ocb, ChunkSize::default())
}

fn new_key(password: &Password) -> pgp::errors::Result<(SymKeyEncryptedSessionKey, PlainSessionKey)> {
    // (The builder's session key is random.)
    let key = builder("").session_key().clone();
    let (t, p, m) = ARGON2;
    let s2k = StringToKey::new_argon2(OsRng, t, p, m);
    let esk = SymKeyEncryptedSessionKey::encrypt_v6(OsRng, password, &key, s2k, SymmetricKeyAlgorithm::AES256, AeadAlgorithm::Ocb)?;
    Ok((esk, PlainSessionKey::V6 { key }))
}

fn seal((esk, key): &(SymKeyEncryptedSessionKey, PlainSessionKey), text: &str) -> pgp::errors::Result<String> {
    let PlainSessionKey::V6 { key } = key else { return Err(io::Error::other("not a version 6 key").into()) };
    let mut packets = Vec::new();
    esk.to_writer_with_header(&mut packets)?;
    let mut data = builder(text);
    data.set_session_key(key.clone())?;
    packets.extend(data.to_vec(OsRng)?);
    let mut out = Vec::new();
    armor::write(&Packets(packets), BlockType::Message, &mut out, None, false)?;
    String::from_utf8(out).map_err(|_| io::Error::other("armour is ASCII").into())
}
