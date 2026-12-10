//! Input rewrites that need comrak's first reading of the input. Each puts a
//! key into the input; the second reading carries it, and [`Keys::settle`]
//! turns it back into what the 0.1 importer gave. The table pipe rewrite needs
//! no reading and runs before the first one (`pipes`).

use super::enclosing::enclosing;
use comrak::nodes::{AstNode, NodeValue, Sourcepos};

mod cell_labels;
mod escaped_email;
pub(super) mod isolate;
pub(super) mod pipes;
mod quote_cap;

pub(super) struct Keys {
    /// The escaped plus of an email literal (carve#7113).
    email: String,
    /// An escaped `.`, `-` or `_` inside that literal, in this order.
    chars: [String; 3],
    /// The pipe of a label that a table cell decodes (carve-rs#5346).
    label: String,
    /// Nothing: it keeps comrak from reading a bracketed address as a pointy autolink.
    void: String,
}

const ESCAPED: [u8; 3] = *b".-_";

impl Keys {
    pub(super) fn new(marker: &str) -> Self {
        Self {
            email: format!("{marker}mail"),
            chars: ["dot", "dash", "low"].map(|name| format!("{marker}{name}")),
            // Punctuation at both ends flanks emphasis as the pipe does.
            label: format!("\u{203d}{marker}pipe\u{203d}"),
            void: format!("{marker}void"),
        }
    }

    pub(super) fn label(&self) -> &str {
        &self.label
    }

    /// The input to read again, or `None` when the first reading stands.
    pub(super) fn rewrite<'a>(
        &self,
        input: &str,
        root: &'a AstNode<'a>,
        gfm: bool,
        pipe: Option<char>,
    ) -> Option<String> {
        // CommonMark has no extended email autolink to read an escape into.
        let email = gfm && input.contains('@') && has_email_escape(input);
        // carve-js caps quotes in GFM only; CommonMark refuses the deeper tree.
        let deep = gfm && quote_cap::may_reach(input);
        let pipe = pipe.filter(|_| gfm);
        let control = gfm && super::control_url::may_refuse_url(input);
        if !email && !deep && !control && pipe.is_none() {
            return None;
        }
        let starts = line_starts(input);
        let mut edits = Vec::new();
        if let Some(pipe) = pipe {
            cell_labels::edits(input, &starts, root, pipe, &mut edits);
        }
        if deep {
            quote_cap::edits(input, &starts, root, &mut edits);
        }
        if email {
            let runs = text_runs(&starts, root, input);
            email_edits(input, &runs, &mut edits);
            escaped_email::edits(input, &runs, &mut edits);
        }
        if control {
            let escapes = super::control_url::control_autolink_starts(root, input)
                .into_iter()
                .chain(super::control_url::refused_url_colons(root, input));
            edits.extend(escapes.map(|at| (at, at, Edit::Insert("\\"))));
        }
        self.apply(input, edits)
    }

    fn apply(&self, input: &str, mut edits: Vec<(usize, usize, Edit)>) -> Option<String> {
        if edits.is_empty() {
            return None;
        }
        edits.sort_unstable();
        edits.dedup();
        let mut out = String::with_capacity(input.len() + edits.len() * self.email.len());
        let mut at = 0;
        for (start, end, edit) in edits {
            out.push_str(input.get(at..start)?);
            out.push_str(match edit {
                Edit::Email => &self.email,
                Edit::Char(n) => self.chars.get(n).map_or("", String::as_str),
                Edit::Drop => "",
                Edit::Label => &self.label,
                Edit::Void => &self.void,
                Edit::Insert(text) => text,
            });
            at = end;
        }
        out.push_str(input.get(at..)?);
        Some(out)
    }

    /// The second reading with every key read back.
    pub(super) fn settle<'a>(
        &self,
        arena: &'a comrak::Arena<'a>,
        input: &str,
        root: &'a AstNode<'a>,
    ) {
        let starts = line_starts(input);
        let nodes: Vec<_> = root.descendants().collect();
        for node in nodes {
            let mut data = node.data.borrow_mut();
            let email = match &mut data.value {
                NodeValue::Text(text) => {
                    if let Some(settled) = self.read_back(text) {
                        *text = settled.into();
                    }
                    false
                }
                NodeValue::Link(link) | NodeValue::Image(link) => {
                    let email = self.keyed(&link.url);
                    if let Some(settled) = self.read_back(&link.url) {
                        link.url = settled;
                    }
                    // An extended autolink already stands between literal brackets.
                    email
                        && span(&starts, data.sourcepos, input.len())
                            .is_some_and(|(at, _)| input.as_bytes().get(at) == Some(&b'<'))
                }
                _ => false,
            };
            drop(data);
            if email {
                let text = |t: &'static str| arena.alloc(NodeValue::Text(t.into()).into());
                node.insert_before(text("<"));
                node.insert_after(text(">"));
            }
        }
    }
}

impl Keys {
    fn keyed(&self, text: &str) -> bool {
        [&self.email, &self.void]
            .into_iter()
            .chain(&self.chars)
            .any(|key| text.contains(key.as_str()))
    }

    /// `text` with every key turned back into its character.
    pub(super) fn read_back(&self, text: &str) -> Option<String> {
        if !self.keyed(text) && !text.contains(self.label.as_str()) {
            return None;
        }
        let mut out = text
            .replace(&self.email, "+")
            .replace(&self.label, "|")
            .replace(&self.void, "");
        for (key, ch) in self.chars.iter().zip(ESCAPED) {
            out = out.replace(key, std::str::from_utf8(&[ch]).unwrap_or_default());
        }
        Some(out)
    }
}

impl Keys {
    /// `text` with each label stand-in spelled as the escaped pipe it took.
    pub(super) fn escaped_label(&self, text: &str) -> Option<String> {
        text.contains(&self.label)
            .then(|| text.replace(&self.label, "\\|"))
    }
}

/// The byte ranges of text outside authored links, each run of adjacent text nodes
/// joined, as cmark-gfm's email scan reads one text node.
fn text_runs<'a>(starts: &[usize], root: &'a AstNode<'a>, input: &str) -> Vec<(usize, usize)> {
    let len = input.len();
    let authored = |n: &'a AstNode<'a>| {
        let data = n.data.borrow();
        matches!(data.value, NodeValue::Link(_) | NodeValue::Image(_))
            && span(starts, data.sourcepos, len)
                .is_none_or(|(at, _)| matches!(input.as_bytes().get(at), Some(b'[' | b'!')))
    };
    let mut spans: Vec<(usize, usize)> = enclosing(root, authored)
        .filter(|(node, link)| {
            link.is_none() && matches!(node.data.borrow().value, NodeValue::Text(_))
        })
        .filter_map(|(node, _)| span(starts, node.data.borrow().sourcepos, len))
        // comrak starts a text node that opens with an escape after its backslash.
        .map(|(start, end)| {
            let escape =
                start > 0 && !backslashes_before(input.as_bytes(), start).is_multiple_of(2);
            (start - usize::from(escape), end)
        })
        .collect();
    spans.sort_unstable();
    let mut runs: Vec<(usize, usize)> = Vec::with_capacity(spans.len());
    for (start, end) in spans {
        match runs.last_mut() {
            Some(last) if last.1 == start => last.1 = end,
            _ => runs.push((start, end)),
        }
    }
    runs
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Edit {
    Email,
    /// An escaped character of an email literal, by its index in [`ESCAPED`].
    Char(usize),
    /// The backslash of an escaped `<` that opens such an email, or of an escaped `.` or `-` in its domain.
    Drop,
    /// Nothing, put in front of a bracketed address (carve-rs#5732).
    Void,
    /// Text put in front of a quote marker past the container cap (carve#7114).
    Insert(&'static str),
    /// The pipe of a label a table cell decodes, with the backslash it drops.
    Label,
}

/// Whether a backslash stands in the run of address characters around some `@`, the only place an escape can
/// change what the email scan reads.
fn has_email_escape(input: &str) -> bool {
    let bytes = input.as_bytes();
    let address = |b: &u8| b.is_ascii_alphanumeric() || b"._+-\\".contains(b);
    let signs = bytes.iter().enumerate().filter(|&(_, &b)| b == b'@');
    signs.map(|(at, _)| at).any(|at| {
        let before = bytes.get(..at).unwrap_or_default();
        let after = bytes.get(at + 1..).unwrap_or_default();
        before
            .iter()
            .rev()
            .take_while(|b| address(b))
            .any(|&b| b == b'\\')
            || after.iter().take_while(|b| address(b)).any(|&b| b == b'\\')
    })
}

pub(super) fn line_starts(input: &str) -> Vec<usize> {
    let mut starts = vec![0];
    starts.extend(
        input
            .bytes()
            .enumerate()
            .filter(|&(_, b)| b == b'\n')
            .map(|(at, _)| at + 1),
    );
    starts
}

/// The byte range of `pos`, end exclusive.
pub(super) fn span(starts: &[usize], pos: Sourcepos, len: usize) -> Option<(usize, usize)> {
    let start = starts.get(pos.start.line.checked_sub(1)?)? + pos.start.column.checked_sub(1)?;
    let end = starts.get(pos.end.line.checked_sub(1)?)? + pos.end.column;
    (start < end).then_some((start, end.min(len)))
}

fn backslashes_before(bytes: &[u8], at: usize) -> usize {
    bytes
        .get(..at)
        .map_or(0, |b| b.iter().rev().take_while(|&&c| c == b'\\').count())
}

/// The 0.1 importer, as carve-js reads it, linked every GFM email literal
/// that holds an escaped plus, also inside literal angle brackets. Each escape
/// of the literal becomes a key, so comrak reads the address as one autolink.
fn email_edits(input: &str, runs: &[(usize, usize)], edits: &mut Vec<(usize, usize, Edit)>) {
    let bytes = input.as_bytes();
    for &(start, end) in runs {
        let Some(run) = bytes.get(start..end) else {
            continue;
        };
        let mut linked = 0;
        for (at, _) in input
            .get(start..end)
            .unwrap_or_default()
            .match_indices("\\+")
        {
            if at < linked || !backslashes_before(run, at).is_multiple_of(2) {
                continue;
            }
            let Some((from, to)) = email_literal(run, at).filter(|&(from, _)| from >= linked)
            else {
                continue;
            };
            literal_edits(run, start, from, to, edits);
            let bracketed =
                from > 0 && run.get(from - 1) == Some(&b'<') && run.get(to) == Some(&b'>');
            if bracketed && !backslashes_before(run, from - 1).is_multiple_of(2) {
                edits.push((start + from - 2, start + from - 1, Edit::Drop));
            }
            linked = to;
        }
    }
}

/// A key for each escape of the literal `from..to` of `run`, which starts at
/// `base` in the input.
fn literal_edits(
    run: &[u8],
    base: usize,
    from: usize,
    to: usize,
    edits: &mut Vec<(usize, usize, Edit)>,
) {
    let mut at = from;
    while at + 1 < to {
        let (Some(&b'\\'), Some(&next)) = (run.get(at), run.get(at + 1)) else {
            at += 1;
            continue;
        };
        if next == b'+' {
            edits.push((base + at, base + at + 2, Edit::Email));
        } else if let Some(n) = ESCAPED.iter().position(|&c| c == next) {
            edits.push((base + at, base + at + 2, Edit::Char(n)));
        }
        at += 2;
    }
}

fn atext(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b"._+-".contains(&b)
}

/// The email literal around the escaped plus at `at` of a text run (carve-js
/// `emailLiteral`).
fn email_literal(run: &[u8], at: usize) -> Option<(usize, usize)> {
    let start = local_start(run, at);
    let end = local_end(run, at);
    if run.get(end) != Some(&b'@') {
        return None;
    }
    Some((start, domain_end(run, end + 1)?))
}

fn local_start(run: &[u8], at: usize) -> usize {
    let mut start = at;
    loop {
        let escape = start >= 2
            && run.get(start - 2) == Some(&b'\\')
            && run.get(start - 1).is_some_and(|c| b"+._-".contains(c));
        if escape {
            start -= 2;
        } else if start > 0 && run.get(start - 1).copied().is_some_and(atext) {
            start -= 1;
        } else {
            return start;
        }
    }
}

fn local_end(run: &[u8], at: usize) -> usize {
    let mut end = at;
    loop {
        match (run.get(end), run.get(end + 1)) {
            (Some(b'\\'), Some(b'+')) => end += 2,
            (Some(&c), _) if atext(c) => end += 1,
            _ => return end,
        }
    }
}

/// Micromark's email domain: labels of alphanumerics, `-` and `_`, at least
/// one inner dot, ending in a letter.
fn domain_end(run: &[u8], from: usize) -> Option<usize> {
    let mut stop = from;
    let mut dot = false;
    while let Some(&b) = run.get(stop) {
        if b == b'.' && run.get(stop + 1).is_some_and(u8::is_ascii_alphanumeric) {
            dot = true;
        } else if !(b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
            break;
        }
        stop += 1;
    }
    let last = run.get(stop.checked_sub(1)?)?;
    (dot && last.is_ascii_alphabetic()).then_some(stop)
}
