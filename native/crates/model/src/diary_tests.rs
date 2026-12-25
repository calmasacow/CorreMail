// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: Corre contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
use crate::Message;
use crate::diary::*;

fn rev(id: u64, message_id: &str, uid: u32, replaces: &[&str]) -> Message {
    Message { id, uid, message_id: message_id.into(), references: replaces.iter().map(|r| r.to_string()).collect(), ..Default::default() }
}

fn shape(messages: &[Message]) -> (Vec<u64>, Vec<(u64, bool)>) {
    let all = entries(messages.iter());
    assert_eq!(all.len(), 1);
    (all[0].heads.iter().map(|m| m.id).collect(), all[0].replaced.iter().map(|(m, safe)| (m.id, *safe)).collect())
}

#[test]
fn ids_round_trip_and_others_are_no_entries() {
    let key = token(1);
    let id = revision_id(&key, 2, false);
    assert_eq!(entry_of(&id), Some(key.as_str()));
    assert_ne!(revision_id(&key, 2, false), id);
    for bad in [
        "",
        "corre-journal.",
        "corre-journal.@corre.invalid",
        "corre-journal.é.é@corre.invalid",
        "x@example.org",
        &id.to_uppercase(),
        &format!("{id} "),
    ] {
        assert_eq!(entry_of(bad), None, "{bad}");
    }
    assert!(entries([rev(1, "x@example.org", 1, &[])].iter()).is_empty());
}

#[test]
fn an_edit_replaces_and_two_edits_of_one_are_a_conflict() {
    let key = token(1);
    let [a, b, c, d] = [1, 2, 3, 4].map(|n| revision_id(&key, n, false));
    assert_eq!(shape(&[rev(1, &a, 5, &[]), rev(2, &b, 0, &[&a])]), (vec![2], vec![(1, false)]), "not on the server: the old one stays");
    assert_eq!(shape(&[rev(1, &a, 5, &[]), rev(2, &b, 6, &[&a])]), (vec![2], vec![(1, true)]));
    let fork = [rev(1, &a, 5, &[]), rev(2, &b, 6, &[&a]), rev(3, &c, 7, &[&a])];
    assert_eq!(shape(&fork), (vec![2, 3], vec![(1, true)]));
    let [x, y, z] = fork;
    assert_eq!(shape(&[x, y, z, rev(4, &d, 8, &[&b, &c])]), (vec![4], vec![(1, true), (2, true), (3, true)]));
}

#[test]
fn a_ring_of_revisions_hides_nothing() {
    let key = token(1);
    let [a, b, c] = [1, 2, 3].map(|n| revision_id(&key, n, false));
    assert_eq!(shape(&[rev(1, &a, 5, &[&b]), rev(2, &b, 6, &[&a])]), (vec![1, 2], vec![]));
    assert_eq!(shape(&[rev(1, &a, 5, &[&b]), rev(2, &b, 6, &[&a]), rev(3, &c, 7, &[])]).0, vec![3, 1, 2]);
    assert_eq!(shape(&[rev(1, &a, 5, &[&a])]), (vec![1], vec![]), "one that names itself");
    // Another entry's revision has no say.
    let other = revision_id(&token(9), 1, false);
    assert_eq!(entries([rev(1, &a, 5, &[]), rev(2, &other, 6, &[&a])].iter()).iter().map(|e| e.heads.len()).sum::<usize>(), 2);
}
