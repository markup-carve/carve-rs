//! The notes that an export still writes after a profile, and the losses that stand in them.

use super::order::{Reached, sort};
use std::collections::{HashMap, HashSet};

/// C2-H-094: the notes a reference left by the degraded forms keeps written,
/// from the body outward; a note without one writes nothing.
fn live_notes(mut live: HashSet<String>, notes: Vec<(String, Vec<String>)>) -> HashSet<String> {
    // The first definition of a key is the note; a later one is never written.
    let mut unread = HashMap::new();
    for (key, refs) in notes {
        unread.entry(key).or_insert(refs);
    }
    let mut pending: Vec<String> = live.iter().cloned().collect();
    while let Some(key) = pending.pop() {
        for next in unread.remove(&key).into_iter().flatten() {
            if live.insert(next.clone()) {
                pending.push(next);
            }
        }
    }
    live
}

/// C2-H-094: the notes that an export writes. `gone` holds the references that the profile removed, each with the index
/// in `notes` of its definition. A note that no reference reached before the profile stays.
pub(super) fn written_notes(
    live: HashSet<String>,
    notes: Vec<(String, Vec<String>)>,
    gone: Vec<(Option<usize>, String)>,
) -> HashSet<String> {
    let mut reaching = live.clone();
    let mut reached = notes.clone();
    for (owner, key) in gone {
        match owner.and_then(|at| reached.get_mut(at)) {
            Some((_, refs)) => refs.push(key),
            None => {
                reaching.insert(key);
            }
        }
    }
    let reached = live_notes(reaching, reached);
    let keys: Vec<String> = notes.iter().map(|(key, _)| key.clone()).collect();
    let mut written = live_notes(live, notes);
    written.extend(keys.into_iter().filter(|key| !reached.contains(key)));
    written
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

#[cfg(test)]
mod tests {
    use super::written_notes;

    /// The keys of `notes` that are written, where the body names `live` and `gone` is removed.
    fn written(
        live: &[&str],
        notes: &[(&str, &[&str])],
        gone: &[(Option<usize>, &str)],
    ) -> Vec<String> {
        let owned = |keys: &[&str]| keys.iter().map(ToString::to_string).collect::<Vec<_>>();
        let kept = written_notes(
            owned(live).into_iter().collect(),
            notes
                .iter()
                .map(|(key, refs)| ((*key).to_string(), owned(refs)))
                .collect(),
            gone.iter()
                .map(|(owner, key)| (*owner, (*key).to_string()))
                .collect(),
        );
        let keys = notes.iter().map(|(key, _)| (*key).to_string());
        keys.filter(|key| kept.contains(key)).collect()
    }

    #[test]
    fn c2_h_094_a_note_goes_with_its_last_reference() {
        let chain: &[(&str, &[&str])] = &[("a", &["b"]), ("b", &["a"]), ("c", &[])];
        assert_eq!(written(&[], chain, &[(None, "a")]), ["c"]);
        assert_eq!(written(&["b"], chain, &[(None, "a")]), ["a", "b", "c"]);
        assert_eq!(written(&[], chain, &[]), ["a", "b", "c"]);
        let split: &[(&str, &[&str])] = &[("a", &[]), ("b", &[])];
        assert_eq!(written(&["a"], split, &[(Some(0), "b")]), ["a"]);
        let twice: &[(&str, &[&str])] = &[("a", &["b"]), ("a", &["c"]), ("b", &[]), ("c", &[])];
        assert_eq!(written(&["a"], twice, &[(None, "c")]), ["a", "a", "b"]);
    }
}
