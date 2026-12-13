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

/// A character reference in the scanned text: micromark reads it apart.
const REFERENCE: u8 = 0;
/// An escaped `+` in the scanned text: it ends the run, and the address
/// character it stands for keeps an address from starting after it.
const PLUS: u8 = 1;

fn local(c: u8) -> bool {
    c.is_ascii_alphanumeric() || b".+_-".contains(&c)
}

fn domain(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'-'
}

/// The source of `read` as lines.
struct Source<'s> {
    read: &'s str,
    /// The reread's stand-in for each escaped character of an email literal
    /// holding `\\+`; the one for `+` comes first.
    keys: &'s [(&'s str, u8)],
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

    /// What the source `range` of a text byte is to the address scan.
    fn scanned(&self, byte: u8, (from, to): (usize, usize)) -> u8 {
        let spelled = self.read.get(from..to);
        if self.byte(from) == Some(b'&') {
            REFERENCE
        } else if spelled == Some("\\+") || spelled == self.keys.first().map(|k| k.0) {
            PLUS
        } else {
            byte
        }
    }

    /// Whether `raw` holds a stand-in of the reread.
    fn keyed(&self, raw: &str) -> bool {
        self.keys.iter().any(|(key, _)| raw.contains(key))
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

/// A run node: text whose source spells it with backslash escapes,
/// character references and reread stand-ins, or an email link comrak made
/// from plain text.
struct Atom<'a> {
    node: Node<'a>,
    text: String,
    /// The source range of each byte of `text`: two bytes for an escape.
    bytes: Vec<(usize, usize)>,
    link: bool,
    escaped: bool,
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
/// `None` when `raw` spells it otherwise than with escapes and character
/// references.
fn escaped_bytes(
    raw: &str,
    text: &str,
    base: usize,
    keys: &[(&str, u8)],
) -> Option<Vec<(usize, usize)>> {
    let mut bytes = Vec::with_capacity(text.len());
    let (mut at, mut t) = (0, 0);
    while t < text.len() {
        let (width, len) = spelling(raw.as_bytes(), at, text, t, keys)?;
        bytes.extend(std::iter::repeat_n((base + at, base + at + width), len));
        at += width;
        t += len;
    }
    (at == raw.len()).then_some(bytes)
}

/// How `raw` at `at` spells `text` at `t`: its source width and text length.
fn spelling(
    raw: &[u8],
    at: usize,
    text: &str,
    t: usize,
    keys: &[(&str, u8)],
) -> Option<(usize, usize)> {
    let b = *text.as_bytes().get(t)?;
    let rest = raw.get(at..)?;
    if let Some(&(key, c)) = keys
        .iter()
        .find(|(key, _)| rest.starts_with(key.as_bytes()))
    {
        return (c == b).then_some((key.len(), 1));
    }
    if rest.first() == Some(&b'\\') && rest.get(1) == Some(&b) && b.is_ascii_punctuation() {
        return Some((2, 1));
    }
    // Continuation bytes have no `str` boundary, but still spell the text.
    if b >= 0x80 {
        return (rest.first() == Some(&b)).then_some((1, 1));
    }
    let tail = text.get(t..)?;
    match reference(rest).filter(|&(w, _)| {
        rest.get(..w)
            .is_some_and(|r| !tail.as_bytes().starts_with(r))
    }) {
        Some((width, Some(c))) => tail.starts_with(c).then_some((width, c.len_utf8())),
        // A named reference reads as one or two characters: the width after
        // which the source goes on spelling the text.
        Some((width, None)) => tail
            .char_indices()
            .map(|(i, c)| i + c.len_utf8())
            .take(2)
            .find(|&len| {
                t + len == text.len() && at + width == raw.len()
                    || plain(raw, at + width, text, t + len)
            })
            .map(|len| (width, len)),
        None => (rest.first() == Some(&b)).then_some((1, 1)),
    }
}

/// Whether `raw` at `at` spells `text` at `t` with a plain byte or an escape.
fn plain(raw: &[u8], at: usize, text: &str, t: usize) -> bool {
    let (Some(&b), Some(&r)) = (text.as_bytes().get(t), raw.get(at)) else {
        return false;
    };
    r == b || r == b'\\' && raw.get(at + 1) == Some(&b) || r == b'&'
}

/// The width of the character reference `raw` opens with, and the
/// character a numeric one stands for.
fn reference(raw: &[u8]) -> Option<(usize, Option<char>)> {
    let end = raw.iter().take(34).position(|&b| b == b';')?;
    let numeric = |digits: &[u8], radix: u32, most: usize| {
        let valid = (1..=most).contains(&digits.len()) && digits.iter().all(u8::is_ascii_hexdigit);
        let value = u32::from_str_radix(std::str::from_utf8(digits).ok()?, radix).ok()?;
        valid.then(|| {
            Some(
                char::from_u32(value)
                    .filter(|&c| c != '\0')
                    .unwrap_or('\u{fffd}'),
            )
        })
    };
    let read = match raw.get(..end)? {
        [b'&', b'#', b'x' | b'X', hex @ ..] => numeric(hex, 16, 6)?,
        [b'&', b'#', digits @ ..] => numeric(digits, 10, 7)?,
        [b'&', first, name @ ..]
            if first.is_ascii_alphabetic()
                && !name.is_empty()
                && name.iter().all(u8::is_ascii_alphanumeric) =>
        {
            None
        }
        _ => return None,
    };
    Some((end + 1, read))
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

impl Run<'_> {
    /// A raw @ reachable from each byte through email-local characters.
    fn raw_at_ahead(&self, source: &Source<'_>) -> (Vec<bool>, Vec<bool>) {
        let mut ahead = vec![false; self.text.len()];
        let mut plus_only = vec![false; self.text.len()];
        let mut raw_at = false;
        let mut plus_at = false;
        for (index, (byte, &(from, _))) in self.text.bytes().zip(&self.bytes).enumerate().rev() {
            raw_at = if byte == b'@' {
                source.byte(from) == Some(b'@')
            } else {
                raw_at && local(byte)
            };
            plus_at = if byte == b'@' {
                source.byte(from) == Some(b'@')
            } else {
                plus_at
                    && local(byte)
                    && (source.byte(from) != Some(b'\\') || source.byte(from + 1) == Some(b'+'))
            };
            if let Some(slot) = ahead.get_mut(index) {
                *slot = raw_at;
            }
            if let Some(slot) = plus_only.get_mut(index) {
                *slot = plus_at;
            }
        }
        (ahead, plus_only)
    }

    fn scan(&self, source: &Source<'_>) -> Vec<u8> {
        let mut scan = Vec::with_capacity(self.text.len());
        let mut last_at = None;
        let mut brackets = 0usize;
        let (raw_at_ahead, plus_only) = self.raw_at_ahead(source);
        let mut atom_index = 0usize;
        for (index, (byte, &range)) in self.text.bytes().zip(&self.bytes).enumerate() {
            let mut scanned = source.scanned(byte, range);
            while self
                .atoms
                .get(atom_index)
                .is_some_and(|atom| range.0 >= atom.end())
            {
                atom_index += 1;
            }
            let unlinked = self.atoms.get(atom_index).is_some_and(|atom| !atom.link);
            if scanned == PLUS && unlinked && plus_only.get(index) == Some(&true) {
                scanned = b'+';
            }
            if escape_ends_address(
                self,
                source,
                range,
                last_at,
                &scan,
                brackets,
                raw_at_ahead.get(index).copied().unwrap_or(false),
            ) {
                scanned = REFERENCE;
            }
            if source.byte(range.0) == Some(b'[') {
                brackets += 1;
            } else if source.byte(range.0) == Some(b']') {
                brackets = brackets.saturating_sub(1);
            }
            scan.push(scanned);
            if scanned == b'@' {
                last_at = Some(scan.len() - 1);
            }
        }
        scan
    }
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Part {
    Text(usize, usize),
    Email(usize, usize),
}

pub(super) fn link<'a>(
    arena: &'a comrak::Arena<'a>,
    root: Node<'a>,
    read: &str,
    keys: &[(&str, u8)],
) {
    if !read.contains('@') {
        return;
    }
    let source = Source {
        read,
        keys,
        starts: std::iter::once(0)
            .chain(read.match_indices('\n').map(|(at, _)| at + 1))
            .collect(),
    };
    unwrap_address_openers(arena, root, &source);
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
            let parts = parts(&run, &source);
            if parts != current(&run) {
                rebuild(arena, &run, &parts, &source);
            }
        }
    }
}

/// comrak can read a leading `_` as emphasis before the email scan. micromark
/// takes it into the address when punctuation separates the address from the
/// closing `_`; expose the whole source run to the email pass in that case.
fn unwrap_address_openers<'a>(arena: &'a comrak::Arena<'a>, root: Node<'a>, source: &Source<'_>) {
    let emphases: Vec<_> = root
        .descendants()
        .filter(|node| matches!(node.data.borrow().value, NodeValue::Emph(_)))
        .collect();
    for node in emphases {
        if node.ancestors().any(|parent| {
            matches!(
                parent.data.borrow().value,
                NodeValue::Link(_) | NodeValue::Image(_)
            )
        }) {
            continue;
        }
        let pos = node.data.borrow().sourcepos;
        let Some((start, end)) = source.range(pos) else {
            continue;
        };
        let Some(raw) = source.read.get(start..end) else {
            continue;
        };
        if !raw.starts_with('_') || !raw.ends_with('_') || raw.len() < 4 {
            continue;
        }
        let Some((from, to)) = raw.find('@').and_then(|at| address_at(raw.as_bytes(), at)) else {
            continue;
        };
        if from != 0 || to >= raw.len() - 1 {
            continue;
        }
        let open = NodeValue::Text("_".into());
        let close = NodeValue::Text("_".into());
        node.insert_before(arena.alloc(
            Ast::new_with_sourcepos(open, source.pos(pos.start.line, start, start + 1)).into(),
        ));
        while let Some(child) = node.first_child() {
            node.insert_before(child);
        }
        node.insert_before(arena.alloc(
            Ast::new_with_sourcepos(close, source.pos(pos.start.line, end - 1, end)).into(),
        ));
        node.detach();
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
        // An authored `[..](..)` or `<..>` link keeps its destination.
        if matches!(source.byte(start), Some(b'[' | b'<')) {
            continue;
        }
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
    let (mut start, end) = source.range(node.data.borrow().sourcepos)?;
    // comrak starts a text node that opens with an escape after its backslash.
    let slashes = source
        .read
        .as_bytes()
        .get(..start)?
        .iter()
        .rev()
        .take_while(|&&b| b == b'\\')
        .count();
    let escaped = slashes % 2 == 1;
    if escaped {
        start -= 1;
    }
    let range = (start, end);
    let raw = source.read.get(start..end)?;
    let (text, link) = match &node.data.borrow().value {
        NodeValue::Text(text) => (text.to_string(), false),
        // The reread linked an address holding `\\+` as a whole.
        NodeValue::Link(_) if !source.keyed(raw) => (comrak_email(node)?.0, true),
        _ => return None,
    };
    let bytes = escaped_bytes(raw, &text, range.0, source.keys)?;
    Some(Atom {
        node,
        text,
        bytes,
        link,
        escaped,
    })
}

fn runs<'a>(parent: Node<'a>, source: &Source<'_>) -> Vec<Run<'a>> {
    let mut runs = Vec::new();
    let mut atoms: Vec<Atom<'a>> = Vec::new();
    for child in parent.children() {
        let found = atom(child, source);
        // micromark ends an email literal at a backslash.
        let joins = |a: &Atom<'a>| {
            atoms.last().is_none_or(|last| {
                last.end() == a.start() && !(a.escaped && micromark_literal(last, source))
            })
        };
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

/// Whether micromark reads the email link `atom` as a literal of its own:
/// no address character or `/` stands before it.
fn micromark_literal(atom: &Atom<'_>, source: &Source<'_>) -> bool {
    atom.link
        && atom
            .start()
            .checked_sub(1)
            .and_then(|b| source.byte(b))
            .is_none_or(|c| !local(c) && c != b'/')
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
/// before it that no address character opens. A character reference or an
/// escaped `+` ends an address, as carve-js reads them apart from the run.
fn parts(run: &Run<'_>, source: &Source<'_>) -> Vec<Part> {
    let scan = run.scan(source);
    let mut parts = Vec::new();
    let mut from = 0;
    let ats = scan.iter().enumerate().filter(|&(_, &b)| b == b'@');
    for (at, _) in ats {
        let Some((mut start, end)) = address_at(&scan, at) else {
            continue;
        };
        if skips_address(run, source, &scan, from, start, end) {
            continue;
        }
        if let Some(scheme) = start
            .checked_sub(7)
            .filter(|&s| s >= from && scheme_opens(run, source, s))
        {
            start = scheme;
        }
        if start > from {
            parts.push(Part::Text(from, start));
        }
        parts.push(Part::Email(start, end));
        from = end;
    }
    if from < scan.len() {
        parts.push(Part::Text(from, scan.len()));
    }
    parts
}

fn escape_ends_address(
    run: &Run<'_>,
    source: &Source<'_>,
    range: (usize, usize),
    last_at: Option<usize>,
    scan: &[u8],
    brackets: usize,
    following_address: bool,
) -> bool {
    brackets == 0
        && source.byte(range.0) == Some(b'\\')
        && (!following_address || source.byte(range.0 + 1) == Some(b'+'))
        && last_at.is_some_and(|at| {
            address_at(scan, at).is_some_and(|(start, end)| {
                end == scan.len()
                    && run.bytes.get(start..end).is_some_and(|bytes| {
                        bytes
                            .iter()
                            .all(|&(from, _)| source.byte(from) != Some(b'\\'))
                    })
            })
        })
}

fn skips_address(
    run: &Run<'_>,
    source: &Source<'_>,
    scan: &[u8],
    from: usize,
    start: usize,
    end: usize,
) -> bool {
    start < from
        || start.checked_sub(1).is_some_and(|before| {
            scan.get(before) == Some(&PLUS)
                || run
                    .bytes
                    .get(before)
                    .is_some_and(|&(at, _)| source.read.get(at..at + 2) == Some("\\+"))
        })
        || start == 0 && !run.open_before
        || end == scan.len() && !run.open_after
        || www_owns(run, source, start)
}

/// Whether an authored `mailto:` at `s`, which no address character opens,
/// goes with the address after it.
fn scheme_opens(run: &Run<'_>, source: &Source<'_>, s: usize) -> bool {
    let Some(&(at, _)) = run.bytes.get(s) else {
        return false;
    };
    source.read.get(at..at + 7) == Some("mailto:")
        && run.bytes.get(s + 6).is_some_and(|&(_, to)| to == at + 7)
        && at
            .checked_sub(1)
            .and_then(|b| source.byte(b))
            .is_none_or(|c| !local(c))
}

/// A `www.` literal with an immediate escape belongs to the www reader,
/// which takes precedence over an email beginning at the same byte.
fn www_owns(run: &Run<'_>, source: &Source<'_>, start: usize) -> bool {
    let Some(&(from, _)) = run.bytes.get(start) else {
        return false;
    };
    let opens = source
        .read
        .get(from..from + 4)
        .is_some_and(|s| s.eq_ignore_ascii_case("www."));
    let boundary = from
        .checked_sub(1)
        .and_then(|b| source.byte(b))
        .is_none_or(|c| c.is_ascii_whitespace() || b"(*_[]~".contains(&c));
    opens && boundary && source.byte(from + 4) == Some(b'\\')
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
