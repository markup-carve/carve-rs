//! The `%%` that the passes of a read kept (C2-I-074). Each pass shows most of them again, and each part
//! of a content needs only those in it, so both take the front of the list and leave the rest alone.
use std::borrow::Cow;

/// In descending order, so that the list grows and shrinks at the front of the content.
#[derive(Default)]
pub(super) struct SeenSigns(Vec<usize>);

/// A label that closes may show a `%%` that the pass then comes to again.
fn ascending(signs: &[usize]) -> Cow<'_, [usize]> {
    if signs.is_sorted_by(|one, next| one < next) {
        return Cow::Borrowed(signs);
    }
    let mut sorted = signs.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    Cow::Owned(sorted)
}

impl SeenSigns {
    pub(super) const fn len(&self) -> usize {
        self.0.len()
    }

    pub(super) fn first(&self) -> Option<usize> {
        self.0.last().copied()
    }

    /// The one that `behind` others stand behind.
    pub(super) fn at(&self, behind: usize) -> Option<usize> {
        self.0.get(behind).copied()
    }

    pub(super) fn clear(&mut self) {
        self.0.clear();
    }

    /// Adds those that a pass kept.
    pub(super) fn add(&mut self, kept: &[usize]) {
        let Some(last) = kept.iter().max() else {
            return;
        };
        let merged = self.with(kept, last + 1);
        while self.0.pop_if(|sign| *sign <= *last).is_some() {}
        self.0.extend(merged.iter().rev());
    }

    /// Those in front of `to` and those of `kept` there, in source order.
    pub(super) fn with(&self, kept: &[usize], to: usize) -> Vec<usize> {
        let kept = ascending(kept);
        let mut kept = kept.iter().copied().take_while(|&sign| sign < to).peekable();
        let mut seen = self.0.iter().rev().copied().take_while(|&sign| sign < to).peekable();
        let mut merged = Vec::new();
        loop {
            let next = match (seen.peek(), kept.peek()) {
                (Some(&one), Some(&other)) => one.min(other),
                (Some(&one), None) | (None, Some(&one)) => one,
                (None, None) => return merged,
            };
            seen.next_if_eq(&next);
            kept.next_if_eq(&next);
            merged.push(next);
        }
    }
}
