//! Reads a tag with many attributes in linear time. html5ever compares each new attribute name with all names of the
//! tag, so such a tag goes through the tokenizer in parts, each one a tag with a few of the attributes.

use html5ever::tendril::StrTendril;
use html5ever::tokenizer::{Tag, Token, TokenSinkResult};
use html5ever::{Attribute, LocalName};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::ops::Range;

/// The number of attributes in one part.
const PART: usize = 64;

/// The parts of a tag at the start of a source, as byte ranges.
pub(super) struct WideTag {
    /// `<` and the name.
    name: Range<usize>,
    /// All parts but the last.
    parts: Vec<Range<usize>>,
    /// Where the last part starts; it ends with the tag.
    pub last: usize,
    /// The end of the tag, or of the source when the tag has none.
    pub end: usize,
    /// More or less than space stands where the tag is cut, which the tokenizer reports as an error.
    pub has_error: bool,
}

impl WideTag {
    /// The tag that `source` starts with, unless it is a small one.
    pub(super) fn read(source: &str) -> Option<Self> {
        let bytes = source.as_bytes();
        if ends_early(bytes) {
            return None;
        }
        let name = 1 + usize::from(bytes.get(1) == Some(&b'/'));
        if !bytes.get(name)?.is_ascii_alphabetic() {
            return None;
        }
        let name = 0..skip(bytes, name, |byte| !ends_name(byte));
        let mut wide = Self {
            parts: Vec::new(),
            last: 0,
            end: name.end,
            has_error: false,
            name,
        };
        let mut attributes = 0;
        loop {
            let at = skip(bytes, wide.end, |byte| is_space(byte) || byte == b'/');
            wide.end = match bytes.get(at) {
                None => at,
                Some(b'>') => at + 1,
                Some(_) => {
                    // With `discard_bom`, the tokenizer drops a U+FEFF at the start of a chunk.
                    if attributes >= PART && !source.get(at..).unwrap_or("").starts_with('\u{feff}')
                    {
                        wide.has_error |= bytes
                            .get(wide.end..at)
                            .is_none_or(|gap| gap.is_empty() || gap.contains(&b'/'));
                        wide.parts.push(wide.last..wide.end);
                        wide.last = at;
                        attributes = 0;
                    }
                    attributes += 1;
                    wide.end = attribute_end(bytes, at);
                    continue;
                }
            };
            return (!wide.parts.is_empty()).then_some(wide);
        }
    }

    /// The parts but the last as tags of their own, then the start of a tag for the last one, which `source` ends.
    pub(super) fn parts(&self, source: &str) -> impl Iterator<Item = StrTendril> {
        let text = |range: &Range<usize>| source.get(range.clone()).unwrap_or("");
        let name = text(&self.name);
        self.parts
            .iter()
            .enumerate()
            .map(move |(index, part)| {
                let part = text(part);
                if index == 0 {
                    // It starts with the name.
                    format!("{part}>")
                } else {
                    format!("{name} {part}>")
                }
            })
            .chain(std::iter::once(format!("{name} ")))
            .map(StrTendril::from)
    }
}

/// The next `<` from the byte `from` on, which can be inside a character, or the end of the input.
pub(super) fn next_tag(input: &str, from: usize) -> usize {
    input
        .as_bytes()
        .get(from..)
        .and_then(|rest| memchr::memchr(b'<', rest))
        .map_or(input.len(), |i| from + i)
}

/// Whether the tag is over before it can have many attributes, each of which takes two bytes. A `>` in a value can look
/// like the end; then the tokenizer gets the tag as it is.
fn ends_early(tag: &[u8]) -> bool {
    let Some(start) = tag.get(..2 * PART) else {
        return true;
    };
    let is_quote = |byte: u8| matches!(byte, b'"' | b'\'');
    let inside = memchr::memchr(b'>', start).and_then(|end| start.get(..end));
    inside.is_some_and(|inside| {
        inside.last().is_some_and(|&last| is_quote(last)) || !inside.iter().any(|&b| is_quote(b))
    })
}

fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0c)
}

fn ends_name(byte: u8) -> bool {
    is_space(byte) || matches!(byte, b'/' | b'>')
}

/// The first index from `at` on whose byte `passes` does not accept.
fn skip(bytes: &[u8], at: usize, passes: impl Fn(u8) -> bool) -> usize {
    bytes
        .get(at..)
        .and_then(|rest| rest.iter().position(|&byte| !passes(byte)))
        .map_or(bytes.len(), |len| at + len)
}

/// The end of the attribute at `at`, as the tokenizer reads it. A name can start with `=`.
fn attribute_end(bytes: &[u8], at: usize) -> usize {
    let name = skip(bytes, at + 1, |byte| !ends_name(byte) && byte != b'=');
    let equals = skip(bytes, name, is_space);
    if bytes.get(equals) != Some(&b'=') {
        return name;
    }
    let value = skip(bytes, equals + 1, is_space);
    match bytes.get(value) {
        Some(&quote @ (b'"' | b'\'')) => {
            let close = skip(bytes, value + 1, |byte| byte != quote);
            (close + 1).min(bytes.len())
        }
        _ => skip(bytes, value, |byte| !is_space(byte) && byte != b'>'),
    }
}

/// Puts the parts of a tag together again, in front of the tree builder.
#[derive(Default)]
pub(super) struct Joiner {
    /// The next tag token is a part, and another one follows.
    more: Cell<bool>,
    joined: RefCell<Option<Joined>>,
    /// The tokenizer reads the text of an element such as `script`, where nothing but its end tag is a tag.
    in_raw_text: Cell<bool>,
}

struct Joined {
    tag: Tag,
    names: HashSet<LocalName>,
}

impl Joiner {
    pub(super) fn in_raw_text(&self) -> bool {
        self.in_raw_text.get()
    }

    /// Whether the next tag token is followed by another part of the same tag.
    pub(super) fn expect_more(&self, more: bool) {
        self.more.set(more);
    }

    /// The token for the tree builder: none for a part that is not the last, the whole tag for the last one.
    pub(super) fn join(&self, token: Token) -> Option<Token> {
        let Token::TagToken(part) = token else {
            return Some(token);
        };
        let mut joined = self.joined.borrow_mut();
        if joined.is_none() && !self.more.get() {
            return Some(Token::TagToken(part));
        }
        let whole = match joined.take() {
            Some(before) => before.with(part),
            None => Joined {
                names: part.attrs.iter().map(local).collect(),
                tag: part,
            },
        };
        if self.more.get() {
            *joined = Some(whole);
            return None;
        }
        Some(Token::TagToken(whole.tag))
    }

    /// Takes note of the answer of the tree builder to a tag.
    pub(super) fn answered<Handle>(&self, answer: &TokenSinkResult<Handle>) {
        self.in_raw_text.set(matches!(
            answer,
            TokenSinkResult::RawData(_) | TokenSinkResult::Plaintext
        ));
    }
}

fn local(attribute: &Attribute) -> LocalName {
    attribute.name.local.clone()
}

impl Joined {
    /// The first attribute of a name counts, and only the last part can be self-closing.
    fn with(mut self, part: Tag) -> Self {
        self.tag.self_closing = part.self_closing;
        self.tag.had_duplicate_attributes |= part.had_duplicate_attributes;
        for attribute in part.attrs {
            if self.names.insert(local(&attribute)) {
                self.tag.attrs.push(attribute);
            } else {
                self.tag.had_duplicate_attributes = true;
            }
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::{PART, WideTag};

    /// The parts of `source` with their attributes, without the spaces between them.
    fn parts(source: &str) -> Option<Vec<&str>> {
        let wide = WideTag::read(source)?;
        let last = wide.last..wide.end;
        Some(
            wide.parts
                .into_iter()
                .chain([last])
                .map(|part| &source[part])
                .collect(),
        )
    }

    #[test]
    fn a_tag_is_cut_in_front_of_an_attribute() {
        for one in [
            "a",
            "=a=1",
            "a=1",
            "a = \"x > <\"",
            "a='x'",
            "a=\"\"",
            "a=/",
            "é=\"é\"",
        ] {
            let few = format!("<p {}>x", format!("{one} ").repeat(PART));
            assert!(parts(&few).is_none(), "{one}");
            let first = format!("<p {}", format!("{one} ").repeat(PART));
            assert_eq!(
                parts(&format!("{first}b/>x")),
                Some(vec![first.trim_end(), "b/>"]),
                "{one}"
            );
        }
        // The space between two attributes can be missing behind a quoted value.
        let first = format!("</p {}", "a='x'".repeat(PART));
        assert_eq!(
            parts(&format!("{first}b>")),
            Some(vec![first.as_str(), "b>"])
        );
    }

    #[test]
    fn an_error_at_a_cut_is_kept() {
        let has_error = |gap: &str, next: &str| {
            let source = format!("<p {}a='x'{gap}{next}>", "a ".repeat(PART - 1));
            WideTag::read(&source).map(|tag| tag.has_error)
        };
        assert_eq!(has_error(" \n", "b"), Some(false));
        assert_eq!(has_error("", "b"), Some(true));
        assert_eq!(has_error(" / ", "b"), Some(true));
        // The tokenizer would drop the U+FEFF, so the cut waits for the next attribute.
        assert_eq!(has_error(" ", "\u{feff}b"), None);
        assert_eq!(has_error(" ", "\u{feff}b c"), Some(false));
    }

    #[test]
    fn a_tag_without_an_end_reaches_the_end_of_the_source() {
        for rest in ["b", "b=", "b=\"x>", "b "] {
            let source = format!("<p {}{rest}", "a ".repeat(PART));
            assert_eq!(
                parts(&source).and_then(|parts| parts.last().copied()),
                Some(rest)
            );
        }
    }

    #[test]
    fn other_text_is_no_tag() {
        for source in ["", "<", "</", "<!--", "< a", "</>", "<1"] {
            assert!(WideTag::read(source).is_none(), "{source}");
        }
    }
}
