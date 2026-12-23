//! The notes that an export still writes after a profile, and the losses that stand in them.

use super::order::{Reached, sort};
use std::collections::HashSet;

/// C2-H-094: the notes a reference left by the degraded forms keeps written,
/// from the body outward; a note without one writes nothing.
pub(super) fn live_notes(
    mut live: HashSet<String>,
    mut notes: Vec<(String, Vec<String>)>,
) -> HashSet<String> {
    // The first definition of a key is the note; a later one is never written.
    let mut keys = HashSet::new();
    notes.retain(|(key, _)| keys.insert(key.clone()));
    loop {
        let before = notes.len();
        notes.retain(|(key, refs)| {
            if !live.contains(key) {
                return true;
            }
            live.extend(refs.iter().cloned());
            false
        });
        if notes.len() == before {
            return live;
        }
    }
}

/// The losses in the order of the export, without those in a note that it does not write (C2-H-205). `notes` holds the
/// key of each definition; only the first of a key is the note.
pub(super) fn written_losses(
    losses: Vec<(Option<usize>, Reached)>,
    notes: Vec<String>,
    live: &HashSet<String>,
) -> Vec<Reached> {
    let mut seen = HashSet::new();
    let written: Vec<bool> = notes
        .into_iter()
        .map(|key| live.contains(&key) && seen.insert(key))
        .collect();
    let is_written = |note: usize| written.get(note).copied().unwrap_or(false);
    let mut out: Vec<Reached> = losses
        .into_iter()
        .filter(|(note, _)| note.is_none_or(is_written))
        .map(|(_, loss)| loss)
        .collect();
    sort(&mut out);
    out
}
