//! What the source hides from comrak, and how the text read from it gets it back.

use super::numeric_refs;

/// The source comrak reads in place of the authored one.
pub(super) struct Masks {
    numbers: Option<numeric_refs::Repair>,
    labels: Option<LongLabels>,
}

impl Masks {
    pub(super) fn new(input: &str, gfm: bool) -> Self {
        let numbers = numeric_refs::Repair::new(input);
        let source = numbers.as_ref().map_or(input, numeric_refs::Repair::source);
        let labels = gfm.then(|| LongLabels::new(source)).flatten();
        Self { numbers, labels }
    }

    pub(super) fn source(&self) -> Option<&str> {
        let labels = self.labels.as_ref().map(|labels| labels.text.as_str());
        labels.or_else(|| self.numbers.as_ref().map(numeric_refs::Repair::source))
    }

    /// `text` with the authored spelling, or `None` if it holds none of the masks.
    pub(super) fn restore_text(&self, text: &str) -> Option<String> {
        let labels = self.labels.as_ref().and_then(|labels| labels.restore(text));
        let read = labels.as_deref().unwrap_or(text);
        let numbers = self.numbers.as_ref().and_then(|n| n.restore_text(read));
        numbers.or(labels)
    }
}

const LONGEST: usize = 999;

/// micromark reads a GFM note label of more than 999 UTF-16 units as text, while comrak
/// takes any length. The caret of such a definition becomes a control character of the
/// same width, so comrak finds no note and no source position moves.
struct LongLabels {
    text: String,
    key: char,
}

impl LongLabels {
    fn new(input: &str) -> Option<Self> {
        if input.len() <= LONGEST || !input.contains("[^") {
            return None;
        }
        let long: Vec<usize> = input
            .match_indices("[^")
            .filter(|&(at, _)| {
                input.get(at + 2..).is_some_and(defines_long_label) && opens_definition(input, at)
            })
            .map(|(at, _)| at + 1)
            .collect();
        if long.is_empty() {
            return None;
        }
        let decoded = numeric_refs::decoded_source(input);
        let key = ('\u{1}'..='\u{8}')
            .chain('\u{e}'..='\u{1f}')
            .find(|&key| !input.contains(key) && !decoded.contains(key))?;
        let mut text = String::with_capacity(input.len());
        let mut from = 0;
        for caret in long {
            text.push_str(input.get(from..caret)?);
            text.push(key);
            from = caret + 1;
        }
        text.push_str(input.get(from..)?);
        Some(Self { text, key })
    }

    fn restore(&self, text: &str) -> Option<String> {
        text.contains(self.key).then(|| text.replace(self.key, "^"))
    }
}

/// Whether only the markers of containers stand before `at` on its line, so that comrak reads
/// a note definition there and not, say, a destination.
fn opens_definition(input: &str, at: usize) -> bool {
    let line = input.get(..at).unwrap_or_default();
    let mut before = line.rsplit(['\n', '\r']).next().unwrap_or_default();
    loop {
        before = before.trim_end_matches(|c: char| {
            c.is_ascii_digit() || matches!(c, ' ' | '\t' | '>' | '-' | '+' | '*' | '.' | ')')
        });
        let outer = before
            .strip_suffix("]:")
            .and_then(|label| label.rsplit_once("[^"));
        match outer {
            Some((outer, label)) if !label.contains(']') => before = outer,
            _ => return before.is_empty(),
        }
    }
}

/// Whether `rest`, the source after `[^`, ends a label that is too long at a `]:`.
fn defines_long_label(rest: &str) -> bool {
    let mut size = 0;
    let mut chars = rest.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            ']' => return size > LONGEST && chars.peek() == Some(&':'),
            '[' | ' ' | '\t' | '\r' | '\n' => return false,
            _ => size += ch.len_utf16(),
        }
        if ch == '\\'
            && chars
                .next_if(|next| matches!(next, '[' | '\\' | ']'))
                .is_some()
        {
            size += 1;
        }
    }
    false
}
