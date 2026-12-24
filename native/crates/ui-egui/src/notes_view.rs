// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: Corre contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Plain Markdown vault editor. Buffers stay here until safely written; no plugin execution.
use crate::{FileDialogRequest, MailApp};
use egui::Ui;
use serde_json::{Value, json};
use std::sync::mpsc::Receiver;

pub struct State {
    document: Option<Document>,
    query: String,
    listed: Vec<String>,
    tree: Tree,
    backlinks: Vec<String>,
    new_path: String,
    split: bool,
    preview: bool,
    error: Option<String>,
    blocked: bool,
    edited: f64,
    picker: Option<Receiver<Option<Vec<String>>>>,
    restored: bool,
    confirm_reload: bool,
}
impl Default for State {
    fn default() -> Self {
        Self {
            document: None,
            query: String::new(),
            listed: Vec::new(),
            tree: Tree::default(),
            backlinks: Vec::new(),
            new_path: String::new(),
            split: false,
            preview: true,
            error: None,
            blocked: false,
            edited: 0.0,
            picker: None,
            restored: false,
            confirm_reload: false,
        }
    }
}

struct Document {
    path: String,
    text: String,
    original: String,
}
impl Document {
    fn dirty(&self) -> bool {
        self.text != self.original
    }
}
fn command(app: &mut MailApp, id: &str, params: Value) -> Result<Value, String> {
    app.session.run(id, &params).map_err(|e| e.to_string())
}
impl State {
    fn save(&mut self, app: &mut MailApp) -> bool {
        let Some(doc) = self.document.as_mut().filter(|d| d.dirty()) else { return true };
        match command(app, "vault.save", json!({"path":doc.path,"text":doc.text,"expected":doc.original})) {
            Ok(_) => {
                doc.original = doc.text.clone();
                self.blocked = false;
                self.error = None;
                true
            }
            Err(e) => {
                self.error = Some(e);
                self.blocked = true;
                false
            }
        }
    }
    fn refresh(&mut self, app: &mut MailApp) {
        match command(app, "vault.list", json!({"query":self.query})) {
            Ok(v) => {
                self.listed = strings(&v["notes"]);
                self.tree = Tree::of(&self.listed);
            }
            Err(e) => self.error = Some(e),
        }
    }
    fn open_vault(&mut self, app: &mut MailApp, path: &str) {
        if !self.save(app) {
            return;
        }
        match command(app, "vault.open", json!({"path":path})) {
            Ok(v) => {
                app.ui.notes_vault = Some(path.into());
                self.document = None;
                self.query.clear();
                self.backlinks.clear();
                self.error = None;
                self.blocked = false;
                self.listed = strings(&v["notes"]);
                self.tree = Tree::of(&self.listed);
            }
            Err(e) => self.error = Some(e),
        }
    }
    fn open_note(&mut self, app: &mut MailApp, path: &str) {
        if !self.save(app) {
            return;
        }
        self.read_note(app, path);
    }
    fn read_note(&mut self, app: &mut MailApp, path: &str) {
        match command(app, "vault.read", json!({"path":path})) {
            Ok(v) => {
                if let Some(text) = v["text"].as_str() {
                    self.document = Some(Document { path: path.into(), text: text.into(), original: text.into() });
                    self.backlinks = strings(&v["backlinks"]);
                    self.error = None;
                    self.blocked = false;
                }
            }
            Err(e) => self.error = Some(e),
        }
    }
    fn create(&mut self, app: &mut MailApp, copy: bool) {
        if !copy && !self.save(app) {
            return;
        }
        let mut path = self.new_path.trim().to_string();
        if path.is_empty() {
            self.error = Some(tl!("Enter a note name").into());
            return;
        }
        if !path.ends_with(".md") && !path.ends_with(".markdown") {
            path.push_str(".md");
        }
        let text = if copy { self.document.as_ref().map(|d| d.text.as_str()).unwrap_or("") } else { "" };
        match command(app, "vault.create", json!({"path":path,"text":text})) {
            Ok(_) => {
                // A saved copy keeps every edit before the old buffer is released.
                if copy {
                    self.document = None;
                }
                self.new_path.clear();
                self.query.clear();
                self.refresh(app);
                self.open_note(app, &path);
            }
            Err(e) => self.error = Some(e),
        }
    }
    fn tick(&mut self, app: &mut MailApp) {
        if let Some(rx) = &self.picker {
            match rx.try_recv() {
                Ok(paths) => {
                    self.picker = None;
                    if let Some(path) = paths.and_then(|p| p.into_iter().next()) {
                        self.open_vault(app, &path);
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.picker = None,
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if !self.blocked && self.document.as_ref().is_some_and(Document::dirty) {
            if crate::now_ms() - self.edited >= 1500.0 {
                self.save(app);
            } else {
                if let Some(ctx) = &app.ctx {
                    ctx.request_repaint_after(std::time::Duration::from_millis(200));
                }
            }
        }
    }
}
fn strings(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default()
}
pub fn save(app: &mut MailApp) -> bool {
    let mut state = std::mem::take(&mut app.notes_editor);
    let saved = state.save(app);
    app.notes_editor = state;
    saved
}
pub fn tick(app: &mut MailApp) {
    let mut state = std::mem::take(&mut app.notes_editor);
    state.tick(app);
    app.notes_editor = state;
}
pub fn show(app: &mut MailApp, ui: &mut Ui) {
    let mut state = std::mem::take(&mut app.notes_editor);
    ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
    ui.spacing_mut().button_padding = egui::vec2(12.0, 7.0);
    ui.spacing_mut().interact_size.y = 32.0;
    if !state.restored {
        state.preview = true;
        state.restored = true;
        if app.session.vault.is_some() {
            state.refresh(app);
        } else if let Some(path) = app.ui.notes_vault.clone() {
            state.open_vault(app, &path);
        }
    }
    egui::Frame::NONE.inner_margin(egui::Margin::symmetric(16, 12)).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.heading(tl!("Notes"));
            if ui.add_enabled(state.picker.is_none() && app.services.file_dialog.is_some(), egui::Button::new(tl!("Open vault…"))).clicked()
                && let Some(pick) = &app.services.file_dialog
            {
                state.picker = Some(pick(FileDialogRequest::Folder));
            }
            if let Some(vault) = &app.session.vault {
                ui.label(vault.root.file_name().unwrap_or_default().to_string_lossy());
            }
            if ui.button(tl!("Refresh")).clicked() && state.save(app) {
                state.refresh(app);
            }
            if ui.button(tl!("Save")).clicked() {
                state.save(app);
            }
            ui.separator();
            for (label, preview, split) in [(tl!("Read"), true, false), (tl!("Edit"), false, false), (tl!("Split"), false, true)] {
                if ui.selectable_label(state.preview == preview && state.split == split, label).clicked() {
                    state.preview = preview;
                    state.split = split;
                }
            }
            let dirty = state.document.as_ref().is_some_and(Document::dirty);
            ui.small(if dirty { tl!("Unsaved") } else { tl!("Saved") });
        });
    });
    if let Some(error) = state.error.clone() {
        ui.colored_label(ui.visuals().error_fg_color, error);
        if state.blocked {
            ui.horizontal(|ui| {
                ui.label(tl!("Edits retained. Save a copy with a new name below."));
                if ui.button(tl!("Reload from disk")).clicked() {
                    state.confirm_reload = true;
                }
            });
        }
    }
    if state.confirm_reload {
        ui.horizontal(|ui| {
            ui.label(tl!("Discard unsaved edits and reload this note?"));
            if ui.button(tl!("Discard edits and reload")).clicked() {
                if let Some(path) = state.document.as_ref().map(|d| d.path.clone()) {
                    state.read_note(app, &path);
                }
                state.confirm_reload = false;
            }
            if ui.button(tl!("Keep editing")).clicked() {
                state.confirm_reload = false;
            }
        });
    }
    if app.session.vault.is_none() {
        ui.label(tl!("Open an Obsidian vault or any folder of Markdown notes."));
        ui.small(tl!("Files stay in your vault. .obsidian settings and plugins are left untouched."));
    } else {
        egui::Panel::left("vault_tree").default_size(240.0).size_range(180.0..=420.0).resizable(true).frame(egui::Frame::NONE.inner_margin(12)).show(
            ui,
            |ui| {
                let changed = ui
                    .add(
                        egui::TextEdit::singleline(&mut state.query)
                            .margin(egui::vec2(8.0, 7.0))
                            .desired_width(f32::INFINITY)
                            .hint_text(tl!("Search notes and contents")),
                    )
                    .changed();
                if changed {
                    state.refresh(app);
                }
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut state.new_path)
                            .margin(egui::vec2(8.0, 7.0))
                            .desired_width((ui.available_width() - 70.0).max(70.0))
                            .hint_text(tl!("New note name")),
                    );
                    let copy = state.blocked;
                    if ui.button(if copy { tl!("Save copy") } else { tl!("New") }).clicked() {
                        state.create(app, copy);
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical().id_salt("vault_files").show(ui, |ui| {
                    let mut open = None;
                    let selected = state.document.as_ref().map(|d| d.path.as_str());
                    state.tree.show(ui, selected, &mut open);
                    if let Some(path) = open {
                        state.open_note(app, &path);
                    }
                });
            },
        );
        egui::CentralPanel::default().frame(egui::Frame::NONE.inner_margin(20)).show(ui, |ui| {
            let mut follow = None;
            if let Some(doc) = &mut state.document {
                ui.label(egui::RichText::new(&doc.path).small().weak());
                ui.add_space(12.0);
                let links = mailcraft_engine::vault::wiki_links(&doc.text);
                egui::Panel::right("vault_links").default_size(190.0).resizable(true).frame(egui::Frame::NONE.inner_margin(12)).show(ui, |ui| {
                    ui.strong(tl!("Links"));
                    for target in links {
                        if ui.link(&target).clicked() {
                            match app.session.vault.as_ref().ok_or("No vault".to_string()).and_then(|v| v.resolve(&doc.path, &target)) {
                                Ok(path) => follow = Some(path),
                                Err(e) => state.error = Some(e),
                            }
                        }
                    }
                    ui.separator();
                    ui.strong(tl!("Backlinks"));
                    for path in &state.backlinks {
                        if ui.link(path).clicked() {
                            follow = Some(path.clone());
                        }
                    }
                });
                if state.split {
                    ui.columns(2, |columns| {
                        editor(&mut columns[0], doc, &mut state.edited);
                        egui::ScrollArea::vertical().id_salt("markdown_preview").show(&mut columns[1], |ui| preview(ui, &doc.text));
                    });
                } else if state.preview {
                    egui::ScrollArea::vertical().id_salt("markdown_preview").show(ui, |ui| preview(ui, &doc.text));
                } else {
                    editor(ui, doc, &mut state.edited);
                }
            } else {
                ui.label(tl!("Choose a note or create one."));
            }
            if let Some(path) = follow {
                state.open_note(app, &path);
            }
        });
    }
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
    app.notes_editor = state;
}
fn editor(ui: &mut Ui, doc: &mut Document, edited: &mut f64) {
    egui::ScrollArea::vertical().id_salt("markdown_editor").show(ui, |ui| {
        if ui
            .add_sized(ui.available_size(), egui::TextEdit::multiline(&mut doc.text).font(egui::TextStyle::Monospace).desired_width(f32::INFINITY))
            .changed()
        {
            *edited = crate::now_ms();
        }
    });
}
/// Bounded CommonMark rendering. Raw HTML and remote media remain inert.
fn preview(ui: &mut Ui, text: &str) {
    egui::Frame::NONE.inner_margin(egui::Margin::symmetric(24, 16)).show(ui, |ui| {
        ui.set_max_width(760.0);
        for job in markdown(text, &crate::theme::Tokens::get(ui.ctx())) {
            ui.add(egui::Label::new(job).wrap());
            ui.add_space(8.0);
        }
    });
}
pub(crate) fn markdown(text: &str, tokens: &crate::theme::Tokens) -> Vec<egui::text::LayoutJob> {
    use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
    let mut blocks = Vec::new();
    let mut job = egui::text::LayoutJob::default();
    let (mut strong, mut emphasis, mut strike, mut link, mut code, mut quote) = (0usize, 0usize, 0usize, 0usize, false, 0usize);
    let mut size = 16.0;
    let options = Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_TABLES | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS;
    let mut metadata = false;
    for event in Parser::new_ext(text, options).take(200_000) {
        let mut content = None;
        let mut flush = false;
        match event {
            Event::Start(Tag::MetadataBlock(_)) => metadata = true,
            Event::End(TagEnd::MetadataBlock(_)) => metadata = false,
            _ if metadata => continue,
            Event::Start(Tag::Strong) => strong += 1,
            Event::End(TagEnd::Strong) => strong = strong.saturating_sub(1),
            Event::Start(Tag::Emphasis) => emphasis += 1,
            Event::End(TagEnd::Emphasis) => emphasis = emphasis.saturating_sub(1),
            Event::Start(Tag::Strikethrough) => strike += 1,
            Event::End(TagEnd::Strikethrough) => strike = strike.saturating_sub(1),
            Event::Start(Tag::Link { .. }) => link += 1,
            Event::End(TagEnd::Link) => link = link.saturating_sub(1),
            Event::Start(Tag::Heading { level, .. }) => {
                size = match level {
                    pulldown_cmark::HeadingLevel::H1 => 30.0,
                    pulldown_cmark::HeadingLevel::H2 => 24.0,
                    pulldown_cmark::HeadingLevel::H3 => 20.0,
                    _ => 18.0,
                };
                strong += 1;
            }
            Event::End(TagEnd::Heading(_)) => {
                flush = true;
                strong = strong.saturating_sub(1);
            }
            Event::Start(Tag::CodeBlock(_)) => code = true,
            Event::End(TagEnd::CodeBlock) => {
                code = false;
                flush = true;
            }
            Event::Start(Tag::BlockQuote(_)) => quote += 1,
            Event::End(TagEnd::BlockQuote(_)) => quote = quote.saturating_sub(1),
            Event::Start(Tag::Item) => content = Some("•  ".to_string()),
            Event::End(TagEnd::Paragraph | TagEnd::Item | TagEnd::TableRow) => flush = true,
            Event::End(TagEnd::TableCell) => content = Some("    ".to_string()),
            ref value @ (Event::Text(_) | Event::Code(_)) => {
                let inline_code = matches!(value, Event::Code(_));
                let value = match value {
                    Event::Text(value) | Event::Code(value) => value,
                    _ => continue,
                };
                let format = egui::TextFormat {
                    font_id: if code || inline_code {
                        egui::FontId::monospace(14.0)
                    } else if strong > 0 {
                        crate::theme::bold(size)
                    } else {
                        egui::FontId::proportional(size)
                    },
                    color: if link > 0 {
                        tokens.accent_text
                    } else if quote > 0 {
                        tokens.text_dim
                    } else {
                        tokens.text
                    },
                    italics: emphasis > 0,
                    strikethrough: if strike > 0 { egui::Stroke::new(1.0, tokens.text_dim) } else { egui::Stroke::NONE },
                    background: if code || inline_code { tokens.pill_quiet } else { egui::Color32::TRANSPARENT },
                    line_height: Some(size * 1.6),
                    ..Default::default()
                };
                job.append(value, 0.0, format);
            }
            Event::SoftBreak => content = Some(" ".into()),
            Event::HardBreak => content = Some("\n".into()),
            Event::TaskListMarker(checked) => content = Some(if checked { "☑  " } else { "☐  " }.into()),
            Event::Rule => {
                content = Some("────────────────────────".into());
                flush = true;
            }
            _ => {}
        }
        if let Some(content) = content {
            job.append(&content, 0.0, egui::TextFormat { font_id: egui::FontId::proportional(size), color: tokens.text_dim, ..Default::default() });
        }
        if flush {
            if !job.text.is_empty() {
                blocks.push(std::mem::take(&mut job));
            }
            size = 16.0;
        }
    }
    if !job.text.is_empty() {
        blocks.push(job);
    }
    blocks
}

#[derive(Default)]
struct Tree {
    path: Option<String>,
    children: std::collections::BTreeMap<String, Tree>,
}
impl Tree {
    fn of(paths: &[String]) -> Self {
        let mut root = Self::default();
        for path in paths {
            let mut node = &mut root;
            for part in path.split('/') {
                node = node.children.entry(part.into()).or_default();
            }
            node.path = Some(path.clone());
        }
        root
    }
    fn show(&self, ui: &mut Ui, selected: Option<&str>, open: &mut Option<String>) {
        ui.spacing_mut().item_spacing.y = 6.0;
        for (name, node) in &self.children {
            if let Some(path) = &node.path {
                let title = name.strip_suffix(".md").or_else(|| name.strip_suffix(".markdown")).unwrap_or(name);
                if ui
                    .add_sized([ui.available_width(), 30.0], egui::Button::selectable(selected == Some(path.as_str()), title).truncate())
                    .on_hover_text(path)
                    .clicked()
                {
                    *open = Some(path.clone());
                }
            } else {
                egui::CollapsingHeader::new(name).default_open(true).show(ui, |ui| node.show(ui, selected, open));
            }
        }
    }
}

pub fn execute(app: &mut MailApp, id: &str, params: Value) -> Result<Value, String> {
    let mut state = std::mem::take(&mut app.notes_editor);
    let result = (|| {
        match id {
            "ui.openVault" => {
                if let Some(path) = params.get("path") {
                    let path = path.as_str().filter(|s| !s.is_empty()).ok_or("path is required")?;
                    state.open_vault(app, path);
                    state.restored = true;
                } else {
                    let pick = app.services.file_dialog.as_ref().ok_or("Folder picker is unavailable")?;
                    if state.picker.is_some() {
                        return Err("Folder picker is already open".into());
                    }
                    state.picker = Some(pick(FileDialogRequest::Folder));
                }
            }
            "ui.openNote" => {
                let path = params.get("path").and_then(Value::as_str).filter(|s| !s.is_empty()).ok_or("path is required")?;
                state.open_note(app, path);
            }
            "ui.saveNote" => {
                state.save(app);
            }
            _ => return Err("Unknown notes action".into()),
        }
        if let Some(error) = &state.error {
            return Err(error.clone());
        }
        app.session.view.module = mailcraft_engine::Module::Notes;
        Ok(json!({"open":state.document.as_ref().map(|d|&d.path),"dirty":state.document.as_ref().is_some_and(Document::dirty)}))
    })();
    app.notes_editor = state;
    result
}

#[cfg(test)]
#[path = "notes_view_tests.rs"]
mod tests;
