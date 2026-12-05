// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: MunkiMail contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Obsidian-compatible folders of Markdown. Never reads plugins or changes .obsidian.
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

pub const MAX_NOTE: u64 = 4 << 20;
const MAX_ENTRIES: usize = 50_000;
const MAX_DEPTH: usize = 64;

#[derive(Clone, Debug)]
pub struct Vault {
    pub root: PathBuf,
    pub notes: Vec<String>,
}
impl Vault {
    pub fn open(root: &Path) -> Result<Self, String> {
        let root = root.canonicalize().map_err(|e| e.to_string())?;
        if !root.is_dir() {
            return Err("Choose a vault folder".into());
        }
        let mut vault = Self { root, notes: Vec::new() };
        vault.refresh()?;
        Ok(vault)
    }
    pub fn refresh(&mut self) -> Result<(), String> {
        let mut notes = Vec::new();
        let mut stack = vec![(self.root.clone(), 0)];
        let mut count = 0usize;
        while let Some((dir, depth)) = stack.pop() {
            if depth > MAX_DEPTH {
                return Err("Vault nesting exceeds 64 folders".into());
            }
            // Recheck each directory: a symlink is never followed during discovery.
            if fs::symlink_metadata(&dir).map_err(|e| e.to_string())?.file_type().is_symlink() {
                continue;
            }
            for entry in fs::read_dir(&dir).map_err(|e| e.to_string())? {
                let entry = entry.map_err(|e| e.to_string())?;
                count = count.saturating_add(1);
                if count > MAX_ENTRIES {
                    return Err("Vault exceeds 50,000 entries".into());
                }
                if entry.file_name().to_string_lossy().starts_with('.') {
                    continue;
                }
                let kind = entry.file_type().map_err(|e| e.to_string())?;
                if kind.is_symlink() {
                    continue;
                }
                let path = entry.path();
                if kind.is_dir() {
                    stack.push((path, depth.saturating_add(1)));
                } else if kind.is_file() && markdown(&path) {
                    let rel = path.strip_prefix(&self.root).map_err(|e| e.to_string())?;
                    if let Some(rel) = rel.to_str() {
                        notes.push(rel.replace('\\', "/"));
                    }
                }
            }
        }
        notes.sort_by_key(|p| p.to_lowercase());
        self.notes = notes;
        Ok(())
    }
    fn checked(&self, relative: &str, new: bool) -> Result<PathBuf, String> {
        let rel = Path::new(relative);
        if relative.is_empty()
            || relative.len() > 4096
            || relative.contains('\\')
            || !rel.components().all(|c| matches!(c, Component::Normal(n) if !n.to_string_lossy().starts_with('.')))
        {
            return Err("Use a relative path inside the vault; hidden paths and traversal are refused".into());
        }
        if !markdown(rel) {
            return Err("Notes must end in .md or .markdown".into());
        }
        let path = self.root.join(rel);
        let parent = path.parent().ok_or("Note has no parent folder")?;
        let mut part = self.root.clone();
        for c in rel.parent().unwrap_or(Path::new("")).components() {
            part.push(c);
            let meta = fs::symlink_metadata(&part).map_err(|e| e.to_string())?;
            if !meta.is_dir() || meta.file_type().is_symlink() {
                return Err("Vault folder links are refused".into());
            }
        }
        if !parent.canonicalize().map_err(|e| e.to_string())?.starts_with(&self.root) {
            return Err("Path leaves the vault".into());
        }
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_file() && !meta.file_type().is_symlink() => {}
            Err(e) if new && e.kind() == std::io::ErrorKind::NotFound => {}
            _ => return Err("Note must be an ordinary file inside the vault".into()),
        }
        Ok(path)
    }
    pub fn read(&self, relative: &str) -> Result<String, String> {
        let path = self.checked(relative, false)?;
        let mut options = fs::OpenOptions::new();
        options.read(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, libc::O_NONBLOCK | libc::O_NOFOLLOW);
        let file = options.open(&path).map_err(|e| e.to_string())?;
        if !file.metadata().map_err(|e| e.to_string())?.is_file() || !path.canonicalize().map_err(|e| e.to_string())?.starts_with(&self.root) {
            return Err("Note must be an ordinary file inside the vault".into());
        }
        if file.metadata().map_err(|e| e.to_string())?.len() > MAX_NOTE {
            return Err("Note exceeds 4 MB".into());
        }
        let mut text = String::new();
        file.take(MAX_NOTE + 1).read_to_string(&mut text).map_err(|e| e.to_string())?;
        if text.len() as u64 > MAX_NOTE {
            return Err("Note exceeds 4 MB".into());
        }
        Ok(text)
    }
    /// Optimistic conflict check. The caller retains its buffer on every error.
    pub fn save(&self, relative: &str, text: &str, expected: &str) -> Result<(), String> {
        if text.len() as u64 > MAX_NOTE {
            return Err("Note exceeds 4 MB".into());
        }
        let path = self.checked(relative, false)?;
        if self.read(relative)? != expected {
            return Err(
                "This note changed outside MunkiMail. Your edits are kept here. Save them as a new note or copy them before reloading.".into()
            );
        }
        crate::store::write_atomic(&path, text.as_bytes()).map_err(|e| e.to_string())
    }
    pub fn create(&mut self, relative: &str, text: &str) -> Result<(), String> {
        use std::io::Write;
        if text.len() as u64 > MAX_NOTE {
            return Err("Note exceeds 4 MB".into());
        }
        let path = self.checked(relative, true)?;
        let mut file = crate::store::create_private(&path).map_err(|e| e.to_string())?;
        if let Err(e) = file.write_all(text.as_bytes()).and_then(|()| file.sync_all()) {
            let _ = fs::remove_file(&path);
            return Err(e.to_string());
        }
        self.refresh()
    }
    pub fn resolve(&self, from: &str, target: &str) -> Result<String, String> {
        let target = target.split('|').next().unwrap_or("").split('#').next().unwrap_or("").trim();
        if target.is_empty() {
            return Ok(from.into());
        }
        if target.contains("://") || target.contains('\\') || Path::new(target).components().any(|c| !matches!(c, Component::Normal(_))) {
            return Err("Link must name a note inside the vault".into());
        }
        let wanted = without_extension(target);
        let nearby = Path::new(from).parent().unwrap_or(Path::new("")).join(&wanted).to_string_lossy().replace('\\', "/");
        if let Some(n) = self.notes.iter().find(|n| without_extension(n) == nearby) {
            return Ok(n.clone());
        }
        let found: Vec<_> = self
            .notes
            .iter()
            .filter(|n| {
                let n = without_extension(n);
                n == wanted || (!wanted.contains('/') && n.rsplit('/').next() == Some(wanted.as_str()))
            })
            .collect();
        match found.as_slice() {
            [note] => Ok((*note).clone()),
            [] => Err(format!("No note named '{target}'")),
            _ => Err(format!("Several notes named '{target}'; use a folder path")),
        }
    }
    pub fn search(&self, query: &str) -> Result<Vec<String>, String> {
        let query = query.to_lowercase();
        if query.is_empty() {
            return Ok(self.notes.clone());
        }
        let mut budget = 64usize << 20;
        let mut found = Vec::new();
        for note in &self.notes {
            if note.to_lowercase().contains(&query) {
                found.push(note.clone());
                continue;
            }
            let text = self.read(note)?;
            budget = budget.checked_sub(text.len()).ok_or("Search exceeds 64 MB; narrow the vault")?;
            if text.to_lowercase().contains(&query) {
                found.push(note.clone());
            }
        }
        Ok(found)
    }
    pub fn backlinks(&self, to: &str) -> Result<Vec<String>, String> {
        let mut found = Vec::new();
        let mut budget = 64usize << 20;
        for note in &self.notes {
            if note == to {
                continue;
            }
            let text = self.read(note)?;
            budget = budget.checked_sub(text.len()).ok_or("Backlinks exceed 64 MB")?;
            if wiki_links(&text).iter().any(|t| self.resolve(note, t).is_ok_and(|n| n == to)) {
                found.push(note.clone());
            }
        }
        Ok(found)
    }
}
fn markdown(path: &Path) -> bool {
    path.extension().and_then(|s| s.to_str()).is_some_and(|s| s.eq_ignore_ascii_case("md") || s.eq_ignore_ascii_case("markdown"))
}
fn without_extension(path: &str) -> String {
    if markdown(Path::new(path)) { Path::new(path).with_extension("").to_string_lossy().into_owned() } else { path.into() }
}
/// Wiki links, aliases and heading suffixes are kept verbatim; fenced code is ignored.
pub fn wiki_links(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut fence = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") || line.trim_start().starts_with("~~~") {
            fence = !fence;
            continue;
        }
        if fence {
            continue;
        }
        let mut rest = line;
        while let Some((_, after)) = rest.split_once("[[") {
            let Some((target, tail)) = after.split_once("]]") else { break };
            if target.len() <= 4096 && !target.trim().is_empty() {
                out.push(target.into());
            }
            if out.len() >= 1024 {
                return out;
            }
            rest = tail;
        }
    }
    out
}
