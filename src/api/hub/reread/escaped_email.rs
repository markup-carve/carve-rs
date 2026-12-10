//! carve-rs#5732: cmark-gfm reads an escaped `.`, `-` or `_` as text of the text node its email scan reads, and so
//! did the 0.1 importer (carve-js `gfm-text-emails.ts`). comrak scans each escape's node on its own, so an address
//! holding one stays text. Each such escape becomes a key, or a plain `.` or `-` in the domain, so comrak reads the
//! address as one autolink. An escaped `+` ends the text this reads; [`super::email_edits`] links its address.
use super::{ESCAPED, Edit, backslashes_before};

/// A text run as the email scan reads it: each escape is its character.
struct Unescaped {
    text: Vec<u8>,
    /// The input offset of each byte of `text`, and of its end.
    offsets: Vec<usize>,
    /// Whether each byte of `text` was escaped.
    escaped: Vec<bool>,
}

impl Unescaped {
    fn new() -> Self {
        Self {
            text: Vec::new(),
            offsets: Vec::new(),
            escaped: Vec::new(),
        }
    }

    fn push(&mut self, byte: u8, at: usize, escaped: bool) {
        self.text.push(byte);
        self.offsets.push(at);
        self.escaped.push(escaped);
    }
}

fn local(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b"._+-".contains(&b)
}

/// Keys for every address of the text runs `runs` of `input` that holds an escaped `.`, `-` or `_`.
pub(super) fn edits(input: &str, runs: &[(usize, usize)], edits: &mut Vec<(usize, usize, Edit)>) {
    let bytes = input.as_bytes();
    for &(start, end) in runs {
        for (piece, after_plus) in pieces(bytes, start, end) {
            piece_edits(bytes, &piece, after_plus, edits);
        }
    }
}

/// The run `start..end` unescaped, cut at each escaped `+`; the flag tells whether a piece follows one.
fn pieces(bytes: &[u8], start: usize, end: usize) -> Vec<(Unescaped, bool)> {
    let mut out = Vec::new();
    let mut piece = Unescaped::new();
    let mut after_plus = false;
    let mut at = start;
    while at < end {
        let byte = bytes.get(at).copied().unwrap_or_default();
        let next = bytes.get(at + 1).copied().filter(|_| at + 1 < end);
        match next {
            Some(b'+') if byte == b'\\' => {
                piece.offsets.push(at);
                out.push((std::mem::replace(&mut piece, Unescaped::new()), after_plus));
                after_plus = true;
                at += 2;
            }
            Some(c) if byte == b'\\' && c.is_ascii_punctuation() => {
                piece.push(c, at, true);
                at += 2;
            }
            _ => {
                piece.push(byte, at, false);
                at += 1;
            }
        }
    }
    piece.offsets.push(end);
    out.push((piece, after_plus));
    out
}

fn piece_edits(
    bytes: &[u8],
    piece: &Unescaped,
    after_plus: bool,
    edits: &mut Vec<(usize, usize, Edit)>,
) {
    let text = &piece.text;
    if !piece.escaped.iter().any(|&e| e) {
        return;
    }
    let mut from = 0;
    for at in (0..text.len()).filter(|&at| text.get(at) == Some(&b'@')) {
        let Some(region) = piece.region(at) else {
            continue;
        };
        if piece.linked_before_escape(region, at) {
            continue;
        }
        let address = address_at(text, at).filter(|&(start, stop)| {
            start >= from
                && !(start == 0 && joins_before(bytes, piece, after_plus)
                    || stop == text.len() && joins_after(bytes, piece))
        });
        match address {
            Some((start, stop)) => {
                from = stop;
                piece.address_edits(bytes, (start, at, stop), edits);
            }
            None => piece.refuse(at, region, edits),
        }
    }
}

impl Unescaped {
    fn escaped(&self, at: usize) -> bool {
        self.escaped.get(at) == Some(&true)
    }

    /// The local part and domain characters around the `@` at `at`, when an escape stands among them; elsewhere
    /// comrak reads the text as the email scan does.
    fn region(&self, at: usize) -> Option<(usize, usize)> {
        let text = &self.text;
        let mut start = at;
        while start > 0 && text.get(start - 1).copied().is_some_and(local) {
            start -= 1;
        }
        let mut stop = at + 1;
        while text
            .get(stop)
            .is_some_and(|&c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
        {
            stop += 1;
        }
        (start < at && (start..stop).any(|i| self.escaped(i))).then_some((start, stop))
    }

    /// micromark links an address whose local part holds no escape as far as its domain reads before the first
    /// escape, so comrak's own reading stands there.
    fn linked_before_escape(&self, (start, stop): (usize, usize), at: usize) -> bool {
        if (start..at).any(|i| self.escaped(i)) {
            return false;
        }
        (at..stop)
            .find(|&i| self.escaped(i))
            .and_then(|first| self.text.get(..first))
            .is_some_and(|head| address_at(head, at).is_some())
    }

    /// The email scan reads no address at `at`, so an escaped `@` keeps comrak from linking the part after an
    /// escape, unless an escaped plus links it ([`super::email_edits`]).
    fn refuse(
        &self,
        at: usize,
        (start, stop): (usize, usize),
        edits: &mut Vec<(usize, usize, Edit)>,
    ) {
        let (Some(&from), Some(&to), Some(&sign)) = (
            self.offsets.get(start),
            self.offsets.get(stop),
            self.offsets.get(at),
        ) else {
            return;
        };
        if !edits.iter().any(|&(a, b, _)| a < to && b > from) {
            edits.push((sign, sign, Edit::Insert("\\")));
        }
    }

    /// A key for each escape of the address `start..stop` with its `@` at `at`.
    fn address_edits(
        &self,
        bytes: &[u8],
        (start, at, stop): (usize, usize, usize),
        edits: &mut Vec<(usize, usize, Edit)>,
    ) {
        let (Some(&first), Some(&end)) = (self.offsets.get(start), self.offsets.get(stop)) else {
            return;
        };
        if first > 0 && bytes.get(first - 1) == Some(&b'<') && bytes.get(end) == Some(&b'>') {
            edits.push((first, first, Edit::Void));
        }
        for i in (start..stop).filter(|&i| self.escaped(i)) {
            let (Some(&byte), Some(&src)) = (self.text.get(i), self.offsets.get(i)) else {
                continue;
            };
            // A key keeps `_` from reading as emphasis; a plain `.` still counts as a domain dot.
            match ESCAPED.iter().position(|&c| c == byte) {
                Some(n) if i < at || byte == b'_' => edits.push((src, src + 2, Edit::Char(n))),
                Some(_) => edits.push((src, src + 1, Edit::Drop)),
                None => {}
            }
        }
    }
}

/// An address at the start of a piece goes on into the text before it, unless an emphasis marker stands there.
fn joins_before(bytes: &[u8], piece: &Unescaped, after_plus: bool) -> bool {
    let Some(&first) = piece.offsets.first() else {
        return false;
    };
    after_plus
        || first
            .checked_sub(1)
            .and_then(|at| bytes.get(at))
            .is_some_and(|&b| {
                b != b'_' && local(b) && backslashes_before(bytes, first - 1).is_multiple_of(2)
            })
}

/// An address at the end of a piece goes on into the text after it, unless an emphasis marker stands there.
fn joins_after(bytes: &[u8], piece: &Unescaped) -> bool {
    piece
        .offsets
        .last()
        .and_then(|&end| bytes.get(end))
        .is_some_and(|&b| b.is_ascii_alphanumeric() || b == b'-')
}

/// The address of cmark-gfm's email scan around the `@` at `at` (carve-js `addressAt`).
fn address_at(text: &[u8], at: usize) -> Option<(usize, usize)> {
    let mut start = at;
    while start > 0 && text.get(start - 1).copied().is_some_and(local) {
        start -= 1;
    }
    if start == at {
        return None;
    }
    let mut end = at + 1;
    let mut dots = 0;
    while let Some(&c) = text.get(end) {
        if c == b'@' {
            return None;
        }
        if c == b'.' && text.get(end + 1).is_some_and(u8::is_ascii_alphanumeric) {
            dots += 1;
        } else if !(c.is_ascii_alphanumeric() || c == b'-' || c == b'_') {
            break;
        }
        end += 1;
    }
    let last = text.get(end - 1)?;
    (end - at >= 2 && dots > 0 && last.is_ascii_alphabetic()).then_some((start, end))
}
