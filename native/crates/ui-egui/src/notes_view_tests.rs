// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: MunkiMail contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
use super::*;
use crate::Services;
use mailcraft_engine::Session;

#[test]
fn editor_keeps_conflicting_edits_and_saves_before_navigation_and_quit() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("First.md"), "# Original\n").unwrap();
    std::fs::write(dir.path().join("Second.md"), "# Second\n").unwrap();
    let mut app = MailApp::new(Session::empty(), Services::default());
    execute(&mut app, "ui.openVault", json!({"path":dir.path()})).unwrap();
    execute(&mut app, "ui.openNote", json!({"path":"First.md"})).unwrap();
    app.notes_editor.document.as_mut().unwrap().text.push_str("Local edit");
    execute(&mut app, "ui.openNote", json!({"path":"Second.md"})).unwrap();
    assert!(std::fs::read_to_string(dir.path().join("First.md")).unwrap().ends_with("Local edit"));
    app.notes_editor.document.as_mut().unwrap().text.push_str("UNSAVED");
    std::fs::write(dir.path().join("Second.md"), "External edit").unwrap();
    assert!(execute(&mut app, "ui.saveNote", json!({})).is_err());
    assert!(app.notes_editor.document.as_ref().unwrap().text.ends_with("UNSAVED"));
    assert!(!app.close_requested());
    assert_eq!(std::fs::read_to_string(dir.path().join("Second.md")).unwrap(), "External edit");
    let mut state = std::mem::take(&mut app.notes_editor);
    state.new_path = "Recovered.md".into();
    state.create(&mut app, true);
    assert!(state.error.is_none());
    assert!(std::fs::read_to_string(dir.path().join("Recovered.md")).unwrap().ends_with("UNSAVED"));
    assert_eq!(std::fs::read_to_string(dir.path().join("Second.md")).unwrap(), "External edit");
}

#[test]
fn markdown_renders_formatting_without_html_or_frontmatter() {
    let context = egui::Context::default();
    let tokens = crate::theme::Tokens::get(&context);
    let blocks =
        markdown("---\ntags: [private]\n---\n# Heading\n\n**Bold** and *italic* with `code`.\n\n<script>hidden</script>\n\n- [x] Done", &tokens);
    let text: String = blocks.iter().map(|job| job.text.as_str()).collect();
    assert!(text.contains("Heading"));
    assert!(text.contains("Bold and italic with code."));
    assert!(!text.contains("tags:"));
    assert!(!text.contains("script"));
    assert!(!text.contains("**"));
    assert!(blocks.iter().flat_map(|job| &job.sections).any(|section| section.format.italics));
    assert!(blocks.iter().flat_map(|job| &job.sections).any(|section| section.format.font_id.size == 30.0));
}
