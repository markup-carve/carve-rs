//! The anchors GitHub gives the headings of a Markdown document: the export writes them, the GFM import reads them.

use regex::Regex;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization as _;

/// `text` in NFC.
pub(crate) fn composed(text: &str) -> Cow<'_, str> {
    if text.is_ascii() {
        Cow::Borrowed(text)
    } else {
        Cow::Owned(text.nfc().collect())
    }
}

/// The anchor of a heading text before repeats are numbered: lower case, punctuation dropped, spaces as hyphens.
pub(crate) fn anchor(text: &str) -> String {
    static DROP: LazyLock<Option<Regex>> =
        LazyLock::new(|| Regex::new(r"[^\p{L}\p{M}\p{N}\p{Pc} -]").ok());
    if text.is_ascii() {
        return text
            .bytes()
            .filter(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b' ' | b'-' | b'_'))
            .map(|byte| match byte {
                b' ' => '-',
                byte => char::from(byte.to_ascii_lowercase()),
            })
            .collect();
    }
    let lower = composed(text).to_lowercase();
    match DROP.as_ref() {
        Some(r) => r.replace_all(&lower, "").replace(' ', "-"),
        None => lower.replace(' ', "-"),
    }
}

/// The anchors the headings of one document hold so far.
#[derive(Default)]
pub(crate) struct Anchors {
    taken: HashSet<String>,
    /// The last number tried for a repeated text.
    counts: HashMap<String, usize>,
}

impl Anchors {
    /// The anchor of the next heading: a repeat counts up until the anchor is free, as in 0.1.
    pub(crate) fn claim(&mut self, base: String) -> String {
        if self.taken.insert(base.clone()) {
            return base;
        }
        let count = self.counts.entry(base.clone()).or_default();
        loop {
            *count += 1;
            let mut anchor = base.clone();
            let _ = write!(anchor, "-{count}");
            if self.taken.insert(anchor.clone()) {
                return anchor;
            }
        }
    }
}
