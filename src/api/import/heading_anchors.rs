//! The Carve id of each heading by the anchor GitHub gives it (carve#8811).

use crate::api::hub::character_reference;
use crate::gfm_anchors::{Anchors, anchor, composed};
use crate::import::value::Value;
use std::collections::HashMap;

/// A heading in the order GitHub numbers them; one in raw HTML has no Carve id and still takes its number.
#[derive(Default)]
pub(super) struct Numbered {
    pub(super) text: String,
    pub(super) id: Option<String>,
}

pub(super) fn number(headings: impl IntoIterator<Item = Numbered>) -> HashMap<String, String> {
    let mut given = Anchors::default();
    let mut ids = HashMap::new();
    for Numbered { text, id } in headings {
        let anchor = given.claim(anchor(&text));
        if let Some(id) = id
            && !id.is_empty()
            && !anchor.is_empty()
        {
            ids.insert(composed(&anchor).into_owned(), id);
        }
    }
    ids
}

/// The anchors of a resolved tree. GitHub writes the notes behind the body, in the order of their first use.
pub(super) fn of_tree(resolved: &Value) -> HashMap<String, String> {
    let mut reader = Reader::default();
    reader.read(resolved, 0);
    let mut headings = reader.found;
    let Notes {
        mut found,
        numbers,
        chained,
    } = reader.notes;
    if !chained {
        found.retain(|(key, _)| numbers.contains_key(key));
        found.sort_by_key(|(key, _)| numbers.get(key).copied());
        headings.extend(found.into_iter().flat_map(|(_, headings)| headings));
    }
    number(headings)
}

#[derive(Default)]
struct Notes {
    /// The headings of each note by its key.
    found: Vec<(String, Vec<Numbered>)>,
    /// The number the resolve gave each note, which counts them by first use.
    numbers: HashMap<String, u64>,
    /// Whether a note refers to another: the tree no longer says where GitHub counts that one.
    chained: bool,
}

/// Reads the headings of the body or of one note. The tags of a raw HTML heading may lie in several nodes.
#[derive(Default)]
struct Reader {
    found: Vec<Numbered>,
    /// Whether the last of `found` still takes text.
    open: bool,
    in_note: bool,
    notes: Notes,
}

impl Reader {
    fn read(&mut self, node: &Value, depth: usize) {
        if depth > crate::resolve::WALK_CAP + 16 {
            return;
        }
        for child in children(node) {
            self.node(child, depth + 1);
        }
    }

    fn node(&mut self, node: &Value, depth: usize) {
        match field(node, "type") {
            "heading" => {
                self.start(heading_id(node));
                self.read(node, depth);
                self.open = false;
            }
            "raw_block" | "raw_inline" if field(node, "format") == "html" => {
                self.html(field(node, "value"));
            }
            "footnote" => self.note(node, depth),
            "footnote_ref" => self.reference(node),
            "image" | "soft_break" | "hard_break" | "inline_footnote" | "raw_block"
            | "raw_inline" => {}
            _ if node.get("children").is_some() => self.read(node, depth),
            _ => self.push(own_text(node)),
        }
    }

    fn start(&mut self, id: Option<String>) {
        self.found.push(Numbered {
            text: String::new(),
            id,
        });
        self.open = true;
    }

    /// The text of the open heading.
    fn text(&mut self) -> Option<&mut String> {
        self.found
            .last_mut()
            .filter(|_| self.open)
            .map(|heading| &mut heading.text)
    }

    fn push(&mut self, text: &str) {
        if let Some(open) = self.text() {
            open.push_str(text);
        }
    }

    fn note(&mut self, node: &Value, depth: usize) {
        let mut inner = Self {
            in_note: true,
            notes: std::mem::take(&mut self.notes),
            ..Self::default()
        };
        inner.read(node, depth);
        self.notes = inner.notes;
        if !inner.found.is_empty() {
            let key = field(node, "key").to_owned();
            self.notes.found.push((key, inner.found));
        }
    }

    fn reference(&mut self, node: &Value) {
        self.notes.chained |= self.in_note;
        if let Some(number) = node.get("number").and_then(Value::as_u64) {
            let key = field(node, "key").to_owned();
            self.notes.numbers.insert(key, number);
        }
    }

    /// A scan without a tree, so neither the depth of the HTML nor a heading split over nodes matters.
    fn html(&mut self, html: &str) {
        if !self.open && !holds_heading_tag(html) {
            return;
        }
        let mut rest = html;
        while let Some(tag) = rest.find('<') {
            let (text, markup) = rest.split_at(tag);
            self.html_text(text);
            let Some(end) = markup_end(markup) else {
                return;
            };
            match heading_tag(markup) {
                Some(true) => self.start(None),
                Some(false) => self.open = false,
                None => {}
            }
            rest = markup.get(end..).unwrap_or("");
        }
        self.html_text(rest);
    }

    fn html_text(&mut self, html: &str) {
        let Some(out) = self.text() else {
            return;
        };
        let mut from = 0;
        for (at, _) in html.match_indices('&') {
            if let Some((value, end)) = character_reference(html, at).filter(|_| at >= from) {
                out.push_str(html.get(from..at).unwrap_or(""));
                out.push_str(&value);
                from = end;
            }
        }
        out.push_str(html.get(from..).unwrap_or(""));
    }
}

fn field<'v>(node: &'v Value, name: &str) -> &'v str {
    node.get(name).and_then(Value::as_str).unwrap_or("")
}

fn own_text(node: &Value) -> &str {
    let name = match field(node, "type") {
        "symbol" | "tag" => "name",
        "mention" => "target",
        "abbreviation" => "key",
        "autolink" if node.get("text").is_none() => "href",
        "autolink" => "text",
        _ => "value",
    };
    field(node, name)
}

fn children(node: &Value) -> &[Value] {
    node.get("children")
        .and_then(Value::as_array)
        .map_or(&[], |items| items)
}

fn heading_id(node: &Value) -> Option<String> {
    node.get("attrs")
        .and_then(|attrs| attrs.get("id"))
        .or_else(|| node.get("generatedId"))
        .and_then(Value::as_str)
        .map(str::to_owned)
}

fn holds_heading_tag(html: &str) -> bool {
    html.as_bytes()
        .windows(3)
        .any(|tag| matches!(tag, [b'<', b'h' | b'H', b'1'..=b'6']))
}

/// Whether the heading tag at the start of `markup` opens; none for any other markup.
fn heading_tag(markup: &str) -> Option<bool> {
    let name = markup.strip_prefix('<')?;
    let (opens, name) = name.strip_prefix('/').map_or((true, name), |n| (false, n));
    match name.as_bytes() {
        [
            b'h' | b'H',
            b'1'..=b'6',
            b' ' | b'\t' | b'\n' | b'\r' | b'\x0c' | b'/' | b'>',
            ..,
        ] => Some(opens),
        _ => None,
    }
}

/// The end of the comment or tag at the start of `markup`, or of a `<` that is text; none where the markup never ends.
fn markup_end(markup: &str) -> Option<usize> {
    if let Some(comment) = markup.strip_prefix("<!--") {
        return comment.find("-->").map(|end| 4 + end + 3);
    }
    let bytes = markup.as_bytes();
    if !matches!(bytes.get(1), Some(byte) if byte.is_ascii_alphabetic() || *byte == b'/') {
        return Some(1);
    }
    let mut quote = None;
    for (at, &byte) in bytes.iter().enumerate() {
        match (quote, byte) {
            (Some(open), _) if open == byte => quote = None,
            (None, b'>') => return Some(at + 1),
            (None, b'"' | b'\'') => quote = Some(byte),
            _ => {}
        }
    }
    None
}
