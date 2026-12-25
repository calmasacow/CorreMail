// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: Corre contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
use pgp::composed::Message;

use crate::password::{Error, MAX_TEXT, Sealer};

const PASSWORD: &str = "an invented phrase é";

#[test]
fn what_is_sealed_opens_with_the_password_alone() {
    let a = Sealer::new(PASSWORD, [].into_iter()).unwrap();
    let long = "Grüße\n".repeat(20_000);
    for text in ["", "x", "A walk\nRain, then sun.", long.as_str()] {
        let sealed = a.seal(text).unwrap();
        assert!(sealed.starts_with("-----BEGIN PGP MESSAGE-----") && sealed.is_ascii());
        assert_eq!(a.open(&sealed).unwrap(), text);
        assert_ne!(sealed, a.seal(text).unwrap(), "never the same twice");
    }
    let sealed = a.seal("Rain").unwrap();
    // Another computer goes on with the same key, whatever else is there.
    let b = Sealer::new(PASSWORD, ["junk", sealed.as_str()].into_iter()).unwrap();
    assert_eq!((b.open(&sealed).unwrap().as_str(), a.open(&b.seal("Sun").unwrap()).unwrap().as_str()), ("Rain", "Sun"));
    assert_eq!(Sealer::new("another", [sealed.as_str()].into_iter()).unwrap_err(), Error::WrongPassword);
    let other = Sealer::new("another", [].into_iter()).unwrap();
    assert_eq!(other.open(&sealed), Err(Error::WrongPassword));
    // Not only by us: as any OpenPGP program does it, from the password.
    let mut whole = Message::from_string(&sealed).unwrap().0.decrypt_with_password(&PASSWORD.into()).unwrap();
    assert_eq!(whole.as_data_string().unwrap(), "Rain");
    assert_eq!(format!("{a:?}"), "Sealer(..)");
    assert_eq!(a.seal(&"x".repeat(MAX_TEXT + 1)), Err(Error::TooLarge));
}

#[test]
fn a_changed_or_cut_text_is_refused() {
    let a = Sealer::new(PASSWORD, [].into_iter()).unwrap();
    let sealed = a.seal(&"words ".repeat(2_000)).unwrap();
    let from = sealed.find("\n\n").unwrap() + 2;
    let to = sealed.rfind("\n-----END").unwrap();
    for at in (from..to).step_by(997) {
        let mut bytes = sealed.clone().into_bytes();
        if bytes[at] == b'\n' {
            continue;
        }
        bytes[at] = if bytes[at] == b'A' { b'B' } else { b'A' };
        assert!(a.open(&String::from_utf8(bytes).unwrap()).is_err(), "at {at}");
        assert!(a.open(&format!("{}{}", &sealed[..at], &sealed[to..])).is_err(), "cut at {at}");
    }
    for junk in ["", "words", "-----BEGIN PGP MESSAGE-----", "-----BEGIN PGP MESSAGE-----\n\n////\n-----END PGP MESSAGE-----\n"] {
        assert_eq!(a.open(junk), Err(Error::Unreadable));
    }
}
