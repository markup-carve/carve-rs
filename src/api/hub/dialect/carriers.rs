//! `^[note]`, `[text]{...}` and `{...}` lists over comrak's inline tree (carve-js `passThroughSyntax`).
//! comrak already read code spans, links and autolinks, so a bracket inside one is not counted.
use super::Run;
use super::attrs::{ATTRIBUTES, AttributeCache, NOTE, escape};
use comrak::nodes::{Node, NodeHtmlBlock, NodeValue};
use std::collections::{HashMap, HashSet};

const MAX_DEPTH: usize = 32;

enum Atom<'a> {
    /// A character of a text node and the source token it came from.
    Char {
        ch: char,
        run: Run,
    },
    Node(Node<'a>),
}

/// An atom and the edits the scan makes at it.
struct Slot<'a> {
    atom: Atom<'a>,
    deleted: bool,
    /// HTML inserted before the atom.
    before: Vec<String>,
}

/// One sibling list as atoms, and the edits the scan makes to it.
struct Line<'a> {
    slots: Vec<Slot<'a>>,
    /// HTML inserted after every atom.
    after: Vec<String>,
    /// Inside an image description only the text stays.
    in_image: bool,
}

/// The pass over a whole tree.
pub(in crate::api::hub) struct Carriers<'c> {
    pub notes: bool,
    pub attributes: bool,
    pub cache: &'c mut AttributeCache,
    /// The text nodes the pass wrote, by node id, and whether each is plain text.
    pub plain: HashMap<usize, bool>,
}

fn node_id(node: Node<'_>) -> usize {
    std::ptr::from_ref(node) as usize
}

impl Carriers<'_> {
    pub fn rewrite<'a>(&mut self, arena: &'a comrak::Arena<'a>, root: Node<'a>, read: &str) {
        let starts = super::line_starts(read);
        let mut in_image = HashSet::new();
        let parents: Vec<_> = super::super::enclosing(root, super::super::is_image)
            .filter(|(node, _)| node.first_child().is_some())
            .map(|(node, image)| {
                if image.is_some() || super::super::is_image(node) {
                    in_image.insert(node_id(node));
                }
                node
            })
            .collect();
        for parent in parents {
            let has_text = parent
                .children()
                .any(|child| matches!(child.data.borrow().value, NodeValue::Text(_)));
            if !has_text {
                continue;
            }
            let mut line = Line::of(parent, read, &starts, in_image.contains(&node_id(parent)));
            if self.attributes && matches!(parent.data.borrow().value, NodeValue::Paragraph) {
                self.attribute_line(arena, parent, &mut line, read);
            }
            let end = line.slots.len();
            self.scan(&mut line, 0, end);
            if line.edited() {
                line.rebuild(arena, parent, &mut self.plain);
            }
        }
    }

    fn scan(&mut self, line: &mut Line<'_>, lo: usize, hi: usize) {
        let mut at = lo;
        while at < hi {
            let read = if self.notes && line.is(at, '^') && line.is(at + 1, '[') {
                self.note(line, at, hi)
            } else if self.attributes && line.is(at, '[') && !line.is(at + 1, '^') {
                self.span(line, at, hi)
            } else if self.attributes && line.is(at, '{') && line.follows_target(at) {
                Some(self.lists(line, at, hi, false)).filter(|&end| end > at)
            } else {
                None
            };
            at = read.unwrap_or(at + 1);
        }
    }

    /// `^[...]` at `at`, and the lists glued behind it: the atom after them.
    fn note(&mut self, line: &mut Line<'_>, at: usize, hi: usize) -> Option<usize> {
        let close = line.bracket(at + 1, hi, true)?;
        line.delete(at..at + 2);
        line.delete(close..close + 1);
        line.insert(at, format!(r#"<span {NOTE}="">"#));
        line.insert(close, "</span>".into());
        self.scan(line, at + 2, close);
        Some(self.lists(line, close + 1, hi, false))
    }

    /// `[...]{...}` at `at`: the atom after its last list.
    fn span(&mut self, line: &mut Line<'_>, at: usize, hi: usize) -> Option<usize> {
        let close = line
            .bracket(at, hi, false)
            .filter(|&close| line.is(close + 1, '{'))?;
        let end = self.lists(line, close + 1, hi, true);
        if end == close + 1 {
            return None;
        }
        line.delete(at..at + 1);
        line.delete(close..close + 1);
        line.insert(at, "<span>".into());
        line.insert(close, "</span>".into());
        self.scan(line, at + 1, close);
        Some(end)
    }

    /// The lists glued from `at` on, each written as a carrier; the atom after the last one.
    fn lists(&mut self, line: &mut Line<'_>, mut at: usize, hi: usize, empty: bool) -> usize {
        while let Some((end, payload)) = line.list(at, hi) {
            if !self.cache.accepts(&payload, empty) {
                break;
            }
            line.delete(at..end);
            line.insert(
                at,
                format!(r#"<span {ATTRIBUTES}="{}"></span>"#, escape(&payload)),
            );
            at = end;
        }
        at
    }

    /// `{...}` alone on the first line of a paragraph gives the block after it attributes.
    fn attribute_line<'a>(
        &mut self,
        arena: &'a comrak::Arena<'a>,
        paragraph: Node<'a>,
        line: &mut Line<'a>,
        read: &str,
    ) {
        let Some((end, payload)) = line.list(0, line.slots.len()) else {
            return;
        };
        let mut rest = end;
        while line.is(rest, ' ') || line.is(rest, '\t') {
            rest += 1;
        }
        let breaks = line.slots.get(rest).is_some_and(|slot| {
            matches!(slot.atom, Atom::Node(node) if matches!(node.data.borrow().value, NodeValue::SoftBreak))
        });
        let last = rest == line.slots.len();
        if !(breaks || last && next_line_follows(paragraph, read))
            || !self.cache.accepts(&payload, false)
        {
            return;
        }
        let carrier = NodeValue::HtmlBlock(NodeHtmlBlock::new(format!(
            "<div {ATTRIBUTES}=\"{}\"></div>\n",
            escape(&payload)
        )));
        paragraph.insert_before(arena.alloc(carrier.into()));
        if last {
            line.delete(0..rest);
            paragraph.detach();
        } else {
            line.delete(0..rest + 1);
        }
    }
}

/// The line after the paragraph holds text, or the document ends after its line ending.
fn next_line_follows(paragraph: Node<'_>, read: &str) -> bool {
    let end = paragraph.data.borrow().sourcepos.end.line;
    let mut lines = read.split_inclusive('\n').skip(end - 1);
    if !lines.next().is_some_and(|line| line.ends_with('\n')) {
        return false;
    }
    lines.next().is_none_or(|line| {
        !line
            .trim_matches(|c: char| c.is_whitespace() || c == '>')
            .is_empty()
    })
}

/// An inline element a glued list attaches to; its source ends in one of `` *_~`)>]} ``.
fn inline_target(node: Node<'_>) -> bool {
    matches!(
        node.data.borrow().value,
        NodeValue::Emph(_)
            | NodeValue::Strong(_)
            | NodeValue::Strikethrough(_)
            | NodeValue::Code(_)
            | NodeValue::Link(_)
            | NodeValue::Image(_)
            | NodeValue::FootnoteReference(_)
    )
}

impl<'a> Line<'a> {
    fn of(parent: Node<'a>, read: &str, starts: &[usize], in_image: bool) -> Self {
        let mut atoms = Vec::new();
        for child in parent.children() {
            let NodeValue::Text(text) = &child.data.borrow().value else {
                atoms.push(Atom::Node(child));
                continue;
            };
            for (start, end, run) in super::data_runs(text, super::source_of(child, read, starts)) {
                let part = text.get(start..end).unwrap_or_default();
                atoms.extend(part.chars().map(|ch| Atom::Char { ch, run }));
            }
        }
        let slots = atoms
            .into_iter()
            .map(|atom| Slot {
                atom,
                deleted: false,
                before: Vec::new(),
            })
            .collect();
        Self {
            slots,
            after: Vec::new(),
            in_image,
        }
    }

    /// The atom before `at` is an inline element a glued list attaches to.
    fn follows_target(&self, at: usize) -> bool {
        at.checked_sub(1)
            .and_then(|before| self.slots.get(before))
            .is_some_and(|slot| matches!(slot.atom, Atom::Node(node) if inline_target(node)))
    }

    fn is(&self, at: usize, want: char) -> bool {
        self.slots.get(at).is_some_and(|slot| {
            !slot.deleted && matches!(slot.atom, Atom::Char { ch, run: Run::Plain } if ch == want)
        })
    }

    fn delete(&mut self, range: std::ops::Range<usize>) {
        for slot in self.slots.get_mut(range).into_iter().flatten() {
            slot.deleted = true;
        }
    }

    fn insert(&mut self, at: usize, html: String) {
        if self.in_image {
            return;
        }
        match self.slots.get_mut(at) {
            Some(slot) => slot.before.push(html),
            None => self.after.push(html),
        }
    }

    fn edited(&self) -> bool {
        !self.after.is_empty() || self.slots.iter().any(|s| s.deleted || !s.before.is_empty())
    }

    /// The `]` closing the `[` at `open` with balanced brackets in between; only a note may be empty.
    fn bracket(&self, open: usize, hi: usize, note: bool) -> Option<usize> {
        let first = open + 1;
        if self.is(first, ']') {
            return note.then_some(first);
        }
        if first >= hi || !note && self.is(first, '^') {
            return None;
        }
        let mut depth = 0;
        for at in first..hi {
            if self.is(at, '[') {
                if depth == MAX_DEPTH {
                    return None;
                }
                depth += 1;
            } else if self.is(at, ']') {
                if depth == 0 {
                    return Some(at);
                }
                depth -= 1;
            }
        }
        None
    }

    /// A `{...}` list on one line of plain text, quotes respected: its end and its text.
    fn list(&self, at: usize, hi: usize) -> Option<(usize, String)> {
        if !self.is(at, '{') {
            return None;
        }
        let mut payload = String::from("{");
        let mut quote = None;
        let mut escaped = false;
        for (offset, slot) in self.slots.get(at + 1..hi)?.iter().enumerate() {
            let k = at + 1 + offset;
            let (ch, run) = match slot.atom {
                Atom::Char { ch, run } if run != Run::Reference => (ch, run),
                _ => return None,
            };
            // An escape reads as its backslash and its character, as in the source.
            let escape = (run == Run::Escape).then_some('\\');
            for ch in escape.into_iter().chain(std::iter::once(ch)) {
                payload.push(if ch == '\t' { ' ' } else { ch });
                if let Some(q) = quote {
                    if !escaped && ch == q {
                        quote = None;
                    }
                    escaped = !escaped && ch == '\\';
                    continue;
                }
                match ch {
                    '"' | '\'' => quote = Some(ch),
                    '{' => return None,
                    '}' => return Some((k + 1, payload)),
                    _ => {}
                }
            }
        }
        None
    }

    /// The parent's children again, with the deletions and insertions applied.
    fn rebuild(
        self,
        arena: &'a comrak::Arena<'a>,
        parent: Node<'a>,
        plain_nodes: &mut HashMap<usize, bool>,
    ) {
        let mut out: Vec<Node<'a>> = Vec::new();
        let mut text = String::new();
        let mut text_plain = true;
        let flush = |out: &mut Vec<Node<'a>>,
                     text: &mut String,
                     plain: bool,
                     ids: &mut HashMap<usize, bool>| {
            if !text.is_empty() {
                let node = arena.alloc(NodeValue::Text(std::mem::take(text).into()).into());
                ids.insert(node_id(node), plain);
                out.push(node);
            }
        };
        for slot in self.slots {
            for html in slot.before {
                flush(&mut out, &mut text, text_plain, plain_nodes);
                out.push(arena.alloc(NodeValue::HtmlInline(html).into()));
            }
            match slot.atom {
                Atom::Char { ch, run } => {
                    if slot.deleted {
                        continue;
                    }
                    let plain = run == Run::Plain;
                    if plain != text_plain {
                        flush(&mut out, &mut text, text_plain, plain_nodes);
                        text_plain = plain;
                    }
                    text.push(ch);
                }
                Atom::Node(node) => {
                    flush(&mut out, &mut text, text_plain, plain_nodes);
                    if !slot.deleted {
                        out.push(node);
                    }
                }
            }
        }
        flush(&mut out, &mut text, text_plain, plain_nodes);
        for html in self.after {
            out.push(arena.alloc(NodeValue::HtmlInline(html).into()));
        }
        for child in parent.children().collect::<Vec<_>>() {
            child.detach();
        }
        for node in out {
            parent.append(node);
        }
    }
}
