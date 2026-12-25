// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: Corre contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
//! The journal: a calendar and what was written on the left, today's page on the right. There is
//! nothing to save, name or file: a page exists once something is on it (`diary.*`).

use egui::text::{CCursor, CCursorRange, LayoutJob};
use egui::{Align2, Color32, Id, Key, Modifiers, Rect, Sense, Stroke, Ui, pos2, vec2};
use mailcraft_engine::cmd::diary_lock::DiaryLock;
use mailcraft_model::Id as AccountId;
use mailcraft_time::{Date, DateTime, Weekday};
use serde_json::{Value, json};
use zeroize::Zeroizing;

use crate::theme::{Tokens, bold, medium, regular, semibold};
use crate::widgets::{icon_button, plain_button, primary_button};
use crate::{MailApp, dates, icons};

/// Written once typing has stopped for this long, or has gone on for [`AT_MOST`] (ms): each time
/// is a new copy on the server.
const PAUSE: f64 = 10_000.0;
const AT_MOST: f64 = 30_000.0;
const SIDE_W: f32 = 286.0;
const PAGE_W: f32 = 680.0;
/// Under this the side is behind a button.
const NARROW: f32 = 820.0;
const ROW_H: f32 = 74.0;
const TEXT: f32 = 16.0;

#[derive(Clone, Debug, Default, PartialEq)]
struct Words {
    title: String,
    text: String,
}

#[derive(Clone, Debug)]
struct Row {
    entry: String,
    at: DateTime,
    subject: String,
    snippet: String,
    waiting: bool,
    conflict: bool,
    /// Encrypted with a password other than the one given.
    locked: bool,
}

#[derive(Clone, Debug)]
struct Version {
    revision: String,
    at: DateTime,
    words: Words,
}

/// What the page that asks for the password is there for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ask {
    /// A password for a journal that has none, or none that can be checked yet.
    New,
    /// The password of the pages there are.
    Open,
}

/// The journal's password being asked for. In memory only, and only until it is right.
#[derive(Default)]
struct Lock {
    /// How the journal stood, as of a revision of the mailbox.
    seen: Option<(u64, DiaryLock)>,
    /// Asked for by the owner: to encrypt the journal, or for pages of another password.
    ask: Option<Ask>,
    password: Zeroizing<String>,
    again: Zeroizing<String>,
    shown: bool,
    /// The remembered one was tried.
    tried: bool,
    error: Option<String>,
}

#[derive(Default)]
pub struct State {
    lock: Lock,
    /// The day in view; `None` until the journal is first opened.
    day: Option<Date>,
    month: Option<Date>,
    entry: Option<String>,
    base: Option<String>,
    at: Option<DateTime>,
    was_at: Option<DateTime>,
    words: Words,
    was: Words,
    /// When the first and the last of what isn't written yet was typed.
    since: Option<(f64, f64)>,
    query: String,
    reading: bool,
    side_open: bool,
    focus: bool,
    focus_search: bool,
    error: Option<String>,
    account: Option<AccountId>,
    /// Every entry, and those the search finds, as of a revision of the mailbox.
    seen: Option<(u64, String)>,
    rows: Vec<Row>,
    found: Vec<Row>,
    versions: Vec<Version>,
    deleted: bool,
    /// A page the owner asked for, beside those the day has.
    asked: bool,
    /// When the page came into view (seconds).
    turned: Option<f64>,
}

fn text_id() -> Id {
    Id::unique("journal_text")
}

fn at_of(v: &Value) -> Option<DateTime> {
    mailcraft_time::parse_iso(v["date"].as_str()?).map(|(at, _)| at)
}

fn said(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or_default().to_string()
}

fn rows(app: &mut MailApp, query: &str) -> Vec<Row> {
    let got = app.session.run("diary.list", &json!({"query": query})).unwrap_or_default();
    let row = |v: &Value| {
        Some(Row {
            entry: v["entry"].as_str()?.to_string(),
            at: at_of(v)?,
            subject: said(v, "subject"),
            snippet: said(v, "snippet"),
            waiting: v["state"] == "waiting",
            conflict: v["state"] == "conflict",
            locked: v["locked"] == true,
        })
    };
    got["entries"].as_array().into_iter().flatten().filter_map(row).collect()
}

impl State {
    fn dirty(&self) -> bool {
        self.words != self.was || self.at != self.was_at
    }

    fn blank(&mut self, day: Date) {
        let (month, side_open) = (Some(day.start_of_month()), self.side_open);
        *self = State {
            day: Some(day),
            month,
            side_open,
            focus: true,
            query: std::mem::take(&mut self.query),
            rows: std::mem::take(&mut self.rows),
            found: std::mem::take(&mut self.found),
            seen: self.seen.take(),
            lock: std::mem::take(&mut self.lock),
            ..Default::default()
        };
    }

    /// Put what was typed in the mailbox. `false`: it couldn't be, and stays on the page.
    fn write(&mut self, app: &mut MailApp) -> bool {
        self.since = None;
        // An emptied page is left as it was: only Delete deletes.
        if !self.dirty() || (self.words.text.trim().is_empty() && self.words.title.trim().is_empty()) {
            return true;
        }
        let now = app.session.local_now();
        let at = self.at.or_else(|| {
            let day = self.day.unwrap_or(now.date);
            DateTime::new(day, u8::try_from(now.minutes_of_day() / 60).unwrap_or(12), u8::try_from(now.minutes_of_day() % 60).unwrap_or(0), 0)
        });
        let mut params = json!({"title": self.words.title, "text": self.words.text});
        if let Some(at) = at {
            params["date"] = json!(at.iso());
        }
        if let (Some(entry), Some(base)) = (&self.entry, &self.base) {
            params["entry"] = json!(entry);
            params["base"] = json!(base);
        }
        match app.run("diary.save", params) {
            Ok(v) => {
                (self.entry, self.base) = (v["entry"].as_str().map(str::to_string), v["revision"].as_str().map(str::to_string));
                (self.at, self.was_at, self.was, self.error) = (at, at, self.words.clone(), None);
                true
            }
            Err(e) => {
                self.error = Some(e);
                false
            }
        }
    }

    /// Bring what is shown up to date with the mailbox.
    fn refresh(&mut self, app: &mut MailApp) {
        let now = (app.session.rev(), self.query.trim().to_string());
        if self.seen.as_ref() == Some(&now) {
            return;
        }
        self.rows = rows(app, "");
        self.found = if now.1.is_empty() { self.rows.clone() } else { rows(app, &now.1) };
        self.seen = Some(now);
        let Some(entry) = self.entry.clone() else {
            // The day's page came from another computer while a blank one was in view.
            if !self.asked && !self.deleted && self.words == Words::default() {
                let there = self.rows.iter().rfind(|r| Some(r.at.date) == self.day).map(|r| r.entry.clone());
                if let Some(entry) = there {
                    self.open(app, &entry);
                }
            }
            return;
        };
        let got = app.session.run("diary.get", &json!({"entry": entry})).unwrap_or_default();
        let version = |v: &Value| {
            Some(Version { revision: said(v, "revision"), at: at_of(v)?, words: Words { title: said(v, "title"), text: said(v, "body") } })
        };
        self.versions = got["versions"].as_array().into_iter().flatten().filter_map(version).collect();
        // What is being typed stays; the page follows a change from elsewhere otherwise.
        if self.dirty() {
            return;
        }
        match self.versions.first().cloned() {
            None => self.blank(self.day.unwrap_or_else(|| app.session.today())),
            Some(v) if self.base.as_ref() != Some(&v.revision) => {
                self.day = Some(v.at.date);
                (self.base, self.at, self.was_at) = (Some(v.revision), Some(v.at), Some(v.at));
                (self.words, self.was) = (v.words.clone(), v.words);
            }
            Some(_) => {}
        }
    }

    /// What has to be asked before anything of the journal shows.
    fn asks(&mut self, app: &MailApp) -> Option<Ask> {
        let rev = app.session.rev();
        let stands = match self.lock.seen {
            Some((at, stands)) if at == rev => stands,
            _ => app.session.diary_lock(),
        };
        self.lock.seen = Some((rev, stands));
        match stands {
            DiaryLock::Locked => Some(Ask::Open),
            DiaryLock::Unset => Some(Ask::New),
            DiaryLock::Off | DiaryLock::Open => self.lock.ask,
        }
    }

    /// Open the journal with `password`, or encrypt it.
    fn unlock(&mut self, app: &mut MailApp, password: &str) -> bool {
        if let Err(e) = app.session.open_diary(password) {
            self.lock.error = Some(e.to_string());
            return false;
        }
        self.lock = Lock { tried: true, ..Default::default() };
        (self.seen, self.error, self.focus) = (None, None, !self.reading);
        true
    }

    fn open(&mut self, app: &mut MailApp, entry: &str) {
        if self.rows.iter().any(|r| r.entry == entry && r.locked) {
            self.lock.ask = Some(Ask::Open);
            return;
        }
        if self.entry.as_deref() == Some(entry) || !self.write(app) {
            return;
        }
        let Some(day) = self.rows.iter().find(|r| r.entry == entry).map(|r| r.at.date) else { return };
        self.blank(day);
        self.side_open = false;
        self.entry = Some(entry.to_string());
        self.seen = None;
        self.refresh(app);
    }

    /// The day's first page, or a blank one.
    fn go(&mut self, app: &mut MailApp, day: Date) {
        if !self.write(app) {
            return;
        }
        self.seen = None;
        self.refresh(app);
        match self.rows.iter().rfind(|r| r.at.date == day).map(|r| r.entry.clone()) {
            Some(entry) => {
                self.open(app, &entry);
                self.month = Some(day.start_of_month());
            }
            None => {
                self.blank(day);
                self.side_open = false;
            }
        }
    }

    fn new_page(&mut self, app: &mut MailApp) {
        if self.write(app) {
            self.blank(app.session.today());
            (self.side_open, self.asked) = (false, true);
        }
    }

    fn delete(&mut self, app: &mut MailApp) {
        let day = self.day.unwrap_or_else(|| app.session.today());
        if let Some(entry) = self.entry.clone() {
            // What was typed last goes with it, and comes back with it.
            if !self.write(app) {
                return;
            }
            if let Err(e) = app.run("diary.delete", json!({"entry": entry})) {
                self.error = Some(e);
                return;
            }
        }
        let deleted = self.entry.is_some();
        self.blank(day);
        self.deleted = deleted;
    }

    fn resolve(&mut self, app: &mut MailApp, keep: &str) {
        let Some(entry) = self.entry.clone() else { return };
        if self.write(app) {
            if let Err(e) = app.run("diary.resolve", json!({"entry": entry, "keep": keep})) {
                self.error = Some(e);
            }
            self.seen = None;
        }
    }
}

fn with(app: &mut MailApp, act: impl FnOnce(&mut State, &mut MailApp)) {
    let mut state = std::mem::take(&mut app.journal);
    act(&mut state, app);
    app.journal = state;
}

/// Write what isn't written yet, before the mailbox closes. `false`: it couldn't be.
pub fn save(app: &mut MailApp) -> bool {
    let mut done = true;
    with(app, |s, app| done = s.write(app));
    done
}

/// Every frame, whichever module is in front.
pub fn tick(app: &mut MailApp, ctx: &egui::Context) {
    let away = app.session.view.module != mailcraft_engine::Module::Journal;
    if away {
        // Coming back, the cursor is on the page again.
        app.journal.focus = !app.journal.reading;
    }
    if !app.journal.dirty() {
        return;
    }
    let now = crate::now_ms();
    let Some((first, last)) = app.journal.since else {
        // (Not again and again when it was refused.)
        if away && app.journal.error.is_none() {
            save(app);
        }
        return;
    };
    let due = (last + PAUSE).min(first + AT_MOST);
    if away || now >= due {
        save(app);
    } else {
        ctx.request_repaint_after(std::time::Duration::from_millis((due - now).max(1.0) as u64));
    }
}

/// The journal's own keys, before the window's.
pub fn keys(app: &mut MailApp, ctx: &egui::Context) {
    if app.session.view.module != mailcraft_engine::Module::Journal
        || app.session.mailbox.diary_account().is_none()
        || !crate::keys::takes_commands(app)
        || egui::Popup::is_any_open(ctx)
    {
        return;
    }
    // (Nothing turns behind the page that asks for the password.)
    let mut asks = false;
    with(app, |s, app| asks = s.asks(app).is_some());
    if asks {
        return;
    }
    let hit = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
    let day = app.journal.day.unwrap_or_else(|| app.session.today());
    if hit(Modifiers::COMMAND, Key::N) {
        with(app, |s, app| s.new_page(app));
    }
    if hit(Modifiers::COMMAND, Key::F) {
        (app.journal.focus_search, app.journal.side_open) = (true, true);
    }
    for (key, by) in [(Key::ArrowLeft, -1), (Key::ArrowRight, 1)] {
        if hit(Modifiers::ALT, key) {
            with(app, |s, app| s.go(app, day.add_days(by)));
        }
    }
    if ctx.memory(|m| m.has_focus(text_id())) {
        for (key, mark) in [(Key::B, "**"), (Key::I, "*")] {
            if hit(Modifiers::COMMAND, key) {
                around(ctx, &mut app.journal, mark);
            }
        }
    }
}

fn byte_at(text: &str, at: usize) -> usize {
    text.char_indices().nth(at).map_or(text.len(), |(i, _)| i)
}

fn selection(ctx: &egui::Context) -> Option<(usize, usize)> {
    let range = egui::text_edit::TextEditState::load(ctx, text_id())?.cursor.char_range()?;
    let (a, b) = (range.primary.index.0, range.secondary.index.0);
    Some((a.min(b), a.max(b)))
}

fn select(ctx: &egui::Context, from: usize, to: usize) {
    if let Some(mut state) = egui::text_edit::TextEditState::load(ctx, text_id()) {
        state.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(from), CCursor::new(to))));
        state.store(ctx, text_id());
    }
    ctx.memory_mut(|m| m.request_focus(text_id()));
}

fn typed(state: &mut State) {
    let now = crate::now_ms();
    state.since = Some((state.since.map_or(now, |(first, _)| first), now));
    (state.error, state.deleted) = (None, false);
}

/// `text` with `mark` put round characters `from..to`, or taken away when it is there; and where
/// the selection is then.
fn marked(text: &str, from: usize, to: usize, mark: &str) -> (String, usize, usize) {
    let (a, b) = (byte_at(text, from), byte_at(text, to));
    let (before, inside, after) = (text.get(..a).unwrap_or_default(), text.get(a..b).unwrap_or_default(), text.get(b..).unwrap_or_default());
    let n = mark.chars().count();
    // (One star inside two is the bold's.)
    let own = mark != "*" || before.ends_with("***") || !before.ends_with("**");
    if let (Some(x), Some(y), true) = (before.strip_suffix(mark), after.strip_prefix(mark), own) {
        return (format!("{x}{inside}{y}"), from.saturating_sub(n), to.saturating_sub(n));
    }
    (format!("{before}{mark}{inside}{mark}{after}"), from + n, to + n)
}

fn around(ctx: &egui::Context, state: &mut State, mark: &str) {
    let Some((from, to)) = selection(ctx) else { return };
    let (text, from, to) = marked(&state.words.text, from, to, mark);
    state.words.text = text;
    typed(state);
    select(ctx, from, to);
}

/// `lead` at the start of the line the selection begins in, or taken away.
fn led(text: &str, from: usize, lead: &str) -> (String, bool) {
    let a = byte_at(text, from);
    let start = text.get(..a).and_then(|t| t.rfind('\n')).map_or(0, |i| i + 1);
    let (before, line) = (text.get(..start).unwrap_or_default(), text.get(start..).unwrap_or_default());
    match line.strip_prefix(lead) {
        Some(rest) => (format!("{before}{rest}"), false),
        None => (format!("{before}{lead}{line}"), true),
    }
}

fn lead(ctx: &egui::Context, state: &mut State, lead: &str) {
    let Some((from, to)) = selection(ctx) else { return };
    let (text, added) = led(&state.words.text, from, lead);
    state.words.text = text;
    typed(state);
    let n = lead.chars().count();
    if added { select(ctx, from + n, to + n) } else { select(ctx, from.saturating_sub(n), to.saturating_sub(n)) }
}

/// The text as it is typed: headings large, bold and italic as such, their marks quiet.
fn styled(text: &str, t: &Tokens, wrap: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap;
    for line in text.split_inclusive('\n') {
        let level = line.bytes().take_while(|b| *b == b'#').count();
        let heading = (1..=6).contains(&level) && line.as_bytes().get(level) == Some(&b' ');
        let size = if heading { [26.0, 22.0, 19.0].get(level - 1).copied().unwrap_or(17.0) } else { TEXT };
        let mut push = |s: &str, strong: bool, slant: bool, quiet: bool| {
            job.append(
                s,
                0.0,
                egui::TextFormat {
                    font_id: if strong || heading { bold(size) } else { regular(size) },
                    color: if quiet { t.text_dim } else { t.text },
                    italics: slant,
                    line_height: Some(size * 1.65),
                    ..Default::default()
                },
            );
        };
        let mut rest = line;
        if heading && let Some((marks, words)) = line.split_at_checked(level + 1) {
            push(marks, false, false, true);
            rest = words;
        }
        let (mut strong, mut slant) = (false, false);
        while let Some(at) = rest.find('*') {
            let (words, tail) = rest.split_at(at);
            push(words, strong, slant, false);
            let mark = if tail.starts_with("**") { "**" } else { "*" };
            let after = tail.get(mark.len()..).unwrap_or_default();
            let on = if mark == "**" { &mut strong } else { &mut slant };
            // Opens before a word that is closed on the line; anything else is a star.
            let opens = !*on && !after.starts_with([' ', '\n']) && !after.is_empty() && after.contains(mark);
            let marks = *on || opens;
            if marks {
                *on = !*on;
            }
            push(mark, strong, slant, marks);
            rest = after;
        }
        push(rest, strong, slant, false);
    }
    if text.is_empty() || text.ends_with('\n') {
        job.append("", 0.0, egui::TextFormat { font_id: regular(TEXT), line_height: Some(TEXT * 1.65), ..Default::default() });
    }
    job
}

fn prompt(day: Date) -> &'static str {
    match day.to_days().rem_euclid(7) {
        0 => tl!("What do you want to remember about today?"),
        1 => tl!("Something small that went well…"),
        2 => tl!("What was on your mind this morning?"),
        3 => tl!("Who did you talk to, and what stayed with you?"),
        4 => tl!("What did you notice today?"),
        5 => tl!("What would you tell a friend about today?"),
        _ => tl!("Start anywhere…"),
    }
}

pub fn show(app: &mut MailApp, ui: &mut Ui) {
    if app.session.mailbox.diary_account().is_none() {
        welcome(app, ui);
        return;
    }
    with(app, |s, app| {
        if let Some(ask) = s.asks(app) {
            // Remembered on this computer: nothing to ask.
            let kept = if s.lock.ask.is_none() && !s.lock.tried { app.remembered_diary_password() } else { None };
            let opened = kept.is_some_and(|kept| {
                s.lock.tried = true;
                s.unlock(app, &kept)
            });
            if !opened {
                password_page(s, app, ui, ask);
                return;
            }
        }
        if s.day.is_none() {
            s.go(app, app.session.today());
        }
        s.refresh(app);
        let t = Tokens::get(ui.ctx());
        let narrow = ui.available_width() < NARROW;
        if !narrow || s.side_open {
            let width = if narrow { ui.available_width() } else { SIDE_W };
            egui::Panel::left("journal_side")
                .exact_size(width)
                .resizable(false)
                .show_separator_line(false)
                .frame(egui::Frame::NONE.fill(t.panel))
                .show(ui, |ui| {
                    side(s, app, ui, narrow);
                });
        }
        if narrow && s.side_open {
            return;
        }
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(t.surface)).show(ui, |ui| {
            // A page comes in softly.
            let now = ui.input(|i| i.time);
            let since = now - *s.turned.get_or_insert(now);
            let secs = f64::from(crate::motion::fade(ui, 0.12));
            if since < secs {
                ui.set_opacity((0.3 + 0.7 * since / secs) as f32);
                ui.ctx().request_repaint();
            }
            page(s, app, ui, narrow);
        });
    });
}

fn welcome(app: &mut MailApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let accounts: Vec<(AccountId, String)> =
        app.session.mailbox.accounts.iter().filter(|a| app.session.mailbox.keeps_diary(a.id)).map(|a| (a.id, a.email.clone())).collect();
    ui.painter().rect_filled(ui.max_rect(), 0.0, t.surface);
    let width = 420.0f32.min(ui.available_width() - 40.0).max(200.0);
    let top = ((ui.available_height() - 380.0) / 2.0).max(16.0);
    egui::ScrollArea::vertical().id_salt("journal_welcome").auto_shrink(false).show(ui, |ui| {
        ui.add_space(top);
        ui.vertical_centered(|ui| {
            ui.set_max_width(width);
            let (r, _) = ui.allocate_exact_size(vec2(72.0, 72.0), Sense::hover());
            icons::paint(ui.painter(), r, "journal", t.accent_text, t.accent);
            ui.add_space(12.0);
            ui.label(egui::RichText::new(tl!("A quiet place to write")).font(semibold(26.0)).color(t.text));
            ui.add_space(8.0);
            let line = |ui: &mut Ui, text: &str, size: f32| {
                ui.add(egui::Label::new(egui::RichText::new(text).font(regular(size)).line_height(Some(size * 1.5)).color(t.text_dim)).wrap());
            };
            line(ui, tl!("Your journal lives in your own mail account, so it is there on every computer you use Corre on."), 15.0);
            ui.add_space(20.0);
            if accounts.is_empty() {
                line(ui, tl!("The journal needs an IMAP account. Add one to begin; other kinds of account can't keep it yet."), 13.0);
                ui.add_space(14.0);
                if primary_button(ui, tl!("Add Account"), true).clicked() {
                    let _ = app.run("ui.dialog", json!({"name": "account"}));
                }
                return;
            }
            let chosen = app.journal.account.filter(|c| accounts.iter().any(|(id, _)| id == c)).or(accounts.first().map(|(id, _)| *id));
            let name = accounts.iter().find(|(id, _)| Some(*id) == chosen).map(|(_, email)| email.as_str()).unwrap_or_default();
            if accounts.len() > 1 {
                egui::ComboBox::from_id_salt("journal_account").width(280.0).selected_text(name).show_ui(ui, |ui| {
                    for (id, email) in &accounts {
                        if ui.selectable_label(Some(*id) == chosen, email).clicked() {
                            app.journal.account = Some(*id);
                        }
                    }
                });
            } else {
                ui.label(egui::RichText::new(name).font(medium(14.0)).color(t.text));
            }
            ui.add_space(14.0);
            if primary_button(ui, tl!("Start writing"), true).clicked() {
                let _ = app.run("diary.setup", json!({"account": chosen}));
            }
            ui.add_space(8.0);
            if plain_button(ui, tl!("Encrypt with a password…")).clicked() && app.run("diary.setup", json!({"account": chosen})).is_ok() {
                app.journal.lock.ask = Some(Ask::New);
            }
            ui.add_space(18.0);
            line(
                ui,
                tl!(
                    "Pages are kept as messages in a folder named Journal. Your mail provider can read them unless you encrypt them with a password."
                ),
                12.5,
            );
        });
    });
}

/// The journal's password: a new one, given twice, or the one its pages have.
fn password_page(s: &mut State, app: &mut MailApp, ui: &mut Ui, ask: Ask) {
    let t = Tokens::get(ui.ctx());
    ui.painter().rect_filled(ui.max_rect(), 0.0, t.surface);
    let width = 420.0f32.min(ui.available_width() - 40.0).max(200.0);
    let top = ((ui.available_height() - 400.0) / 2.0).max(16.0);
    let watch = app.secret_watch();
    let (mut submit, mut cancel) = (false, false);
    egui::ScrollArea::vertical().id_salt("journal_password_page").auto_shrink(false).show(ui, |ui| {
        ui.add_space(top);
        ui.vertical_centered(|ui| {
            ui.set_max_width(width);
            let (r, _) = ui.allocate_exact_size(vec2(56.0, 56.0), Sense::hover());
            icons::paint(ui.painter(), r, "journal", t.accent_text, t.accent);
            ui.add_space(12.0);
            let title = if ask == Ask::New { tl!("Encrypt your journal") } else { tl!("Your journal is encrypted") };
            ui.label(egui::RichText::new(title).font(semibold(24.0)).color(t.text));
            ui.add_space(8.0);
            let line = |ui: &mut Ui, text: &str, size: f32| {
                ui.add(egui::Label::new(egui::RichText::new(text).font(regular(size)).line_height(Some(size * 1.5)).color(t.text_dim)).wrap());
            };
            match ask {
                Ask::New => line(ui, tl!("Every page is encrypted before it leaves this computer, those already written too."), 14.0),
                Ask::Open if s.lock.ask.is_some() => line(ui, tl!("Some pages were encrypted with another password. Enter that one."), 14.0),
                Ask::Open => line(ui, tl!("Enter the password you chose for it."), 14.0),
            }
            ui.add_space(18.0);
            let room = egui::Margin::symmetric(10, 7);
            let lock = &mut s.lock;
            let mut field = |ui: &mut Ui, text: &mut String, id: &str, hint: &str| {
                let id = Id::unique(id);
                let resp = crate::secret_field::field(ui, text, &mut lock.shown, watch, room, |edit| {
                    edit.id(id).char_limit(1000).hint_text(hint.to_owned())
                });
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, hint));
                if resp.changed() {
                    lock.error = None;
                }
                let entered = resp.lost_focus() && crate::keys::enter(ui.ctx(), ui.layer_id());
                (resp, entered)
            };
            let (first, entered) = field(ui, &mut lock.password, "journal_password", tl!("Password"));
            if ui.memory(|m| m.focused().is_none()) && !entered {
                first.request_focus();
            }
            submit |= entered;
            if ask == Ask::New {
                ui.add_space(8.0);
                submit |= field(ui, &mut lock.again, "journal_password_again", tl!("Password again")).1;
            }
            if let Some(e) = &s.lock.error {
                ui.add_space(8.0);
                ui.add(egui::Label::new(egui::RichText::new(e).color(t.red)).wrap());
            }
            ui.add_space(14.0);
            let label = if ask == Ask::New { tl!("Encrypt") } else { tl!("Open") };
            submit |= primary_button(ui, label, !s.lock.password.is_empty()).clicked();
            if s.lock.ask.is_some() {
                ui.add_space(8.0);
                cancel = plain_button(ui, tl!("Cancel")).clicked();
            }
            ui.add_space(18.0);
            if ask == Ask::New {
                line(ui, tl!("If you forget the password, your pages are lost: nobody can bring them back. A long phrase is best."), 13.0);
                ui.add_space(8.0);
                line(ui, tl!("The dates of your pages stay visible, and copies your provider already has may stay readable."), 12.5);
                ui.add_space(8.0);
                line(ui, tl!("If your journal is encrypted on another computer already, use the same password."), 12.5);
                ui.add_space(8.0);
            }
            if app.ui.remember_sign_in && app.services.secrets.is_some() {
                line(ui, tl!("This computer's credential store remembers it, as it does your sign-ins."), 12.5);
            }
            if s.dirty() {
                ui.add_space(12.0);
                line(ui, tl!("What you wrote last isn't saved yet. It is saved once the journal is open."), 12.5);
                ui.add_space(8.0);
                if plain_button(ui, tl!("Discard it")).clicked() {
                    let day = s.day.unwrap_or_else(|| app.session.today());
                    s.blank(day);
                }
            }
        });
    });
    if cancel {
        s.lock = Lock { tried: true, ..Default::default() };
        s.focus = !s.reading;
    } else if submit && !s.lock.password.is_empty() {
        if ask == Ask::New && s.lock.password != s.lock.again {
            s.lock.error = Some(tl!("The two passwords differ.").into());
            return;
        }
        let password = s.lock.password.clone();
        if s.unlock(app, &password) {
            app.remember_diary_password(&password);
        }
    }
}

fn side(s: &mut State, app: &mut MailApp, ui: &mut Ui, narrow: bool) {
    let t = Tokens::get(ui.ctx());
    egui::Frame::NONE.inner_margin(egui::Margin { left: 16, right: 12, top: 14, bottom: 0 }).show(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(tl!("Journal")).font(semibold(19.0)).color(t.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if narrow && named(icon_button(ui, "close", tl!("Back to the page"), 16.0, true), tl!("Back to the page")).clicked() {
                    s.side_open = false;
                }
                let tip = format!("{} ({})", tl!("New page"), crate::widgets::key_text("Mod+N"));
                if named(icon_button(ui, "plus", &tip, 16.0, true), tl!("New page")).clicked() {
                    s.new_page(app);
                }
            });
        });
        ui.add_space(12.0);
        month(s, app, ui);
        ui.add_space(12.0);
        let search = ui.add(
            egui::TextEdit::singleline(&mut s.query)
                .id(Id::unique("journal_search"))
                .font(regular(13.0))
                .margin(vec2(10.0, 7.0))
                .desired_width(f32::INFINITY)
                .hint_text(tl!("Search your journal")),
        );
        if std::mem::take(&mut s.focus_search) {
            search.request_focus();
        }
        let _ = crate::text_menu::field(search);
        ui.add_space(8.0);
    });
    if s.found.is_empty() {
        let text = if s.query.trim().is_empty() { tl!("Pages you write appear here.") } else { tl!("Nothing found.") };
        ui.vertical_centered(|ui| {
            ui.add_space(24.0);
            ui.label(egui::RichText::new(text).font(regular(13.0)).color(t.text_dim));
        });
        return;
    }
    let mut open = None;
    egui::ScrollArea::vertical().id_salt("journal_list").auto_shrink(false).show(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        let mut last = None;
        for row in &s.found {
            let month = row.at.date.start_of_month();
            if last != Some(month) {
                last = Some(month);
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
                ui.painter().text(pos2(r.min.x + 16.0, r.max.y - 6.0), Align2::LEFT_BOTTOM, dates::month_year(month), semibold(12.0), t.text_dim);
            }
            if entry_row(ui, &t, row, s.entry.as_deref() == Some(row.entry.as_str())) {
                open = Some(row.entry.clone());
            }
        }
        ui.add_space(16.0);
    });
    if let Some(entry) = open {
        s.open(app, &entry);
        s.month = s.day.map(Date::start_of_month);
    }
}

/// Named for screen readers, as a button.
fn named(resp: egui::Response, name: &str) -> egui::Response {
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    resp
}

/// The ring round what the keyboard is on.
fn ring(ui: &Ui, resp: &egui::Response, r: Rect, t: &Tokens) {
    if resp.has_focus() {
        ui.painter().rect_stroke(r, 8.0, Stroke::new(1.5, t.accent), egui::StrokeKind::Inside);
    }
}

fn entry_row(ui: &mut Ui, t: &Tokens, row: &Row, selected: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
    if !ui.is_rect_visible(r) {
        return false;
    }
    let resp = named(resp, &format!("{}, {}", dates::long(row.at.date), row.subject));
    let card = r.shrink2(vec2(8.0, 1.0));
    if selected || resp.hovered() {
        ui.painter().rect_filled(card, 8.0, if selected { t.selection } else { t.hover });
    }
    ring(ui, &resp, card, t);
    let day_x = r.min.x + 32.0;
    let ink = if selected { t.accent_text } else { t.text };
    ui.painter().text(pos2(day_x, r.min.y + 27.0), Align2::CENTER_CENTER, row.at.date.day.to_string(), semibold(20.0), ink);
    ui.painter().text(pos2(day_x, r.min.y + 47.0), Align2::CENTER_CENTER, dates::weekday_short(row.at.date.weekday()), regular(11.0), t.text_dim);
    let (x, right) = (r.min.x + 58.0, card.max.x - if row.conflict { 26.0 } else { 10.0 });
    let line = |text: &str, font: egui::FontId, color: Color32, rows: usize| {
        let mut job = LayoutJob::simple(text.to_string(), font, color, (right - x).max(40.0));
        job.wrap.max_rows = rows;
        ui.fonts_mut(|f| f.layout_job(job))
    };
    if row.locked {
        ui.painter().galley(pos2(x, r.min.y + 9.0), line(tl!("Encrypted with another password"), medium(13.5), t.text_dim, 2), t.text_dim);
        return resp.clicked();
    }
    ui.painter().galley(pos2(x, r.min.y + 9.0), line(&row.subject, medium(13.5), t.text, 1), t.text);
    // The first line is the name already, for a page without one.
    let words = row.snippet.lines().map(|l| l.trim_start_matches(['#', '>', '-', ' ']).replace('*', "")).filter(|l| !l.trim().is_empty());
    let shown = words.collect::<Vec<_>>().join(" ");
    let more = shown.strip_prefix(row.subject.replace('*', "").as_str()).unwrap_or(&shown).trim();
    let more = if more.is_empty() { shown.as_str() } else { more };
    ui.painter().galley(pos2(x, r.min.y + 29.0), line(more, regular(12.0), t.text_dim, 2), t.text_dim);
    if row.conflict {
        icons::paint(
            ui.painter(),
            Rect::from_center_size(pos2(card.max.x - 14.0, r.min.y + 18.0), vec2(14.0, 14.0)),
            "warning",
            t.icon,
            t.icon_yellow,
        );
    }
    resp.clicked()
}

fn month(s: &mut State, app: &mut MailApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let today = app.session.today();
    let first = s.month.unwrap_or_else(|| today.start_of_month());
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(dates::month_year(first)).font(semibold(13.5)).color(t.text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            for (icon, tip, by) in [("next", tl!("Next Month"), 1), ("previous", tl!("Previous Month"), -1)] {
                if named(icon_button(ui, icon, tip, 12.0, true), tip).clicked() {
                    s.month = Some(first.add_months(by));
                }
            }
            let away = s.day != Some(today) || first != today.start_of_month();
            if away && ui.add(egui::Button::new(egui::RichText::new(tl!("Today")).font(medium(12.0)).color(t.accent_text)).frame(false)).clicked() {
                s.go(app, today);
            }
        });
    });
    ui.add_space(6.0);
    let week_start = app.session.prefs.week_start;
    let from = first.start_of_week(week_start);
    let written: std::collections::HashSet<Date> = s.rows.iter().map(|r| r.at.date).collect();
    let weeks = from.days_until(first.end_of_month()) / 7 + 1;
    let (grid, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0 + weeks as f32 * 30.0), Sense::hover());
    let w = grid.width() / 7.0;
    let mut go = None;
    for col in 0..7i64 {
        let day = Weekday::from_index(i64::from(week_start.index()) + col);
        let initial: String = dates::weekday_short(day).chars().take(1).collect();
        ui.painter().text(pos2(grid.min.x + (col as f32 + 0.5) * w, grid.min.y + 8.0), Align2::CENTER_CENTER, initial, regular(11.0), t.text_dim);
    }
    for n in 0..42i64 {
        let day = from.add_days(n);
        if day.month != first.month {
            continue;
        }
        let centre = pos2(grid.min.x + ((n % 7) as f32 + 0.5) * w, grid.min.y + 35.0 + (n / 7) as f32 * 30.0);
        let cell = Rect::from_center_size(centre, vec2(w, 30.0));
        let resp = ui.interact(cell, ui.scope_id().with(("journal_day", day.to_days())), Sense::click());
        let has = written.contains(&day);
        let name = if has { format!("{}, {}", dates::long(day), tl!("written")) } else { dates::long(day) };
        let resp = named(resp, &name);
        let on = s.day == Some(day);
        if on {
            ui.painter().circle_filled(centre, 14.0, t.accent);
        } else if resp.hovered() {
            ui.painter().circle_filled(centre, 14.0, t.hover);
        }
        if day == today && !on || resp.has_focus() {
            ui.painter().circle_stroke(centre, 13.5, Stroke::new(1.5, t.accent));
        }
        let ink = if on {
            t.on_accent
        } else if day > today {
            t.text_dim
        } else {
            t.text
        };
        ui.painter().text(centre - vec2(0.0, if has { 1.5 } else { 0.0 }), Align2::CENTER_CENTER, day.day.to_string(), regular(12.5), ink);
        if has {
            ui.painter().circle_filled(centre + vec2(0.0, 8.5), 2.0, if on { t.on_accent } else { t.accent });
        }
        if resp.clicked() {
            go = Some(day);
        }
    }
    if let Some(day) = go {
        s.go(app, day);
    }
}

fn page(s: &mut State, app: &mut MailApp, ui: &mut Ui, narrow: bool) {
    let t = Tokens::get(ui.ctx());
    let day = s.day.unwrap_or_else(|| app.session.today());
    egui::Panel::top("journal_bar").show_separator_line(false).frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(16, 10))).show(
        ui,
        |ui| {
            ui.horizontal(|ui| {
                if narrow && named(icon_button(ui, "calendar", tl!("Calendar and pages"), 18.0, true), tl!("Calendar and pages")).clicked() {
                    s.side_open = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let more = tl!("More");
                    let button = named(icon_button(ui, "more", more, 18.0, true), more);
                    egui::Popup::menu(&button).show(|ui| {
                        ui.set_min_width(170.0);
                        if ui.button(tl!("Move to yesterday")).clicked() {
                            move_to(s, app, day.add_days(-1));
                        }
                        if day != app.session.today() && ui.button(tl!("Move to today")).clicked() {
                            move_to(s, app, app.session.today());
                        }
                        ui.separator();
                        if matches!(s.lock.seen, Some((_, DiaryLock::Off))) && ui.button(tl!("Encrypt journal…")).clicked() && s.write(app) {
                            s.lock.ask = Some(Ask::New);
                        }
                        if ui.add_enabled(s.entry.is_some() || s.dirty(), egui::Button::new(tl!("Delete page"))).clicked() {
                            s.delete(app);
                        }
                    });
                    let picked = crate::date_picker::Calendar {
                        field: Id::unique("journal_date"),
                        current: Some(day),
                        today: app.session.today(),
                        week_start: app.session.prefs.week_start,
                        offer_none: false,
                        name: tl!("Change the page's date"),
                    }
                    .show(ui);
                    if let Some(crate::date_picker::Picked::Day(to)) = picked {
                        move_to(s, app, to);
                    }
                    let label = if s.reading { tl!("Write") } else { tl!("Read") };
                    if s.versions.len() < 2
                        && ui.add(egui::Button::new(egui::RichText::new(label).font(medium(12.5)).color(t.text_dim)).frame(false)).clicked()
                    {
                        s.reading = !s.reading;
                        s.focus = !s.reading;
                    }
                    ui.add_space(6.0);
                    status(s, app, ui, &t);
                });
            });
        },
    );
    egui::ScrollArea::vertical().id_salt(("journal_page", day.to_days())).auto_shrink(false).show(ui, |ui| {
        let width = PAGE_W.min(ui.available_width() - 48.0).max(160.0);
        let gap = ((ui.available_width() - width) / 2.0).max(0.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(gap);
            ui.vertical(|ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                ui.add_space(if narrow { 8.0 } else { 28.0 });
                heading(s, app, ui, day, &t);
                if s.versions.len() > 1 {
                    conflict(s, app, ui, &t);
                } else {
                    writing(s, ui, day, &t);
                    on_this_day(s, app, ui, day, &t);
                }
                ui.add_space(48.0);
            });
        });
    });
}

fn move_to(s: &mut State, app: &mut MailApp, day: Date) {
    let time = s.at.unwrap_or_else(|| app.session.local_now());
    s.at = Some(DateTime { date: day, ..time });
    (s.day, s.month) = (Some(day), Some(day.start_of_month()));
    // A page with nothing on it just turns to the day.
    if s.entry.is_some() || !s.words.text.is_empty() || !s.words.title.is_empty() {
        s.write(app);
    } else {
        s.blank(day);
    }
}

fn status(s: &mut State, app: &mut MailApp, ui: &mut Ui, t: &Tokens) {
    let row = s.entry.as_ref().and_then(|e| s.rows.iter().find(|r| r.entry == *e));
    let words = if s.deleted {
        if ui.add(egui::Button::new(egui::RichText::new(tl!("Undo")).font(medium(12.5)).color(t.accent_text)).frame(false)).clicked() {
            let _ = app.run("edit.undo", json!({}));
            let day = s.day.unwrap_or_else(|| app.session.today());
            s.deleted = false;
            s.go(app, day);
        }
        tl!("Page deleted")
    } else if s.dirty() {
        tl!("Writing…")
    } else {
        match row {
            Some(r) if r.conflict => return,
            Some(r) if r.waiting => tl!("Saved here, not yet in your account"),
            Some(_) => tl!("Saved to your account"),
            None => return,
        }
    };
    ui.label(egui::RichText::new(words).font(regular(12.0)).color(t.text_dim));
}

fn heading(s: &mut State, app: &mut MailApp, ui: &mut Ui, day: Date, t: &Tokens) {
    let today = app.session.today();
    let above = match day.days_until(today) {
        0 => tl!("Today").to_string(),
        1 => tl!("Yesterday").to_string(),
        _ => day.year.to_string(),
    };
    ui.label(egui::RichText::new(above).font(medium(13.0)).color(t.accent_text));
    ui.add_space(2.0);
    ui.add(egui::Label::new(egui::RichText::new(dates::weekday_month_day_long(day)).font(semibold(30.0)).color(t.text)).wrap());
    ui.add_space(6.0);
    let twelve = app.session.prefs.twelve_hour;
    let same: Vec<Row> = s.rows.iter().rev().filter(|r| r.at.date == day).cloned().collect();
    let others = same.iter().any(|r| Some(&r.entry) != s.entry.as_ref());
    if others {
        // Several pages in one day: each by its time.
        let mut open = None;
        ui.horizontal_wrapped(|ui| {
            for r in &same {
                let on = s.entry.as_ref() == Some(&r.entry);
                if ui.selectable_label(on, dates::clock(r.at, twelve)).on_hover_text(&r.subject).clicked() {
                    open = Some(r.entry.clone());
                }
            }
            if s.entry.is_none() {
                let _ = ui.selectable_label(true, tl!("New page"));
            }
        });
        if let Some(entry) = open {
            s.open(app, &entry);
        }
    } else if let Some(at) = s.at {
        ui.label(egui::RichText::new(dates::clock(at, twelve)).font(regular(13.0)).color(t.text_dim));
    }
    ui.add_space(20.0);
    if let Some(e) = &s.error {
        ui.add(egui::Label::new(egui::RichText::new(e).color(t.red)).wrap());
        ui.add_space(10.0);
    }
}

fn writing(s: &mut State, ui: &mut Ui, day: Date, t: &Tokens) {
    if s.reading {
        if !s.words.title.is_empty() {
            ui.add(egui::Label::new(egui::RichText::new(&s.words.title).font(semibold(20.0)).color(t.text)).wrap());
            ui.add_space(12.0);
        }
        for job in crate::notes_view::markdown(&s.words.text, t) {
            ui.add(egui::Label::new(job).wrap());
            ui.add_space(10.0);
        }
        return;
    }
    let title = ui.add(
        egui::TextEdit::singleline(&mut s.words.title)
            .id(Id::unique("journal_title"))
            .font(semibold(20.0))
            .text_color(t.text)
            .frame(egui::Frame::NONE)
            .char_limit(200)
            .desired_width(f32::INFINITY)
            .hint_text(egui::RichText::new(tl!("Title (optional)")).font(semibold(20.0)).color(t.text_dim)),
    );
    let mut changed = title.changed();
    if title.lost_focus() && crate::keys::enter(ui.ctx(), ui.layer_id()) {
        s.focus = true;
    }
    let _ = crate::text_menu::field(title);
    ui.add_space(10.0);
    // Room for the bar whether it shows or not, so the text never jumps.
    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
    let chosen = selection(ui.ctx()).is_some_and(|(a, b)| a != b);
    if chosen {
        // (A child takes no room of its own: the text stays where it is.)
        ui.new_child(egui::UiBuilder::new().max_rect(bar)).horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (icon, name, mark) in [("bold", tl!("Bold"), "**"), ("italic", tl!("Italic"), "*")] {
                if named(icon_button(ui, icon, name, 16.0, true), name).clicked() {
                    around(ui.ctx(), s, mark);
                }
            }
            for (icon, name, start) in [("fontSize", tl!("Heading"), "## "), ("bullets", tl!("List"), "- ")] {
                if named(icon_button(ui, icon, name, 16.0, true), name).clicked() {
                    lead(ui.ctx(), s, start);
                }
            }
        });
    }
    let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, wrap: f32| ui.fonts_mut(|f| f.layout_job(styled(text.as_str(), t, wrap)));
    let text = ui.add(
        egui::TextEdit::multiline(&mut s.words.text)
            .id(text_id())
            .font(regular(TEXT))
            .frame(egui::Frame::NONE)
            .desired_width(f32::INFINITY)
            .desired_rows(12)
            .char_limit(250_000)
            .hint_text(egui::RichText::new(prompt(day)).font(regular(TEXT)).color(t.text_dim))
            .layouter(&mut layouter),
    );
    text.widget_info(|| egui::WidgetInfo::labeled(egui::Role::MultilineTextInput, true, tl!("Journal page")));
    if std::mem::take(&mut s.focus) {
        // Where the writing left off.
        let end = CCursor::new(s.words.text.chars().count());
        let mut state = egui::text_edit::TextEditState::load(ui.ctx(), text_id()).unwrap_or_default();
        state.cursor.set_char_range(Some(CCursorRange::one(end)));
        state.store(ui.ctx(), text_id());
        text.request_focus();
    }
    changed |= text.changed();
    let _ = crate::text_menu::field(text);
    if changed {
        typed(s);
    }
}

fn conflict(s: &mut State, app: &mut MailApp, ui: &mut Ui, t: &Tokens) {
    ui.label(egui::RichText::new(tl!("This page was changed on two computers")).font(semibold(18.0)).color(t.text));
    ui.add_space(4.0);
    ui.add(
        egui::Label::new(
            egui::RichText::new(tl!("Nothing is lost. Keep the one you want, or keep both as pages of their own."))
                .font(regular(13.5))
                .color(t.text_dim),
        )
        .wrap(),
    );
    ui.add_space(14.0);
    let mut keep = None;
    let versions = s.versions.clone();
    let card = |ui: &mut Ui, v: &Version, keep: &mut Option<String>| {
        egui::Frame::NONE.fill(t.panel).corner_radius(10.0).inner_margin(16.0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            if !v.words.title.is_empty() {
                ui.label(egui::RichText::new(&v.words.title).font(semibold(16.0)).color(t.text));
                ui.add_space(8.0);
            }
            for job in crate::notes_view::markdown(&v.words.text, t) {
                ui.add(egui::Label::new(job).wrap());
                ui.add_space(8.0);
            }
            ui.add_space(8.0);
            if primary_button(ui, tl!("Keep this one"), true).clicked() {
                *keep = Some(v.revision.clone());
            }
        });
        ui.add_space(12.0);
    };
    if ui.available_width() >= 560.0 && versions.len() == 2 {
        ui.columns(2, |columns| {
            for (ui, v) in columns.iter_mut().zip(&versions) {
                card(ui, v, &mut keep);
            }
        });
    } else {
        for v in &versions {
            card(ui, v, &mut keep);
        }
    }
    if plain_button(ui, tl!("Keep both")).clicked() {
        keep = Some("both".into());
    }
    if let Some(keep) = keep {
        s.resolve(app, &keep);
    }
}

fn on_this_day(s: &mut State, app: &mut MailApp, ui: &mut Ui, day: Date, t: &Tokens) {
    let same = |r: &&Row| (r.at.date.month, r.at.date.day) == (day.month, day.day) && r.at.date.year < day.year;
    let earlier: Vec<Row> = s.rows.iter().filter(same).take(3).cloned().collect();
    if earlier.is_empty() {
        return;
    }
    ui.add_space(32.0);
    ui.label(egui::RichText::new(tl!("On this day")).font(semibold(13.0)).color(t.text_dim));
    ui.add_space(8.0);
    for r in earlier {
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
        let resp = named(resp, &format!("{}, {}", r.at.date.year, r.subject));
        ui.painter().rect_filled(rect, 10.0, if resp.hovered() { t.hover } else { t.panel });
        ring(ui, &resp, rect, t);
        ui.painter().text(pos2(rect.min.x + 16.0, rect.center().y), Align2::LEFT_CENTER, r.at.date.year.to_string(), semibold(15.0), t.accent_text);
        let room = rect.width() - 88.0;
        crate::theme::paint_clipped(ui.painter(), pos2(rect.min.x + 72.0, rect.center().y), room, &r.subject, regular(14.0), t.text);
        ui.add_space(8.0);
        if resp.clicked() {
            s.open(app, &r.entry);
            s.month = s.day.map(Date::start_of_month);
        }
    }
}

impl MailApp {
    /// What this computer remembers as the journal's password.
    fn remembered_diary_password(&self) -> Option<Zeroizing<String>> {
        if !self.ui.remember_sign_in || self.unconfirmed {
            return None;
        }
        let account = self.session.mailbox.account(self.session.mailbox.diary_account()?)?;
        self.secret_cache.get(&Self::diary_secret_key(account)).cloned().map(Zeroizing::new)
    }

    /// Have the operating system remember the journal's password, when the owner lets sign-ins be.
    fn remember_diary_password(&mut self, password: &str) {
        if !self.ui.remember_sign_in || self.data_removed || self.unconfirmed {
            return;
        }
        let mailbox = &self.session.mailbox;
        let Some(key) = mailbox.diary_account().and_then(|a| mailbox.account(a)).map(Self::diary_secret_key) else { return };
        self.keep_secret(key, password);
    }
}

#[cfg(test)]
#[path = "journal_view_tests.rs"]
mod tests;
