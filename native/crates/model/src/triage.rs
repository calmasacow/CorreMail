// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Where a message belongs, and the heuristics that guess it.
//!
//! Heuristics only: header-based rules are free, offline, and explainable
//! to the user, which matters for a feature that hides mail.

use serde::{Deserialize, Serialize};

/// The four views a message can land in. Stored as a column, not a
/// folder, so reclassifying is a local write rather than a server move.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Destination {
    /// Real mail from a human you screened in.
    Imbox,
    /// Newsletters and updates, read on your schedule.
    Feed,
    /// Receipts, shipping, invoices. Quiet and searchable.
    PaperTrail,
    /// Awaiting a screening decision.
    Screener,
}

/// A standing decision about a sender, set by the user in the Screener.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SenderVerdict {
    /// Approved: route to this destination from now on.
    Allow(Destination),
    /// Screened out. Filtered from views, never deleted, always searchable.
    Dismiss,
}

/// The headers the classifier needs. A borrowed view so callers can
/// build it from `mail-parser` output without allocating a copy.
#[derive(Debug, Default, Clone, Copy)]
pub struct Headers<'a> {
    pub from: &'a str,
    pub subject: &'a str,
    /// Any `List-Id` / `List-Unsubscribe` present.
    pub has_list_header: bool,
    /// `Auto-Submitted:` present and not `no`.
    pub auto_submitted: bool,
    /// `Precedence:` is `bulk`, `list`, or `junk`.
    pub bulk_precedence: bool,
}

/// A guess, with the reason, so the Screener can explain itself.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Suggestion {
    pub destination: Destination,
    /// Human-readable justification shown in the Screener row.
    pub reason: String,
}

/// Subject/sender fragments that reliably mark transactional paperwork.
/// Matched case-insensitively against the subject.
const PAPER_TRAIL_SUBJECT: &[&str] = &[
    "receipt",
    "invoice",
    "order confirmation",
    "your order",
    "has shipped",
    "shipping confirmation",
    "tracking number",
    "payment received",
    "payment confirmation",
    "statement is ready",
    "booking confirmation",
    "itinerary",
];

/// Localparts used by no-reply automation. A sender here is never a
/// human waiting on a reply, so it must not reach the Imbox.
const NOREPLY_LOCALPARTS: &[&str] = &["no-reply", "noreply", "donotreply", "do-not-reply", "bounce", "mailer-daemon", "postmaster"];

/// Guess a destination for a message from an unknown sender.
///
/// Order matters: paperwork is checked before bulk, because a shipping
/// notice usually carries list headers too and belongs in Paper Trail,
/// not the Feed.
pub fn suggest(h: Headers<'_>) -> Suggestion {
    let subject = h.subject.to_lowercase();
    let from = h.from.trim().to_lowercase();

    if let Some(hit) = PAPER_TRAIL_SUBJECT.iter().find(|p| subject.contains(**p)) {
        return Suggestion { destination: Destination::PaperTrail, reason: format!("subject mentions \"{hit}\"") };
    }

    if h.has_list_header {
        return Suggestion { destination: Destination::Feed, reason: "has mailing-list headers".into() };
    }

    if h.bulk_precedence {
        return Suggestion { destination: Destination::Feed, reason: "sent with bulk precedence".into() };
    }

    let localpart = from.split('@').next().unwrap_or_default();
    if NOREPLY_LOCALPARTS.iter().any(|n| localpart.contains(n)) {
        return Suggestion { destination: Destination::Feed, reason: "sent from a no-reply address".into() };
    }

    if h.auto_submitted {
        return Suggestion { destination: Destination::Feed, reason: "automatically generated".into() };
    }

    Suggestion { destination: Destination::Imbox, reason: "looks like a person".into() }
}
