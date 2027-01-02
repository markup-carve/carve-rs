//! Puts the children of expanded includes in their place (C2-N-075).

use super::{expand, take};
use crate::Arena;
use crate::ast::{BlockExtension, Document, Node};
use crate::resolve::files::Files;
use crate::resolve::view::{self, Reading};
use crate::snippet::origin::{self, Kept, Origin};

/// What writes the blocks of a list.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Writer {
    Core,
    /// The tabs renderer, which reads the slots of the tabs itself.
    Tabs,
    /// Host code around them, which receives include nodes in the slots of a nested extension.
    Host,
}

/// C2-N-075: an expanded include renders its children in its place, so the rules that read the
/// blocks of a container read them there. `files.flat` takes where the items of each list it built
/// stand in the tree (C2-A-173). A list a renderer reads from a slot keeps its include nodes, whose
/// children the core writes in their place: [`expanded_children`].
pub(crate) fn flatten<'a>(doc: &mut Document<'a>, arena: &'a Arena, files: &mut Files<'a>) {
    let mut walk = Flatten {
        arena,
        kept: Kept::default(),
        placed: crate::hash::AddrSet::default(),
        open: Vec::new(),
    };
    if let Some(new) = flatten_list(doc.children, arena, &mut walk.kept) {
        doc.children = new;
    }
    walk.open.push((&mut *doc.children, Writer::Core));
    while let Some((nodes, writer)) = walk.open.pop() {
        for n in nodes.iter_mut() {
            walk.node(n, writer);
        }
    }
    files.flat = walk.kept;
    files.placed = walk.placed;
}

/// The blocks of an expanded include that stands in a list a renderer handed back.
pub(crate) fn expanded_children<'r, 'a>(n: &'r Node<'a>) -> Option<&'r [Node<'a>]> {
    match n {
        Node::Include(i) => i.children.as_deref(),
        _ => None,
    }
}

/// The list with the children of its expanded includes in their place, `None` where it holds none. Only includes
/// that stand directly in an include recurse, one level for each file of the chain.
fn flatten_list<'a>(
    nodes: &mut [Node<'a>],
    arena: &'a Arena,
    kept: &mut Kept,
) -> Option<&'a mut [Node<'a>]> {
    let mut any = false;
    for n in nodes.iter_mut() {
        if let Node::Include(i) = n
            && let Some(children) = i.children.as_deref_mut()
        {
            any = true;
            if let Some(new) = flatten_list(children, arena, kept) {
                i.children = Some(new);
            }
        }
    }
    if !any {
        return None;
    }
    // A list the snippet expansion built keeps its own origins.
    let before = crate::snippet::expand::with_side(|side| {
        side.and_then(|side| side.kept.get(nodes)).map(|origins| {
            (0..origins.len()).filter_map(|index| origins.get(index)).collect::<Vec<Origin>>()
        })
    });
    let from = origin::key(nodes);
    let mut out = Vec::with_capacity(nodes.len());
    let mut origins = Vec::with_capacity(nodes.len());
    for (index, n) in nodes.iter_mut().enumerate() {
        let own = before
            .as_ref()
            .and_then(|b| b.get(index).copied())
            .unwrap_or(Origin::Authored(index));
        match n {
            Node::Include(i) if i.children.is_some() => {
                let kids = i.children.take().unwrap_or_default();
                let list = origin::key(kids);
                origins.extend((0..kids.len()).map(|k| Origin::Included {
                    from,
                    at: index,
                    list,
                    k,
                }));
                out.extend(kids.iter_mut().map(|k| take(k, arena)));
            }
            _ => {
                out.push(take(n, arena));
                origins.push(own);
            }
        }
    }
    let new = arena.nodes(&mut out);
    kept.set(new, origins);
    Some(new)
}

/// The lists of blocks wait in `open`: a chain of includes nests past the depth of one file, and
/// the host sizes the stack on WASM.
struct Flatten<'r, 'a> {
    arena: &'a Arena,
    kept: Kept,
    /// The extensions whose slots the core writes where they stand.
    placed: crate::hash::AddrSet<usize>,
    open: Vec<(&'r mut [Node<'a>], Writer)>,
}

impl<'r, 'a> Flatten<'r, 'a> {
    /// Flattens the lists of a node.
    fn node(&mut self, n: &'r mut Node<'a>, writer: Writer) {
        // Only the tabs themselves are read by their renderer.
        let inner = if writer == Writer::Host { writer } else { Writer::Core };
        if matches!(n, Node::List(_) | Node::DefinitionList(_)) {
            self.open.extend(n.children_mut().map(|nodes| (nodes, inner)));
            return;
        }
        if !expand::holds_blocks(n) {
            return;
        }
        let addr = crate::resolve::order::addr(n);
        if let Node::BlockExtension(ext) = n {
            self.extension(ext, addr, writer);
            return;
        }
        let new = n.children_mut().and_then(|c| flatten_list(c, self.arena, &mut self.kept));
        if let Some(new) = new {
            n.set_children(new);
        }
        self.open.extend(n.children_mut().map(|nodes| (nodes, inner)));
    }

    /// The fallback is flattened too, as a renderer can fail.
    fn extension(&mut self, ext: &'r mut BlockExtension<'a>, addr: usize, writer: Writer) {
        let reading = match writer {
            Writer::Core => view::reading(ext),
            Writer::Tabs if ext.name == "carve.tab" => Reading::Lists,
            Writer::Tabs => Reading::Fallback,
            Writer::Host => Reading::Node,
        };
        for list in [&mut ext.fallback, &mut ext.children] {
            if let Some(new) = flatten_list(list, self.arena, &mut self.kept) {
                *list = new;
            }
        }
        let inner = if reading == Reading::Node { Writer::Host } else { Writer::Core };
        self.open.push((&mut *ext.children, inner));
        self.open.push((&mut *ext.fallback, inner));
        if matches!(reading, Reading::Node | Reading::Fallback) {
            return;
        }
        self.placed.insert(addr);
        for slot in ext.slots.iter_mut().flat_map(|slots| slots.iter_mut()) {
            match reading {
                Reading::Rows if slot.name == "rows" => self.rows(slot.nodes),
                Reading::Tabs => self.slot(slot.nodes, Writer::Tabs),
                _ => self.slot(slot.nodes, Writer::Core),
            }
        }
    }

    /// A list that a renderer reads: its include nodes stay, and only what they hold is flattened.
    fn slot(&mut self, nodes: &'r mut [Node<'a>], writer: Writer) {
        for n in nodes {
            if let Node::Include(i) = n {
                if let Some(children) = &mut i.children {
                    if let Some(new) = flatten_list(children, self.arena, &mut self.kept) {
                        *children = new;
                    }
                    self.open.push((&mut **children, Writer::Core));
                }
            } else {
                self.open.push((std::slice::from_mut(n), writer));
            }
        }
    }

    /// The list of a list table, whose renderer reads the rows, the cells and the blocks of a cell.
    fn rows(&mut self, nodes: &'r mut [Node<'a>]) {
        let lists = |nodes: &'r mut [Node<'a>]| {
            nodes.iter_mut().filter(|n| matches!(n, Node::List(_))).filter_map(Node::children_mut)
        };
        let items = |list: &'r mut [Node<'a>]| list.iter_mut().filter_map(Node::children_mut);
        for row in lists(nodes).flat_map(items) {
            for cell in lists(row).flat_map(items) {
                self.slot(cell, Writer::Core);
            }
        }
    }
}
