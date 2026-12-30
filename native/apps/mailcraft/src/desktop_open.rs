// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Opening an attachment on Linux and the BSDs without letting the desktop guess what it is.
//!
//! `xdg-open` and `gio open` may choose the program by what is *in* a file: a Windows shortcut
//! named `invoice.pdf` went to Wine, which ran it. So neither is used for an attachment:
//!
//! 1. The kind is what the desktop says of the **name** alone (`standard::fast-content-type`).
//! 2. The default program for that kind is looked up (`gio mime`), and that very program is
//!    started (`gio launch`), so what was checked is what runs.
//! 3. No kind, no default, one that is Wine ([`runs_windows_programs`]), or no `gio`: the owner
//!    picks the program, in the desktop portal's own chooser. Without a portal it isn't opened.
//!
//! The chooser is the desktop's: Wine can be in its list, but Corre never chooses it.

use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use zbus::zvariant::{Fd, OwnedObjectPath, OwnedValue, Value};

const KIND: &str = "standard::fast-content-type";
/// What the desktop calls a name it has no kind for.
const UNKNOWN: &str = "application/octet-stream";
/// How long the portal may take to say that it is asking the owner.
const PORTAL_WAIT: Duration = Duration::from_secs(3);

/// How a file is opened.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Way {
    /// With the program of this `.desktop` file.
    With(PathBuf),
    /// With the one the owner picks.
    Ask,
}

/// Open the file at `path` (absolute, written by `opened_files`).
pub(crate) fn open(path: &Path) -> std::io::Result<()> {
    if !path.is_absolute() {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "not an absolute path"));
    }
    match way(path, gio, &application_folders()) {
        Way::With(program) => {
            let mut child = quiet("gio").arg("launch").arg(program).arg(path).stdout(Stdio::null()).spawn()?;
            let _ = std::thread::Builder::new().name("opener".into()).spawn(move || child.wait());
            Ok(())
        }
        Way::Ask => ask(path),
    }
}

/// How `path` is to be opened: `gio` runs it with the arguments given and answers what it said,
/// `folders` hold the programs' `.desktop` files, the first to have one winning.
pub(crate) fn way(path: &Path, gio: impl Fn(&[&std::ffi::OsStr]) -> Option<String>, folders: &[PathBuf]) -> Way {
    let program = || {
        let said = gio(&["info".as_ref(), "-a".as_ref(), KIND.as_ref(), path.as_os_str()])?;
        let kind = said.lines().find_map(|l| l.trim().strip_prefix(KIND)?.strip_prefix(':')).map(str::trim)?;
        if kind.is_empty() || kind == UNKNOWN {
            return None;
        }
        // "Default application for “application/pdf”: org.example.Viewer.desktop"
        let said = gio(&["mime".as_ref(), kind.as_ref()])?;
        let id = said.lines().next()?.rsplit_once(": ")?.1.trim();
        // ponytail: an id whose `-` stands for a folder (old KDE's `kde4-x.desktop`) isn't
        // found, and the owner is asked; look in subfolders if that turns up in practice.
        if !id.ends_with(".desktop") || id.contains('/') {
            return None;
        }
        let file = folders.iter().map(|f| f.join(id)).find(|f| f.is_file())?;
        let entry = String::from_utf8_lossy(&std::fs::read(&file).ok()?).into_owned();
        (!runs_windows_programs(id, &entry)).then_some(file)
    };
    program().map_or(Way::Ask, Way::With)
}

/// Whether the program `id`, whose `.desktop` file says `entry`, is Wine or a front end of it.
/// Anything with such a word in its name or its command counts: taken for Wine wrongly, a program
/// is only asked about.
pub(crate) fn runs_windows_programs(id: &str, entry: &str) -> bool {
    let named = |s: &str| {
        let s = s.to_ascii_lowercase();
        ["wine", "bottles", "crossover", "cxoffice", "lutris"].iter().any(|w| s.contains(w))
    };
    named(id) || entry.lines().filter(|l| l.trim_start().starts_with("Exec")).any(named)
}

/// Where `.desktop` files are, the owner's own first (XDG Base Directory).
fn application_folders() -> Vec<PathBuf> {
    let own = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")));
    let shared = std::env::var_os("XDG_DATA_DIRS").filter(|v| !v.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    own.into_iter().chain(std::env::split_paths(&shared)).filter(|p| p.is_absolute()).map(|p| p.join("applications")).collect()
}

fn quiet(program: &str) -> Command {
    let mut command = Command::new(program);
    command.stdin(Stdio::null()).stderr(Stdio::null());
    command
}

/// What `gio` says to `args`, in English; nothing when it isn't installed or refuses.
fn gio(args: &[&std::ffi::OsStr]) -> Option<String> {
    let out = quiet("gio").env("LC_ALL", "C.UTF-8").args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Have the desktop portal ask the owner which program opens `path`. Back as soon as the portal
/// has taken the request; the chooser stays for as long as the owner needs.
fn ask(path: &Path) -> std::io::Result<()> {
    let file = File::open(path)?;
    let (taken, answer) = mpsc::channel();
    // The portal closes the chooser when the connection that asked goes: the thread holds it.
    std::thread::Builder::new().name("open with".into()).spawn(move || {
        if let Err(e) = ask_portal(&file, &taken) {
            let _ = taken.send(Err(std::io::Error::other(e.to_string())));
        }
    })?;
    answer.recv_timeout(PORTAL_WAIT).map_err(|_| std::io::Error::from(std::io::ErrorKind::TimedOut))?
}

fn ask_portal(file: &File, taken: &mpsc::Sender<std::io::Result<()>>) -> zbus::Result<()> {
    let bus = zbus::blocking::connection::Builder::session()?.method_timeout(PORTAL_WAIT).build()?;
    // Listening before asking, so that an answer at once isn't missed.
    let rule =
        zbus::MatchRule::builder().msg_type(zbus::message::Type::Signal).interface("org.freedesktop.portal.Request")?.member("Response")?.build();
    let responses = zbus::blocking::MessageIterator::for_match_rule(rule, &bus, None)?;
    let options = HashMap::from([("ask", Value::from(true)), ("writable", Value::from(false))]);
    let reply = bus.call_method(
        Some("org.freedesktop.portal.Desktop"),
        "/org/freedesktop/portal/desktop",
        Some("org.freedesktop.portal.OpenURI"),
        "OpenFile",
        &("", Fd::from(file), options),
    )?;
    let request: OwnedObjectPath = reply.body().deserialize()?;
    let _ = taken.send(Ok(()));
    for message in responses {
        let message = message?;
        if message.header().path().is_some_and(|p| *p == *request) {
            let (code, _): (u32, HashMap<String, OwnedValue>) = message.body().deserialize()?;
            // 0 opened, 1 cancelled by the owner.
            if code > 1 {
                log::warn!("the desktop couldn't open an attachment with the program chosen ({code})");
            }
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "desktop_open_tests.rs"]
mod desktop_open_tests;
