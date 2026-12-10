//! cmark-gfm links an email in a text node that runs over escapes and an
//! unbalanced `[` (GFM 6.9), as the 0.1 importer did. comrak splits the run at
//! each escape, refuses an address after a `[` in its text node, and reads a
//! `mailto:` or `xmpp:` that a word character opens as part of the address.
//! This pass reads each run of text and escape nodes, with comrak's own email
//! links in it, as cmark-gfm reads a text node (carve-js `gfm-text-emails.ts`
//! and `gfm-mailto-schemes.ts`).

use super::enclosing::enclosing;
use comrak::nodes::{Ast, AstNode, NodeLink, NodeValue, Sourcepos};

type Node<'a> = &'a AstNode<'a>;

const SCHEMES: [&str; 2] = ["mailto:", "xmpp:"];

fn local(c: u8) -> bool {
    c.is_ascii_alphanumeric() || b".+_-".contains(&c)
}

fn domain(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'-'
}

/// The source of `read` as lines.
struct Source<'s> {
    read: &'s str,
    starts: Vec<usize>,
}

impl Source<'_> {
    /// The byte range of a node on one line.
    fn range(&self, pos: Sourcepos) -> Option<(usize, usize)> {
        if pos.start.line != pos.end.line {
            return None;
        }
        let line = *self.starts.get(pos.start.line.checked_sub(1)?)?;
        let start = line + pos.start.column.checked_sub(1)?;
        let end = line + pos.end.column;
        (start < end && end <= self.read.len()).then_some((start, end))
    }

    fn byte(&self, at: usize) -> Option<u8> {
        self.read.as_bytes().get(at).copied()
    }

    /// The position of the source bytes `start..end` on `line`.
    fn pos(&self, line: usize, start: usize, end: usize) -> Sourcepos {
        let base = self.starts.get(line - 1).copied().unwrap_or_default();
        Sourcepos::from((line, start - base + 1, line, end - base))
    }
}

/// A run node: text whose source is that text with backslash escapes other
/// than `\+`, or an email link comrak made from such text.
struct Atom<'a> {
    node: Node<'a>,
    text: String,
    /// The source range of each byte of `text`: two bytes for an escape.
    bytes: Vec<(usize, usize)>,
    link: bool,
}

impl Atom<'_> {
    fn start(&self) -> usize {
        self.bytes.first().map_or(0, |b| b.0)
    }

    fn end(&self) -> usize {
        self.bytes.last().map_or(0, |b| b.1)
    }
}

/// The source range of each byte of `text`, read from `raw` at `base`, or
/// `None` when `raw` spells it otherwise than with escapes.
fn escaped_bytes(raw: &str, text: &str, base: usize) -> Option<Vec<(usize, usize)>> {
    let raw = raw.as_bytes();
    let mut bytes = Vec::with_capacity(text.len());
    let mut at = 0;
    for &b in text.as_bytes() {
        let escape = raw.get(at) == Some(&b'\\')
            && raw.get(at + 1) == Some(&b)
            && b.is_ascii_punctuation()
            && b != b'+';
        let width = if escape { 2 } else { 1 };
        if !escape && raw.get(at) != Some(&b) {
            return None;
        }
        bytes.push((base + at, base + at + width));
        at += width;
    }
    (at == raw.len()).then_some(bytes)
}

/// A run of atoms, read as one text node.
struct Run<'a> {
    atoms: Vec<Atom<'a>>,
    text: String,
    /// The source range of each byte of `text`.
    bytes: Vec<(usize, usize)>,
    /// An address may start at the run's start, or end at its end.
    open_before: bool,
    open_after: bool,
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Part {
    Text(usize, usize),
    Email(usize, usize),
}

pub(super) fn link<'a>(arena: &'a comrak::Arena<'a>, root: Node<'a>, read: &str) {
    if !read.contains('@') {
        return;
    }
    let source = Source {
        read,
        starts: std::iter::once(0)
            .chain(read.match_indices('\n').map(|(at, _)| at + 1))
            .collect(),
    };
    let is_media = |n: Node<'a>| {
        matches!(
            n.data.borrow().value,
            NodeValue::Link(_) | NodeValue::Image(_)
        )
    };
    let parents: Vec<Node<'a>> = enclosing(root, is_media)
        .filter(|&(node, media)| media.is_none() && text_context(node))
        .map(|(node, _)| node)
        .collect();
    for parent in parents {
        split_schemes(arena, parent, &source);
        for run in runs(parent, &source) {
            let parts = parts(&run);
            if parts != current(&run) {
                rebuild(arena, &run, &parts, &source);
            }
        }
    }
}

/// A block or span whose children are text that cmark-gfm scans.
fn text_context(node: Node<'_>) -> bool {
    matches!(
        node.data.borrow().value,
        NodeValue::Paragraph | NodeValue::Heading(_) | NodeValue::TableCell
    ) || emphasis(node)
}

fn emphasis(node: Node<'_>) -> bool {
    matches!(
        node.data.borrow().value,
        NodeValue::Emph(_)
            | NodeValue::Strong(_)
            | NodeValue::Strikethrough(_)
            | NodeValue::Underline
    )
}

/// The text of a link that comrak's email scan made, and whether its URL is
/// that text, as for a `mailto:` or `xmpp:` it read along.
fn comrak_email(node: Node<'_>) -> Option<(String, bool)> {
    let NodeValue::Link(link) = &node.data.borrow().value else {
        return None;
    };
    let child = node.first_child()?;
    if child.next_sibling().is_some() || !link.title.is_empty() {
        return None;
    }
    let NodeValue::Text(text) = &child.data.borrow().value else {
        return None;
    };
    let text = text.to_string();
    let schemed = link.url == text && SCHEMES.iter().any(|s| text.contains(s));
    let plain = link.url.strip_prefix("mailto:") == Some(&text);
    (text.contains('@') && (schemed || plain)).then_some((text, schemed))
}

/// micromark knows no `xmpp:` and keeps a `mailto:` only where no address
/// character opens it: the rest of such a link is a plain address.
fn split_schemes<'a>(arena: &'a comrak::Arena<'a>, parent: Node<'a>, source: &Source<'_>) {
    let links: Vec<_> = parent
        .children()
        .filter_map(|n| Some((n, comrak_email(n)?)))
        .collect();
    for (node, (text, schemed)) in links {
        if !schemed {
            continue;
        }
        let Some((at, scheme)) = SCHEMES.iter().find_map(|s| Some((text.find(s)?, *s))) else {
            continue;
        };
        if at == 0 && scheme == "mailto:" {
            continue;
        }
        let pos = node.data.borrow().sourcepos;
        let Some((start, _)) = source.range(pos) else {
            continue;
        };
        let cut = at + scheme.len();
        let head = source.pos(pos.start.line, start, start + cut);
        let prefix = NodeValue::Text(text[..cut].to_owned().into());
        node.insert_before(arena.alloc(Ast::new_with_sourcepos(prefix, head).into()));
        let tail = Sourcepos::from((
            pos.start.line,
            head.end.column + 1,
            pos.end.line,
            pos.end.column,
        ));
        let mut data = node.data.borrow_mut();
        data.value = NodeValue::Link(Box::new(NodeLink::new(
            format!("mailto:{}", &text[cut..]),
            String::new(),
        )));
        data.sourcepos = tail;
        drop(data);
        if let Some(child) = node.first_child() {
            let mut data = child.data.borrow_mut();
            data.value = NodeValue::Text(text[cut..].to_owned().into());
            data.sourcepos = tail;
        }
    }
}

fn atom<'a>(node: Node<'a>, source: &Source<'_>) -> Option<Atom<'a>> {
    let range = source.range(node.data.borrow().sourcepos)?;
    let raw = source.read.get(range.0..range.1)?;
    let (text, link) = match &node.data.borrow().value {
        NodeValue::Text(text) => (text.to_string(), false),
        NodeValue::Link(_) => (comrak_email(node)?.0, true),
        _ => return None,
    };
    let bytes = escaped_bytes(raw, &text, range.0)?;
    Some(Atom {
        node,
        text,
        bytes,
        link,
    })
}

fn runs<'a>(parent: Node<'a>, source: &Source<'_>) -> Vec<Run<'a>> {
    let mut runs = Vec::new();
    let mut atoms: Vec<Atom<'a>> = Vec::new();
    for child in parent.children() {
        let found = atom(child, source);
        let joins = |a: &Atom<'a>| atoms.last().is_none_or(|last| last.end() == a.start());
        if !found.as_ref().is_some_and(joins) {
            runs.extend(run(parent, std::mem::take(&mut atoms), Some(child), source));
        }
        atoms.extend(found);
    }
    runs.extend(run(parent, atoms, None, source));
    runs
}

fn run<'a>(
    parent: Node<'a>,
    atoms: Vec<Atom<'a>>,
    next: Option<Node<'a>>,
    source: &Source<'_>,
) -> Option<Run<'a>> {
    let first = atoms.first()?;
    let last = atoms.last()?;
    if !atoms.iter().any(|a| a.text.contains('@')) {
        return None;
    }
    let mut text = String::new();
    let mut bytes = Vec::new();
    for atom in &atoms {
        text.push_str(&atom.text);
        bytes.extend(&atom.bytes);
    }
    // An address at the edge goes on into the text beside the run, unless
    // an emphasis marker stands there.
    let marker = |sibling: Option<Node<'a>>| sibling.is_none() && emphasis(parent);
    let before = first.start().checked_sub(1).and_then(|b| source.byte(b));
    let after = source.byte(last.end());
    let open_before = !before.is_some_and(local) || marker(first.node.previous_sibling());
    let open_after = !after.is_some_and(domain) || marker(next);
    Some(Run {
        atoms,
        text,
        bytes,
        open_before,
        open_after,
    })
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
        } else if !c.is_ascii_alphanumeric() && c != b'-' && c != b'_' {
            break;
        }
        end += 1;
    }
    let last = text.get(end - 1)?;
    (end - at >= 2 && dots > 0 && last.is_ascii_alphabetic()).then_some((start, end))
}

/// The parts cmark-gfm reads in the run: each address, with a `mailto:`
/// before it that no address character opens.
fn parts(run: &Run<'_>) -> Vec<Part> {
    let text = run.text.as_bytes();
    let mut parts = Vec::new();
    let mut from = 0;
    for (at, _) in run.text.match_indices('@') {
        let Some((mut start, end)) = address_at(text, at) else {
            continue;
        };
        if start < from || start == 0 && !run.open_before || end == text.len() && !run.open_after {
            continue;
        }
        if let Some(scheme) = start.checked_sub(7).filter(|&s| {
            s >= from
                && run.text.get(s..start) == Some("mailto:")
                && s.checked_sub(1)
                    .and_then(|b| text.get(b))
                    .is_none_or(|&c| !local(c))
        }) {
            start = scheme;
        }
        if start > from {
            parts.push(Part::Text(from, start));
        }
        parts.push(Part::Email(start, end));
        from = end;
    }
    if from < text.len() {
        parts.push(Part::Text(from, text.len()));
    }
    parts
}

/// The parts the run holds now, its adjacent text atoms as one.
fn current(run: &Run<'_>) -> Vec<Part> {
    let mut parts: Vec<Part> = Vec::new();
    let mut at = 0;
    for atom in &run.atoms {
        let end = at + atom.text.len();
        match (parts.last_mut(), atom.link) {
            (Some(Part::Text(_, last)), false) => *last = end,
            (_, false) => parts.push(Part::Text(at, end)),
            (_, true) => parts.push(Part::Email(at, end)),
        }
        at = end;
    }
    parts
}

fn rebuild<'a>(arena: &'a comrak::Arena<'a>, run: &Run<'a>, parts: &[Part], source: &Source<'_>) {
    let Some(anchor) = run.atoms.first().map(|a| a.node) else {
        return;
    };
    let line = anchor.data.borrow().sourcepos.start.line;
    let pos = |from: usize, to: usize| {
        let start = run.bytes.get(from).map_or(0, |b| b.0);
        let end = run.bytes.get(to - 1).map_or(start, |b| b.1);
        source.pos(line, start, end)
    };
    let text = |from: usize, to: usize| -> Node<'a> {
        let value = NodeValue::Text(run.text[from..to].to_owned().into());
        arena.alloc(Ast::new_with_sourcepos(value, pos(from, to)).into())
    };
    for &part in parts {
        let node = match part {
            Part::Text(from, to) => text(from, to),
            Part::Email(from, to) => {
                let address = &run.text[from..to];
                let url = if address.starts_with("mailto:") {
                    address.to_owned()
                } else {
                    format!("mailto:{address}")
                };
                let link = NodeValue::Link(Box::new(NodeLink::new(url, String::new())));
                let node: Node<'a> =
                    arena.alloc(Ast::new_with_sourcepos(link, pos(from, to)).into());
                node.append(text(from, to));
                node
            }
        };
        anchor.insert_before(node);
    }
    for atom in &run.atoms {
        atom.node.detach();
    }
}
