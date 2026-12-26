//! The resolution order (C2-A-025, C2-H-025, C2-H-087, C2-H-150, C2-H-170):
//! the document body in document order, a node before the nodes inside it and
//! a title before the children, then the notes in the order of their numbers.
//! Footnote numbers are assigned while the order is built, because they decide
//! the order of the notes.

use crate::ast::{Document, Node};
use crate::hash::AddrMap;

use std::collections::HashMap;

/// The address of a node, the key of every per-node result.
#[must_use]
pub fn addr(n: &Node<'_>) -> usize {
    std::ptr::from_ref(n).addr()
}

/// One visited node and the facts of its place that numbering reads.
#[derive(Clone, Copy)]
pub struct Visit<'r, 'a> {
    pub node: &'r Node<'a>,
    /// A `figure` or `table` directly inside a `figure_group` (C2-H-066).
    pub panel: bool,
    /// Inside a `figure` or `figure_group` whose caption has a mark (C2-H-151).
    pub in_marked_figure: bool,
}

/// A note of the footnote sequence: a `footnote` definition or an
/// `inline_footnote`, with the references that use it in order.
pub struct Note<'r, 'a> {
    pub node: &'r Node<'a>,
    pub refs: Vec<&'r Node<'a>>,
}

/// The resolution order and the footnote sequence.
#[derive(Default)]
pub struct Order<'r, 'a> {
    pub visits: Vec<Visit<'r, 'a>>,
    pub notes: Vec<Note<'r, 'a>>,
    /// Address of a `footnote_ref` or `inline_footnote` to its number.
    pub number: AddrMap<usize, usize>,
    /// The note of each definition, by the address of the definition.
    note_of_def: AddrMap<usize, usize>,
    /// With [`Order::build_collecting`]: the nodes of `every_node`, gathered
    /// on the walk in document order.
    found: Option<Vec<&'r Node<'a>>>,
}

/// Where a footnote reference finds its definition.
enum Defs<'r, 'a, 'f> {
    /// The first definition of each key at the top level (C2-A-080).
    Top(HashMap<&'a str, &'r Node<'a>>),
    /// C2-N-055: the definitions of the reference's own file, then outward.
    Files(&'f super::files::Files<'a>, AddrMap<usize, &'r Node<'a>>),
}

impl<'r, 'a> Defs<'r, 'a, '_> {
    fn get(&self, r: &Node<'a>, key: &str) -> Option<&'r Node<'a>> {
        match self {
            Defs::Top(m) => m.get(key).copied(),
            Defs::Files(f, by) => f.note(r, key).and_then(|a| by.get(&a).copied()),
        }
    }
}

/// Every footnote definition of a tree whose includes were expanded, by its
/// [`super::files::inner`] address; they stand where the includes stood.
fn all_defs<'r, 'a>(nodes: &'r [Node<'a>], out: &mut AddrMap<usize, &'r Node<'a>>) {
    for n in nodes {
        match n {
            Node::Footnote(f) => {
                out.insert(super::files::inner(n), n);
                // C2-N-053: an include in a note brings the notes of its file.
                all_defs(&*f.children, out);
            }
            Node::Include(i) => all_defs(i.children.as_deref().unwrap_or_default(), out),
            Node::List(l) => l
                .children
                .iter()
                .for_each(|c| all_defs(std::slice::from_ref(c), out)),
            Node::DefinitionList(d) => d
                .children
                .iter()
                .for_each(|c| all_defs(std::slice::from_ref(c), out)),
            Node::BlockExtension(_) => {
                // Use the same view as reference resolution and file lookup.
                all_defs(main_list(n), out);
                for slot in super::view::rendered_slots(n) {
                    all_defs(slot.nodes, out);
                }
            }
            _ if crate::include::holds_blocks(n) => all_defs(n.children().unwrap_or_default(), out),
            _ => {}
        }
    }
}

/// The first `footnote` definition of each key (C2-A-080).
#[must_use]
pub fn footnote_defs<'r, 'a>(doc: &'r Document<'a>) -> HashMap<&'a str, &'r Node<'a>> {
    let mut defs = HashMap::new();
    for c in doc.children.iter() {
        if let Node::Footnote(f) = c {
            defs.entry(f.key).or_insert(c);
        }
    }
    defs
}

impl<'r, 'a> Order<'r, 'a> {
    /// Builds the order of `doc`.
    #[must_use]
    pub fn build(doc: &'r Document<'a>) -> Self {
        Self::build_with(doc, None)
    }

    /// The order of a tree, with the files of its expanded includes.
    #[must_use]
    pub fn build_with(doc: &'r Document<'a>, files: Option<&super::files::Files<'a>>) -> Self {
        Self::build_inner(doc, files, false)
    }

    /// [`Order::build_with`], also gathering the nodes of `every_node`.
    pub(crate) fn build_collecting(
        doc: &'r Document<'a>,
        files: Option<&super::files::Files<'a>>,
    ) -> Self {
        Self::build_inner(doc, files, true)
    }

    /// The nodes `every_node` gives, where the walk met them in document order.
    pub(crate) fn take_found(&mut self) -> Option<Vec<&'r Node<'a>>> {
        self.found.take()
    }

    fn build_inner(
        doc: &'r Document<'a>,
        files: Option<&super::files::Files<'a>>,
        collect: bool,
    ) -> Self {
        let defs = match files {
            None => Defs::Top(footnote_defs(doc)),
            Some(f) => {
                let mut by = AddrMap::default();
                all_defs(&*doc.children, &mut by);
                Defs::Files(f, by)
            }
        };
        let mut o = Order {
            found: collect.then(Vec::new),
            ..Order::default()
        };
        let top = Ctx {
            panel: false,
            in_marked_figure: false,
            note: 0,
            region: Region::Body,
            block_depth: 0,
        };
        let mut walk = super::walk::Slots::new(&[], top);
        for c in doc.children.iter() {
            if matches!(c, Node::Footnote(_)) {
                if let Some(found) = o.found.as_mut() {
                    crate::resolve::every_node(std::slice::from_ref(c), found, 1);
                }
            } else {
                walk.push(std::slice::from_ref(c), top);
                o.walk(&mut walk, &defs);
            }
        }
        let mut i = 0;
        while let Some(note) = o.notes.get(i) {
            let content: &'r [Node<'a>] = match note.node {
                Node::Footnote(f) => &*f.children,
                Node::InlineFootnote(f) => &*f.children,
                _ => &[],
            };
            i += 1;
            let ctx = Ctx {
                panel: false,
                in_marked_figure: false,
                note: i,
                block_depth: 1,
                ..top
            };
            walk.push(content, ctx);
            o.walk(&mut walk, &defs);
        }
        o
    }

    fn walk(&mut self, walk: &mut super::walk::Slots<'r, 'a, Ctx>, defs: &Defs<'r, 'a, '_>) {
        while let Some((n, ctx)) = walk.next() {
            let Some(block_depth) = ctx.child_level(n) else {
                continue;
            };
            self.gather(n, ctx.note);
            if ctx.region == Region::Columns || !self.visit(n, defs, ctx) {
                continue;
            }
            if let Node::Table(t) = n
                && ctx.note == 0
                && self.found.is_some()
            {
                walk.push(
                    t.columns,
                    Ctx {
                        region: Region::Columns,
                        ..ctx
                    },
                );
            }
            let marked = ctx.in_marked_figure
                || (matches!(
                    n,
                    Node::Paragraph(_)
                        | Node::CodeBlock(_)
                        | Node::BlockQuote(_)
                        | Node::BlockExtension(_)
                        | Node::FigureGroup(_)
                ) && caption_marked(n));
            walk.descend_ordered(
                n,
                Ctx {
                    panel: matches!(n, Node::FigureGroup(_)),
                    in_marked_figure: marked,
                    block_depth,
                    region: if matches!(n, Node::SnippetDefinition(_)) {
                        Region::Definition
                    } else {
                        ctx.region
                    },
                    ..ctx
                },
            );
        }
    }

    fn visit(&mut self, n: &'r Node<'a>, defs: &Defs<'r, 'a, '_>, ctx: Ctx) -> bool {
        // No reader of the order looks at these leaves.
        if matches!(
            n,
            Node::Text(_)
                | Node::SoftBreak(_)
                | Node::HardBreak(_)
                | Node::NonBreakingSpace(_)
                | Node::SmartPunctuation(_)
        ) {
            return false;
        }
        self.visits.push(Visit {
            node: n,
            panel: ctx.panel && is_panel(n),
            in_marked_figure: ctx.in_marked_figure,
        });
        if ctx.region == Region::Definition
            && matches!(n, Node::FootnoteRef(_) | Node::InlineFootnote(_))
        {
            self.visits.pop();
            return false;
        }
        match n {
            Node::FootnoteRef(r) => {
                if let Some(def) = defs.get(n, r.key) {
                    self.use_note(n, def, true);
                }
                return false;
            }
            // Definitions are read as notes, in the order of their numbers.
            Node::Footnote(note) if matches!(defs, Defs::Files(..)) => {
                if let Some(found) = self.found.as_mut().filter(|_| ctx.note == 0) {
                    crate::resolve::every_node(note.children, found, 1);
                }
                self.visits.pop();
                return false;
            }
            Node::InlineFootnote(_) => {
                self.use_note(n, n, false);
                return false;
            }
            _ => {}
        }
        true
    }

    // C2-A-025: inline note content belongs here, before the later note-numbering walk.
    fn gather(&mut self, n: &'r Node<'a>, note: usize) {
        let Some(found) = self.found.as_mut().filter(|_| note == 0) else {
            return;
        };
        if crate::resolve::gathered(n) {
            found.push(n);
        }
        if let Node::InlineFootnote(note) = n {
            crate::resolve::every_node(note.children, found, 1);
        }
    }

    fn use_note(&mut self, r: &'r Node<'a>, note: &'r Node<'a>, shared: bool) {
        let existing = shared
            .then(|| self.note_of_def.get(&addr(note)).copied())
            .flatten();
        let idx = existing.unwrap_or_else(|| {
            self.notes.push(Note {
                node: note,
                refs: Vec::new(),
            });
            let idx = self.notes.len() - 1;
            if shared {
                self.note_of_def.insert(addr(note), idx);
            }
            idx
        });
        if let Some(n) = self.notes.get_mut(idx) {
            n.refs.push(r);
        }
        self.number.insert(addr(r), idx + 1);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Region {
    Body,
    Definition,
    Columns,
}

#[derive(Clone, Copy)]
struct Ctx {
    panel: bool,
    in_marked_figure: bool,
    note: usize,
    region: Region,
    block_depth: u16,
}

impl Ctx {
    /// Follow the HTML block entry points. Captions, inline wrappers and
    /// expanded includes preserve their surrounding level. A description is
    /// emitted after its paragraph, at the paragraph's own level.
    fn child_level(self, node: &Node<'_>) -> Option<u16> {
        let level = self.block_depth;
        match node {
            Node::ListItem(_) | Node::DefinitionDescription(_) | Node::TableCell(_) => {
                Some(level + 1)
            }
            _ if self.panel && is_panel(node) => Some(level + 1),
            Node::BlockQuote(_) | Node::BlockExtension(_) | Node::CodeBlock(_)
                if caption_of(node).is_some() =>
            {
                Some(level)
            }
            Node::Table(_)
            | Node::Heading(_)
            | Node::LineBlock(_)
            | Node::CodeBlock(_)
            | Node::LeafExtension(_) => self.bounded_level(),
            _ if crate::include::holds_blocks(node) => self.bounded_level(),
            _ => Some(level),
        }
    }

    fn bounded_level(self) -> Option<u16> {
        (usize::from(self.block_depth) <= super::WALK_CAP).then_some(self.block_depth + 1)
    }
}

/// True when the caption of a figure, figure group or table holds a mark.
#[must_use]
pub fn caption_marked(n: &Node<'_>) -> bool {
    caption_of(n).is_some_and(|c| mark_of(c).is_some())
}

/// A panel of a figure group: a table, or an image paragraph, code block,
/// quote or math block with a caption (C2-A-084).
#[must_use]
pub fn is_panel(n: &Node<'_>) -> bool {
    match n {
        Node::Table(_) => true,
        Node::Paragraph(_) | Node::CodeBlock(_) | Node::BlockQuote(_) | Node::BlockExtension(_) => {
            caption_of(n).is_some()
        }
        _ => false,
    }
}

/// C2-X-082: the one core code block whose caption a fence claim still owns.
#[must_use]
pub fn captioned_fence<'r, 'a>(n: &'r Node<'a>) -> Option<&'r crate::ast::CodeBlock<'a>> {
    let Node::BlockExtension(ext) = n else {
        return None;
    };
    let claimed = ext.source.map_or_else(
        || ext.children.is_empty() && ext.slots.is_none(),
        |source| source.form == crate::ast::ExtensionForm::Fence,
    );
    if !claimed {
        return None;
    }
    let [Node::CodeBlock(code)] = &*ext.fallback else {
        return None;
    };
    code.caption.as_ref().map(|_| &**code)
}

/// The caption slot of a node.
#[must_use]
pub fn caption_of<'r, 'a>(n: &'r Node<'a>) -> Option<&'r Node<'a>> {
    match n {
        Node::Paragraph(p) => p.caption.as_deref(),
        Node::CodeBlock(c) => c.caption.as_deref(),
        Node::BlockExtension(_) => captioned_fence(n)?.caption.as_deref(),
        Node::BlockQuote(q) => q.caption.as_deref(),
        Node::FigureGroup(f) => f.caption.as_deref(),
        Node::Table(t) => t.caption.as_deref(),
        // C2-N-074: only an unexpanded include numbers and writes its own caption.
        Node::Include(i) if i.children.is_none() => i.caption.as_deref(),
        _ => None,
    }
}

/// The caption number node of a caption and the inline nodes before it: the
/// mark stands in the top-level inline content (C2-B-207).
#[must_use]
pub fn mark_of<'r, 'a>(caption: &'r Node<'a>) -> Option<(&'r Node<'a>, &'r [Node<'a>])> {
    let Node::Caption(c) = caption else {
        return None;
    };
    for block in c.children.iter() {
        let children = match block {
            Node::Paragraph(p) => &*p.children,
            Node::Heading(h) => &*h.children,
            _ => continue,
        };
        if let Some(i) = children
            .iter()
            .position(|x| matches!(x, Node::CaptionNumber(_)))
        {
            return Some((children.get(i)?, children.get(..i)?));
        }
    }
    None
}

/// The child slots of a node in resolution order: title, children, caption,
/// then the slots that only some types have. Resolution walks the named
/// slots of a rendered extension node after these (`resolve::view`).
pub fn slots<'r, 'a>(n: &'r Node<'a>) -> impl Iterator<Item = &'r Node<'a>> {
    let [title, main, caption, a, b] = slot_lists(n);
    title.iter().chain(main).chain(caption).chain(a).chain(b)
}

/// [`slots`] of either view: an extension node gives every list it holds, as resolution may visit
/// one and the core write another.
pub(crate) fn all_slots<'r, 'a>(n: &'r Node<'a>) -> impl Iterator<Item = &'r Node<'a>> {
    let (held, named) = match n {
        Node::BlockExtension(x) => ([&*x.children, &*x.fallback], x.slots.as_deref()),
        Node::InlineExtension(x) => (
            [&*x.children, x.fallback.as_deref().unwrap_or_default()],
            x.slots.as_deref(),
        ),
        _ => ([&[][..]; 2], None),
    };
    let extension = matches!(n, Node::BlockExtension(_) | Node::InlineExtension(_));
    let named = named.into_iter().flatten().flat_map(|slot| &*slot.nodes);
    let other = (!extension).then(|| slots(n)).into_iter().flatten();
    held.into_iter().flatten().chain(named).chain(other)
}

/// The slots of [`slots`] as lists, in the same order.
#[must_use]
pub fn slot_lists<'r, 'a>(n: &'r Node<'a>) -> [&'r [Node<'a>]; 5] {
    let title: &[Node<'a>] = match n {
        Node::Admonition(x) => x.title.as_deref(),
        Node::Directive(x) => x.title.as_deref(),
        Node::Div(x) => x.title.as_deref(),
        Node::CodeBlock(x) => x.title.as_deref(),
        Node::BlockExtension(x) => Some(super::view::degraded_caption(x)),
        _ => None,
    }
    .unwrap_or_default();
    let main = main_list(n);
    let (a, b): (&[Node<'a>], &[Node<'a>]) = match n {
        Node::Image(x) => (x.long_description.as_deref().unwrap_or_default(), &[]),
        Node::Ruby(x) => (&*x.pairs, &[]),
        Node::RubyPair(x) => (&*x.base, &*x.annotation),
        _ => (&[], &[]),
    };
    let caption = caption_of(n).map_or(&[][..], std::slice::from_ref);
    [title, main, caption, a, b]
}

/// The children of a node, or the view of an extension node that resolution
/// visits (C2-X-032).
fn main_list<'r, 'a>(n: &'r Node<'a>) -> &'r [Node<'a>] {
    match n {
        Node::BlockExtension(x) if captioned_fence(n).is_some() => &*x.children,
        Node::BlockExtension(x) if super::view::rendered(n) => &*x.children,
        Node::BlockExtension(x) => &*x.fallback,
        Node::InlineExtension(x) if super::view::rendered(n) => &*x.children,
        Node::InlineExtension(x) if x.name.contains('.') => {
            x.fallback.as_deref().unwrap_or_default()
        }
        _ => n.children().unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::Order;
    use serde::Deserialize as _;

    fn assert_gathered(input: &str, name: &str) -> Result<(), Box<dyn std::error::Error>> {
        let arena = crate::Arena::new();
        let doc = crate::parse_in(input, &arena)?;
        let files = crate::resolve::files::Files::build(&doc, std::collections::HashMap::new());
        let mut expected = Vec::new();
        crate::resolve::every_node(doc.children, &mut expected, 1);
        for scoped in [None, Some(&files)] {
            let mut order = Order::build_collecting(&doc, scoped);
            let Some(found) = order.take_found() else {
                return Err(std::io::Error::other(format!("{name}: no gathered nodes")).into());
            };
            assert_eq!(
                found.len(),
                expected.len(),
                "{name}: scoped={}",
                scoped.is_some()
            );
            for (index, (got, want)) in found.iter().zip(&expected).enumerate() {
                assert!(
                    std::ptr::eq(*got, *want),
                    "{name}: scoped={}, node {index}",
                    scoped.is_some()
                );
            }
        }
        Ok(())
    }

    #[test]
    fn gathered_nodes_match_document_order() -> Result<(), Box<dyn std::error::Error>> {
        let mut note_inputs = Vec::new();
        for (file, field, text) in [
            (
                "clause-cases",
                "cases",
                include_str!(concat!(env!("OUT_DIR"), "/clause_cases.json")),
            ),
            (
                "examples",
                "examples",
                include_str!("../../spec-conformance/examples.json"),
            ),
        ] {
            let mut reader = serde_json::Deserializer::from_str(text);
            reader.disable_recursion_limit();
            let corpus = serde_json::Value::deserialize(&mut reader)?;
            let cases = corpus
                .get(field)
                .and_then(serde_json::Value::as_array)
                .ok_or_else(|| std::io::Error::other(file))?;
            for case in cases {
                if let Some(input) = case.get("input").and_then(serde_json::Value::as_str) {
                    let name = case
                        .get("id")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or(file);
                    assert_gathered(input, name)?;
                    if input.contains("[^") {
                        note_inputs.push(input.to_owned());
                    }
                }
            }
        }
        for (name, input) in [
            ("note in quote", "a[^n]\n\n> [^n]: quoted *note*\n"),
            ("note in list", "a[^n]\n\n- [^n]: listed *note*\n"),
            ("reused note", "a[^n] b[^n]\n\n[^n]: *once*\n"),
            ("unused note", "a\n\n[^n]: *never*\n"),
            ("note before use", "[^n]: *first*\n\na[^n]\n"),
            ("nested notes", "a[^x]\n\n[^x]: b[^y]\n\n[^y]: *c*\n"),
            ("inline note", "a^[inline *note*] b\n"),
        ] {
            assert_gathered(input, name)?;
        }
        assert_gathered(&note_inputs.join("\n"), "joined footnote corpus")?;
        Ok(())
    }
}
