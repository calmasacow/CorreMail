// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Which program an attachment is opened with: the default for the kind its name says, never
//! Wine, and the owner's choice for everything else. `gio` is a stand-in; nothing is started.

use std::ffi::OsStr;

use super::*;

/// A folder of `.desktop` files, removed at the end.
struct Folder(PathBuf);

impl Folder {
    fn with(name: &str, files: &[(&str, &str)]) -> Folder {
        let dir = std::env::temp_dir().join(format!("corre-desktop-open-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (file, exec) in files {
            std::fs::write(dir.join(file), format!("[Desktop Entry]\nType=Application\nName=x\nExec={exec}\n")).unwrap();
        }
        Folder(dir)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A `gio` that says `kind` of any file and `default` of that kind.
fn says(kind: &'static str, default: &'static str) -> impl Fn(&[&OsStr]) -> Option<String> {
    move |args| match args.first()?.to_str()? {
        "info" => Some(format!("uri: file:///x\nlocal path: /x\nattributes:\n  standard::fast-content-type: {kind}\n")),
        "mime" => {
            assert_eq!(args.get(1)?.to_str()?, kind);
            Some(if default.is_empty() {
                format!("No default applications for “{kind}”\n")
            } else {
                format!("Default application for “{kind}”: {default}\nRegistered applications:\n\t{default}\n")
            })
        }
        _ => None,
    }
}

const FILE: &str = "/tmp/letter.docx";
const DOCX: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";

#[test]
fn a_known_kind_opens_with_its_default_program() {
    let own = Folder::with("own", &[("word.desktop", "/usr/bin/own-word %f")]);
    let shared = Folder::with("shared", &[("word.desktop", "/usr/bin/word %f")]);
    let folders = [own.0.clone(), shared.0.clone()];
    assert_eq!(way(Path::new(FILE), says(DOCX, "word.desktop"), &folders), Way::With(own.0.join("word.desktop")));
}

#[test]
fn wine_is_never_chosen_by_corre() {
    let f = Folder::with(
        "wine",
        &[
            ("wine.desktop", "wine start /unix %f"),
            ("wine-extension-docx.desktop", "env WINEPREFIX=\"/home/u/.wine\" wine start /ProgIDOpen Word.Document %f"),
            ("word.desktop", "/opt/wine-staging/bin/wine64 WINWORD.EXE %f"),
            ("office.desktop", "flatpak run com.usebottles.bottles -e word %u"),
        ],
    );
    for id in ["wine.desktop", "wine-extension-docx.desktop", "word.desktop", "office.desktop"] {
        assert_eq!(way(Path::new(FILE), says(DOCX, id), std::slice::from_ref(&f.0)), Way::Ask, "{id}");
    }
    // The owner's own file decides, as it does for the desktop: Wine hidden behind it is found.
    let shared = Folder::with("wine-shared", &[("word.desktop", "/usr/bin/word %f")]);
    assert_eq!(way(Path::new(FILE), says(DOCX, "word.desktop"), &[f.0.clone(), shared.0.clone()]), Way::Ask);
}

#[test]
fn what_the_desktop_does_not_know_is_asked_about() {
    let f = Folder::with("unknown", &[("any.desktop", "/usr/bin/any %f")]);
    let folders = std::slice::from_ref(&f.0);
    let at = Path::new("/tmp/invoice.qzx");
    // No kind by name, no default for the kind, a default that isn't there, no `gio`.
    assert_eq!(way(at, says(UNKNOWN, "any.desktop"), folders), Way::Ask);
    assert_eq!(way(at, says("", "any.desktop"), folders), Way::Ask);
    assert_eq!(way(at, says("application/pdf", ""), folders), Way::Ask);
    assert_eq!(way(at, says("application/pdf", "gone.desktop"), folders), Way::Ask);
    assert_eq!(way(at, says("application/pdf", "../any.desktop"), folders), Way::Ask);
    assert_eq!(way(at, |_: &[&OsStr]| None, folders), Way::Ask);
}

#[test]
fn a_relative_path_is_never_opened() {
    assert_eq!(open(Path::new("x.pdf")).unwrap_err().kind(), std::io::ErrorKind::InvalidInput);
}
