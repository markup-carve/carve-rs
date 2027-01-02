//! The whole-document facts a `render_diff` fragment resolves against
//! (C2-H-219): a fragment holds one block of its tree, but its references,
//! cross-references and numbers read the tree it came from, as a render does.

use super::order::{Order, Visit, addr, caption_of};
use super::{Needs, Res, caption_mark, caption_numbers, every_node, heading_ids, lookups, plain};
use crate::Arena;
use crate::ast::preorder::{self, Lists as _, View, reverse_from};
use crate::ast::{Document, Node, owned};
use crate::hash::AddrMap;
use crate::options::RenderOptions;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::collections::hash_map::Entry;
use std::rc::Rc;

/// A cross-reference target: its id, its text and, under `xrefDisplay`, its caption title.
pub(crate) type TargetText = (String, String, Option<String>);

/// A line value the checked tree reader refuses, reserved for diff-only spans.
pub(crate) const INTERNAL_LINE: u32 = 0;

/// Where a numbered node stands: its source span, or its content in a tree without positions.
#[derive(PartialEq, Eq, Hash)]
enum Identity {
    Span(u32, u32),
    Content(String),
}

/// The resolution facts of one whole tree.
#[derive(Default)]
pub(crate) struct Facts {
    targets: HashMap<String, String>,
    heading_ids: Vec<String>,
    heading_by_text: HashMap<String, usize>,
    /// Caption and equation numbers; `None` where one identity holds two numbers.
    numbers: HashMap<Identity, Option<i64>>,
    /// The text and caption title of each target id, the first of an id winning.
    texts: HashMap<String, (String, Option<String>)>,
}

thread_local! {
    static FACTS: RefCell<Option<Rc<Facts>>> = const { RefCell::new(None) };
    static FRAGMENT: Cell<bool> = const { Cell::new(false) };
    static INTERNAL_POSITIONS: Cell<bool> = const { Cell::new(false) };
    static PROFILED: RefCell<Option<Rc<HashSet<String>>>> = const { RefCell::new(None) };
}

/// The place of a node in its parent.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Step {
    Child(usize),
    Slot(usize, usize),
}

/// The number of a node in the saved tree; the root has 0.
type Place = usize;

/// Internal spans saved while a document transform reads the authored tree.
#[derive(Default)]
pub(crate) struct InternalPositions {
    /// Each node by its parent and its step: a path for each node would take the square of the depth.
    places: HashMap<(Place, Step), Place>,
    saved: HashMap<Place, (std::mem::Discriminant<owned::Node>, owned::Pos)>,
    caption_numbers: Vec<owned::Pos>,
    display_math: Vec<owned::Pos>,
    numbered_shapes: Vec<owned::Node>,
}

pub(crate) fn take_internal_positions(doc: &mut owned::Document) -> InternalPositions {
    if !INTERNAL_POSITIONS.with(Cell::get) {
        return InternalPositions::default();
    }
    let mut positions = InternalPositions::default();
    visit_places(&mut doc.children, |node, parent, step| {
        let place = positions.places.len() + 1;
        positions.places.insert((parent?, step), place);
        take_position(node, place, &mut positions);
        Some(place)
    });
    positions.numbered_shapes = NumberedShapeSummary::of(doc).shapes;
    positions
}

pub(crate) fn restore_internal_positions(doc: &mut owned::Document, positions: &InternalPositions) {
    if positions.saved.is_empty() {
        return;
    }
    let summary = NumberedShapeSummary::of(doc);
    let restore_numbered = summary.missing_caption == positions.caption_numbers.len()
        && summary.missing_math == positions.display_math.len()
        && summary.shapes == positions.numbered_shapes;
    let mut cursor = RestoreCursor {
        saved: positions,
        caption: 0,
        math: 0,
        restore_numbered,
    };
    visit_places(&mut doc.children, |node, parent, step| {
        let place = parent.and_then(|parent| positions.places.get(&(parent, step)).copied());
        cursor.restore(node, place);
        place
    });
}

#[derive(Default)]
struct NumberedShapeSummary {
    missing_caption: usize,
    missing_math: usize,
    shapes: Vec<owned::Node>,
}

impl NumberedShapeSummary {
    fn of(doc: &owned::Document) -> Self {
        let mut summary = Self::default();
        preorder::visit(&doc.children, View::All, |node| {
            summary.add(node);
            true
        });
        summary
    }

    fn add(&mut self, node: &owned::Node) {
        match node {
            owned::Node::Caption(_) if has_caption_number(node) => {
                self.shapes.push(node.clone());
            }
            owned::Node::Math(math) if math.display && math.number_prefix.is_some() => {
                self.shapes.push(node.clone());
                self.missing_math += usize::from(node.pos().is_none());
            }
            owned::Node::CaptionNumber(_) => {
                self.missing_caption += usize::from(node.pos().is_none());
            }
            _ => {}
        }
    }
}

fn has_caption_number(caption: &owned::Node) -> bool {
    let is_number = |node: &owned::Node| matches!(node, owned::Node::CaptionNumber(_));
    preorder::any(std::slice::from_ref(caption), View::Fields, is_number)
}

fn take_position(node: &mut owned::Node, place: Place, out: &mut InternalPositions) {
    let kind = std::mem::discriminant(&*node);
    if let Some(slot) = node.pos_slot()
        && slot
            .as_ref()
            .is_some_and(|pos| pos.start_line == INTERNAL_LINE)
        && let Some(pos) = slot.take()
    {
        match node {
            owned::Node::CaptionNumber(_) => out.caption_numbers.push(pos.clone()),
            owned::Node::Math(math) if math.display && math.number_prefix.is_some() => {
                out.display_math.push(pos.clone());
            }
            _ => {}
        }
        out.saved.insert(place, (kind, pos));
    }
}

struct RestoreCursor<'a> {
    saved: &'a InternalPositions,
    caption: usize,
    math: usize,
    restore_numbered: bool,
}

impl RestoreCursor<'_> {
    fn position_for(&mut self, node: &owned::Node, place: Option<Place>) -> Option<owned::Pos> {
        let numbered = matches!(node, owned::Node::CaptionNumber(_))
            || matches!(node, owned::Node::Math(m) if m.display && m.number_prefix.is_some());
        if numbered && !self.restore_numbered {
            return None;
        }
        if node.pos().is_none() {
            match node {
                owned::Node::CaptionNumber(_) => {
                    let pos = self.saved.caption_numbers.get(self.caption).cloned();
                    self.caption += 1;
                    return pos;
                }
                owned::Node::Math(m) if m.display && m.number_prefix.is_some() => {
                    let pos = self.saved.display_math.get(self.math).cloned();
                    self.math += 1;
                    return pos;
                }
                _ => {}
            }
        }
        self.saved
            .saved
            .get(&place?)
            .and_then(|(kind, pos)| (*kind == std::mem::discriminant(node)).then(|| pos.clone()))
    }

    fn restore(&mut self, node: &mut owned::Node, place: Option<Place>) {
        if let Some(pos) = self.position_for(node, place)
            && let Some(slot) = node.pos_slot()
            && slot.is_none()
        {
            *slot = Some(pos);
        }
    }
}

/// Visits every node in document order with the place of its parent and its step there. `visit` returns the place of
/// the node, `None` where the saved tree has no such node.
fn visit_places(
    nodes: &mut [owned::Node],
    mut visit: impl FnMut(&mut owned::Node, Option<Place>, Step) -> Option<Place>,
) {
    let top = nodes.iter_mut().enumerate();
    let mut open: Vec<_> = top.map(|(i, n)| (n, Some(0), Step::Child(i))).collect();
    open.reverse();
    while let Some((node, parent, step)) = open.pop() {
        let place = visit(node, parent, step);
        let at = open.len();
        let (mut children, mut slots) = (0, 0);
        node.lists_mut(View::All, &mut |named, list| {
            let (first, slot) = (children, slots);
            if named {
                slots += 1;
            } else {
                children += list.len();
            }
            open.extend(list.iter_mut().enumerate().map(|(i, child)| {
                let step = if named {
                    Step::Slot(slot, i)
                } else {
                    Step::Child(first + i)
                };
                (child, place, step)
            }));
        });
        reverse_from(&mut open, at);
    }
}

impl Facts {
    /// The number of the caption or equation at this span.
    pub(crate) fn number_at(&self, start: u32, end: u32) -> Option<i64> {
        *self.numbers.get(&Identity::Span(start, end))?
    }

    /// The facts of `doc`, an unresolved tree.
    pub(crate) fn of<'a>(doc: &Document<'a>, opts: &RenderOptions, arena: &'a Arena) -> Self {
        let mut order = Order::build_collecting(doc, None);
        let all = order.take_found().unwrap_or_else(|| {
            let mut all = Vec::new();
            every_node(&*doc.children, &mut all, 1);
            all
        });
        let mut res = AddrMap::default();
        let (ids, _) = heading_ids(
            &all,
            &order,
            opts.heading_ids,
            &mut res,
            arena,
            &mut Vec::new(),
        );
        let owners = caption_numbers(&order, opts, &mut res);
        let needs = Needs {
            headings: true,
            targets: true,
        };
        let (heading_ids, heading_by_text, targets) = lookups(&order, &ids, &owners, needs);
        let mut numbers = HashMap::new();
        for (node, identities) in numbered(&order, opts) {
            let Some(Res::Number(n)) = res.get(&addr(node)) else {
                continue;
            };
            for identity in identities {
                numbers
                    .entry(identity)
                    .and_modify(|seen: &mut Option<i64>| {
                        if *seen != Some(*n) {
                            *seen = None;
                        }
                    })
                    .or_insert(Some(*n));
            }
        }
        Self {
            targets: targets
                .into_iter()
                .map(|(k, v)| (k, v.to_string()))
                .collect(),
            heading_ids: heading_ids.into_iter().map(str::to_string).collect(),
            heading_by_text,
            numbers,
            texts: HashMap::new(),
        }
    }

    /// Adds the target texts of the resolved tree, in document order.
    pub(crate) fn with_texts(mut self, texts: Vec<TargetText>) -> Self {
        for (id, text, title) in texts {
            if let Entry::Vacant(slot) = self.texts.entry(id) {
                slot.insert((text, title));
            }
        }
        self
    }

    /// Runs `f` with `facts` standing for the resolution of every tree it resolves.
    pub(crate) fn scope<T>(facts: Option<&Rc<Self>>, internal: bool, f: impl FnOnce() -> T) -> T {
        let _restore = crate::scoped::replace(&FACTS, facts.cloned());
        let _fragment = crate::scoped::set(&FRAGMENT, true);
        let _internal = crate::scoped::set(&INTERNAL_POSITIONS, internal);
        f()
    }

    /// The ids of the headings.
    pub(crate) fn heading_ids(&self) -> impl Iterator<Item = &String> {
        self.heading_ids.iter()
    }

    /// The id a cross-reference key names, the key NFC-folded.
    pub(super) fn target(&self, key: &str) -> Option<&str> {
        self.targets.get(key).map(String::as_str)
    }

    /// The id of the first heading with the folded plain text `text`.
    pub(super) fn heading(&self, text: &str) -> Option<&str> {
        self.heading_by_text
            .get(text)
            .and_then(|i| self.heading_ids.get(*i))
            .map(String::as_str)
    }

    pub(super) fn has_headings(&self) -> bool {
        !self.heading_by_text.is_empty()
    }

    /// The text and caption title of the target `id`.
    pub(crate) fn target_text(&self, id: &str) -> Option<&(String, Option<String>)> {
        self.texts.get(id)
    }

    /// The ids of the targets that have another text or title in `other`.
    pub(crate) fn other_texts(&self, other: &Self) -> HashSet<String> {
        let changed = self.texts.iter().filter(|(id, text)| {
            let now = other.target_text(id);
            now.is_some_and(|now| now != *text)
        });
        changed.map(|(id, _)| id.clone()).collect()
    }
}

/// Runs `f` for trees that are already in the form their profile writes, so no render degrades them again. `hidden`
/// holds the ids of the headings the profile degraded.
pub(crate) fn profiled_scope<T>(hidden: Option<&Rc<HashSet<String>>>, f: impl FnOnce() -> T) -> T {
    let _restore = crate::scoped::replace(&PROFILED, hidden.cloned());
    f()
}

/// The degraded headings of the tree in scope, `None` where its render runs the profile.
pub(crate) fn profiled() -> Option<Rc<HashSet<String>>> {
    PROFILED.with(|cell| cell.borrow().clone())
}

/// Runs a host callback outside the facts in scope, so a render it starts resolves its own tree.
pub(crate) fn suspended<T>(f: impl FnOnce() -> T) -> T {
    if !in_scope() {
        return f();
    }
    let _restore = crate::scoped::replace(&FACTS, None);
    let _profiled = crate::scoped::replace(&PROFILED, None);
    let _fragment = crate::scoped::set(&FRAGMENT, false);
    let _internal = crate::scoped::set(&INTERNAL_POSITIONS, false);
    f()
}

/// Internal spans identify numbered fragments during resolution, then leave the render view.
pub(crate) fn clear_internal_positions(doc: &mut crate::ast::Document<'_>) {
    if !INTERNAL_POSITIONS.with(Cell::get) {
        return;
    }
    preorder::visit_mut(doc.children, View::All, clear_node_position);
}

/// Resolves a render view, then removes copied positions before HTML and host callbacks.
/// `sources` holds the text of the included files by id, where the caller read them.
pub(crate) fn resolve_for_render<'a>(
    doc: &mut Document<'a>,
    opts: &RenderOptions,
    arena: &'a Arena,
    sources: &'a HashMap<String, String>,
) -> Option<super::files::Files<'a>> {
    let files = crate::resolve_tree_of(doc, opts, arena, sources);
    clear_internal_positions(doc);
    files
}

fn clear_node_position(node: &mut Node<'_>) -> bool {
    if let Some(slot) = node.pos_slot()
        && slot
            .as_ref()
            .is_some_and(|pos| pos.start_line == INTERNAL_LINE)
    {
        *slot = None;
    }
    true
}

/// Whether this thread holds the state of a fragment render.
pub(crate) fn in_scope() -> bool {
    FRAGMENT.get() || profiled().is_some()
}

/// The facts in scope.
pub(crate) fn current() -> Option<Rc<Facts>> {
    FACTS.with(|cell| cell.borrow().clone())
}

/// The caption marks and display equations `caption_numbers` numbers, with their identities.
fn numbered<'r, 'a>(
    order: &Order<'r, 'a>,
    opts: &RenderOptions,
) -> Vec<(&'r Node<'a>, Vec<Identity>)> {
    // Identical content in a tree without positions still differs by the id of its block.
    let mut block_id = None;
    order
        .visits
        .iter()
        .filter_map(|v| {
            if matches!(
                v.node,
                Node::Paragraph(_) | Node::CodeBlock(_) | Node::Table(_) | Node::Heading(_)
            ) || crate::reader::is_block(v.node.type_name())
            {
                block_id = v.node.attrs().and_then(|a| a.id);
            }
            numbered_node(v, opts).map(|(node, content)| (node, content, block_id))
        })
        .map(|(node, mut content, id)| {
            if let Some(id) = id {
                content.push('\0');
                content.push_str(id);
            }
            let span = node
                .pos()
                .map(|pos| Identity::Span(pos.start_offset, pos.end_offset));
            let identities = span
                .into_iter()
                .chain([Identity::Content(content)])
                .collect();
            (node, identities)
        })
        .collect()
}

fn numbered_node<'r, 'a>(
    v: &Visit<'r, 'a>,
    opts: &RenderOptions,
) -> Option<(&'r Node<'a>, String)> {
    if let Some((mark, label)) = caption_mark(v, opts) {
        let mut content = format!("caption\0{label}");
        if let Some(Node::Caption(caption)) = caption_of(v.node) {
            for block in caption.children.iter() {
                if let Node::Paragraph(p) = block {
                    content.push('\0');
                    // The mark is left out: a supplied tree may carry its earlier number.
                    for inline in p
                        .children
                        .iter()
                        .filter(|n| !matches!(n, Node::CaptionNumber(_)))
                    {
                        content.push_str(&plain::text_of(std::slice::from_ref(inline)));
                    }
                }
            }
        }
        return Some((mark, content));
    }
    match v.node {
        Node::Math(m) if m.display && !v.in_marked_figure => m
            .number_prefix
            .map(|prefix| (v.node, format!("math\0{prefix}\0{}", m.value))),
        _ => None,
    }
}

/// The numbers of the scoped whole tree replace the fragment's own.
pub(super) fn renumber<'a>(
    order: &Order<'_, 'a>,
    opts: &RenderOptions,
    res: &mut AddrMap<usize, Res<'a>>,
) {
    let Some(facts) = current() else { return };
    for (node, identities) in numbered(order, opts) {
        // The span decides; its content only where no span names one number (included files share offsets).
        let number = identities
            .iter()
            .map(|identity| facts.numbers.get(identity))
            .find(|number| !matches!(number, Some(None)))
            .flatten()
            .copied()
            .flatten();
        if let Some(n) = number {
            res.insert(addr(node), Res::Number(n));
        }
    }
}
