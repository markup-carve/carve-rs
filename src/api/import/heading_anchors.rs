//! The Carve id of each heading by the anchor GitHub gives it (carve#8811).

use crate::api::hub::character_reference;
use crate::ast::{Document, Footnote, FootnoteRef, Node};
use crate::gfm_anchors::{Anchors, anchor, composed};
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
pub(super) fn of_tree(resolved: &Document<'_>) -> HashMap<String, String> {
    let mut reader = Reader::default();
    for node in &*resolved.children {
        reader.node(node, 0);
    }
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
    numbers: HashMap<String, i64>,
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
    fn read(&mut self, node: &Node<'_>, depth: usize) {
        node.for_each_child(&mut |child| self.node(child, depth + 1));
    }

    fn node(&mut self, node: &Node<'_>, depth: usize) {
        if depth > crate::resolve::WALK_CAP + 16 {
            return;
        }
        match node {
            Node::Heading(heading) => {
                let id = heading.attrs.and_then(|attrs| attrs.id);
                self.start(id.or(heading.generated_id).map(str::to_owned));
                self.read(node, depth);
                self.open = false;
            }
            Node::RawBlock(raw) if raw.format == "html" => self.html(raw.value),
            Node::RawInline(raw) if raw.format == "html" => self.html(raw.value),
            Node::Footnote(note) => self.note(note, depth),
            Node::FootnoteRef(reference) => self.reference(reference),
            Node::Image(_) | Node::InlineFootnote(_) => {}
            _ => {
                self.push(own_text(node));
                self.read(node, depth);
            }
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

    fn note(&mut self, note: &Footnote<'_>, depth: usize) {
        let mut inner = Self {
            in_note: true,
            notes: std::mem::take(&mut self.notes),
            ..Self::default()
        };
        for child in &*note.children {
            inner.node(child, depth + 1);
        }
        self.notes = inner.notes;
        if !inner.found.is_empty() {
            self.notes.found.push((note.key.to_owned(), inner.found));
        }
    }

    fn reference(&mut self, reference: &FootnoteRef<'_>) {
        self.notes.chained |= self.in_note;
        if let Some(number) = reference.number {
            self.notes.numbers.insert(reference.key.to_owned(), number);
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

/// The text of a node without children; empty for any other.
fn own_text<'a>(node: &Node<'a>) -> &'a str {
    match node {
        Node::Text(n) => n.value,
        Node::Code(n) => n.value,
        Node::CodeBlock(n) => n.value,
        Node::Math(n) => n.value,
        Node::LiteralInline(n) => n.value,
        Node::Symbol(n) => n.name,
        Node::Tag(n) => n.name,
        Node::Mention(n) => n.target,
        Node::Abbreviation(n) => n.key,
        Node::Autolink(n) => n.text.unwrap_or(n.href),
        _ => "",
    }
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
