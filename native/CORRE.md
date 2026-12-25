# Corre native base

Active desktop app, forked from MailCraft at upstream commit
0d3d9090e23643992356ca9bcd5b0202b57363a9. Upstream crate names and the `.mailcraft`
mailbox format remain internal; the app name, window, icon, settings folders and mail
headers are Corre. Upstream copyright, licences, contributor credits and asset
attributions remain.

Run with `cargo run --release -p mailcraft` from this folder. No sample mailbox is loaded.

Settings and the mailbox live in `~/Library/Application Support/Corre` (macOS),
`%APPDATA%\Corre` (Windows) or `~/.config/corre` (Linux).

## Upgrading from MunkiMail

The first start moves an earlier MunkiMail install into place: the settings folder
(`MunkiMail` / `munkimail-native`) is renamed, and passwords and sign-in tokens remembered
under `MunkiMail` in the system's credential store are copied under `Corre` (the old
entries are left, so an older build still works). Mail already carrying `X-MunkiMail-…`
or `X-MailCraft-…` notes is read as before.

## Omarchy theme

On an Omarchy desktop, File › Options › Interface theme (and the ribbon's theme menu) offers
Follow Omarchy. Corre then takes its colours from the desktop's current theme
(`~/.local/state/omarchy/current/theme/colors.toml`) and changes with it within a second. Colours
too close to read are moved apart. The Accent and Dark theme options wait meanwhile; High contrast
keeps its own colours. Elsewhere the choice isn't shown.

## Mail organisation

- MeBox: Inbox mail from senders approved for MeBox.
- Buffers: Inbox mail from senders not screened for that account.
- Feeds: approved newsletters and updates.
- Trails: approved receipts and other paperwork.
- Round2its and Asides: independent local stacks.
- Screen a sender from the selected message in Buffers. Choose MeBox, Feeds,
  Trails or Dismiss. Applies to that sender in this account, including future mail.
  Dismiss hides from destination views; mail remains in its original server folder.
- File locally changes one message's destination; stacks do not move it.
- Right-click YOUR SPACE: All first, then configured accounts.
- Server folders remain below the special views.

Screening, destinations and stacks are local mailbox data, never server folders,
rules, labels or message flags. Read/unread uses normal synchronisation.
Explicit ordinary server operations remain available.

OAuth needs this fork's provider registrations, supplied in account settings or
through `MAILCRAFT_MS_CLIENT_ID`, `MAILCRAFT_GOOGLE_CLIENT_ID` and
`MAILCRAFT_GOOGLE_CLIENT_SECRET`. Upstream registration and report-relay defaults
are cleared. Upstream update checking and installation are disabled.

## Journal

The Journal button opens today's page: type, and it is saved. Pages live in one IMAP account the
owner picks, as ordinary plain-text (Markdown) messages in a folder named `Journal`, so
Send/Receive keeps them in step on every computer. The mail provider can read them unless the
journal is encrypted (below). Other kinds of account can't keep the journal yet.

An edit is a new message whose `References` name what it replaces; the old one is deleted only
once the new one is on the server. A page changed on two computers shows both versions until the
owner keeps one or both. Deleted pages go to Deleted Items. The download limit does not apply to
the folder. Format: `crates/model/src/diary.rs`; commands: `diary.*`. Text only, no attachments.
On Gmail, pages also show in All Mail.

**Encryption** is optional: **Encrypt with a password…** when the journal is begun, or
**More › Encrypt journal…** later, which replaces the pages already there. Each page is then an
OpenPGP message (RFC 9580: Argon2, AES-256 with OCB; `crates/openpgp/src/password.rs`), its title
inside, its subject only "Journal", here and on the server. The password is asked for once on each
computer and kept in the system's credential store when sign-ins are remembered; it is never in the
mailbox file or a command (`Session::open_diary`). While the journal is locked nothing is written
to it. What it doesn't do:

- A forgotten password can't be recovered, and neither can the pages.
- Dates, sizes and times of edits stay visible to the provider.
- Copies made before (Deleted Items, Gmail's All Mail, a provider's backups) may stay readable.
- While it is open, whatever may use Corre's commands (an agent the owner lets in) reads it.
- There is no change of password and no way back to unencrypted pages yet.

## Vault notes

Open Notes, then Open vault…; select an Obsidian vault or any Markdown folder.
Reads `.md` and `.markdown` directly, including subfolders. `.obsidian`, hidden
folders and symbolic links are excluded. Plugins never execute.

Source editing, Markdown reading view, split preview, filename/content search,
new notes, wiki links with aliases and heading suffixes, and backlinks.
Frontmatter, tags and other source text remain in the files. Links resolve
relative paths or unique note names; ambiguous names require a folder path.

Edits autosave after 1.5 seconds; save before switching notes/vaults or quitting.
Atomic writes compare disk content with the originally opened content. A conflict
leaves the file alone and retains the editing buffer; Save copy creates a new
note without overwriting an existing file. Reload requires explicit confirmation.
Limits: 4 MB per note, 50,000 discovered entries, 64 folder levels.

Canvas, graph view, Obsidian plugin syntax and attachment previews are not yet
implemented. Tests use synthetic files and accounts, never real mail servers.
