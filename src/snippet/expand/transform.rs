//! Side tables carried across document transforms.

use super::{
    AddrMap, Arena, Budget, Carrier, Finding, Guard, Node, SlotMut, TRANSFORMING, Value, ast,
    copy_scope, included_side, install, owned, registry_walk, spelled, with_side,
};

/// What one node carries in the side tables, kept across a document transform.
#[derive(Debug, Clone)]
struct Carried {
    carrier: Option<Carrier>,
    mark: Option<usize>,
    /// The include of the copy's definition by its place among the includes, 0 for the top.
    scope: Option<usize>,
}

/// The side tables of an expanded view as tree JSON, to find again in the view a
/// document transform returns: its nodes have new addresses there (C2-H-215, C2-N-092).
#[derive(Debug, Default, Clone)]
pub(crate) struct Kept {
    /// Each carrying node: its place, its JSON and what it carries.
    nodes: Vec<(Vec<usize>, Value, Carried)>,
    budget: Option<Budget>,
}

/// Visits every node in document order with its place: the index of each node
/// on the way down among the nodes its parent's slots hold.
fn each_node<'a>(nodes: &[Node<'a>], f: &mut dyn FnMut(&Node<'a>, &[usize])) {
    fn walk<'a>(nodes: &[Node<'a>], at: &mut Vec<usize>, f: &mut dyn FnMut(&Node<'a>, &[usize])) {
        for (i, n) in nodes.iter().enumerate() {
            at.push(i);
            f(n, at);
            if let Node::Include(inc) = n {
                walk(inc.children.as_deref().unwrap_or(&[]), at, f);
            } else {
                let kids: Vec<&Node<'a>> = crate::resolve::order::slots(n).collect();
                for (k, c) in kids.into_iter().enumerate() {
                    at.push(k);
                    f(c, at);
                    walk_below(c, at, f);
                    at.pop();
                }
            }
            at.pop();
        }
    }
    fn walk_below<'a>(n: &Node<'a>, at: &mut Vec<usize>, f: &mut dyn FnMut(&Node<'a>, &[usize])) {
        if let Node::Include(inc) = n {
            walk(inc.children.as_deref().unwrap_or(&[]), at, f);
            return;
        }
        let kids: Vec<&Node<'a>> = crate::resolve::order::slots(n).collect();
        for (k, c) in kids.into_iter().enumerate() {
            at.push(k);
            f(c, at);
            walk_below(c, at, f);
            at.pop();
        }
    }
    walk(nodes, &mut Vec::new(), f);
}

/// The side tables of the running render, keyed by the JSON of each node.
pub(crate) fn keep(nodes: &[Node<'_>]) -> Kept {
    with_side(|side| {
        let Some(side) = side else {
            return Kept::default();
        };
        let mut includes = std::collections::HashMap::new();
        each_node(nodes, &mut |n, _| {
            if matches!(n, Node::Include(_)) {
                let at = includes.len() + 1;
                includes.insert(n.payload_addr(), at);
            }
        });
        let mut kept = Kept {
            nodes: Vec::new(),
            budget: side.budget,
        };
        each_node(nodes, &mut |n, place| {
            let at = n.payload_addr();
            let carried = Carried {
                carrier: side.carriers.get(&at).cloned(),
                mark: side.marks.get(&at).copied(),
                scope: side.scope.get(&at).map(|i| {
                    if *i == 0 {
                        0
                    } else {
                        includes.get(i).copied().unwrap_or(0)
                    }
                }),
            };
            if (carried.carrier.is_some() || carried.mark.is_some() || carried.scope.is_some())
                && let Ok(v) = serde_json::to_value(n)
            {
                kept.nodes.push((place.to_vec(), v, carried));
            }
        });
        kept
    })
}

/// Finds the kept nodes again in `nodes`, in document order, and makes their
/// side tables those of the render until the guard drops.
pub(crate) fn restore(nodes: &[Node<'_>], kept: Kept) -> Option<Guard> {
    let mut side = included_side(nodes).unwrap_or_default();
    side.budget = kept.budget;
    let mut includes = Vec::new();
    each_node(nodes, &mut |n, _| {
        if matches!(n, Node::Include(_)) {
            includes.push(n.payload_addr());
        }
    });
    let mut found: Vec<Seen> = Vec::new();
    each_node(nodes, &mut |n, place| {
        if let Ok(v) = serde_json::to_value(n) {
            found.push((n.payload_addr(), place.to_vec(), v));
        }
    });
    let target = match_kept(&kept.nodes, &found);
    for ((_, _, carried), at) in kept.nodes.into_iter().zip(target) {
        let Some(&(addr, _, _)) = at.and_then(|at| found.get(at)) else {
            continue;
        };
        if let Some(c) = carried.carrier {
            side.carriers.insert(addr, c);
        }
        if let Some(m) = carried.mark {
            side.marks.insert(addr, m);
        }
        if let Some(i) = carried.scope {
            let include = if i == 0 {
                0
            } else {
                includes.get(i - 1).copied().unwrap_or(0)
            };
            side.scope.insert(addr, include);
        }
    }
    install(Some(side))
}

/// Runs the document transforms of a view with its side tables in reach of [`copy_files`].
pub(crate) fn transforming<T>(kept: &mut Kept, run: impl FnOnce() -> T) -> T {
    let outer = TRANSFORMING.replace(std::mem::take(kept));
    let out = run();
    *kept = TRANSFORMING.replace(outer);
    out
}

/// Whether the view the running document transforms read holds a snippet copy.
pub(crate) fn has_copies() -> bool {
    TRANSFORMING.with_borrow(|kept| kept.nodes.iter().any(|(_, _, c)| c.scope.is_some()))
}

/// C2-N-092: the file of each snippet copy in a view the document transforms
/// read, by the place of the copy in a pre-order walk. The includes count from 1.
pub(crate) fn copy_files(view: &owned::Document) -> std::collections::HashMap<usize, usize> {
    let mut kept = TRANSFORMING.with_borrow(Clone::clone);
    kept.nodes.retain(|(_, _, carried)| carried.scope.is_some());
    let arena = Arena::new();
    let doc = view.in_arena(&arena);
    let _guard = restore(doc.children, kept);
    let mut places = Places::default();
    for n in &*doc.children {
        places.walk(n);
    }
    let Places {
        copies, includes, ..
    } = places;
    copies
        .into_iter()
        .map(|(place, include)| (place, includes.get(&include).copied().unwrap_or(0)))
        .collect()
}

/// The places of the copies and the numbers of the includes in a pre-order walk.
#[derive(Default)]
struct Places {
    next: usize,
    copies: Vec<(usize, usize)>,
    includes: AddrMap<usize, usize>,
}

impl Places {
    fn walk(&mut self, n: &Node<'_>) {
        if let Some(include) = copy_scope(n) {
            self.copies.push((self.next, include));
        }
        self.next += 1;
        match n {
            Node::Include(_) => {
                let number = self.includes.len() + 1;
                self.includes.insert(n.payload_addr(), number);
                n.for_each_child(&mut |c| self.walk(c));
            }
            Node::BlockExtension(e) => e.children.iter().for_each(|c| self.walk(c)),
            Node::InlineExtension(e) => e.children.iter().for_each(|c| self.walk(c)),
            _ => n.for_each_child(&mut |c| self.walk(c)),
        }
    }
}

/// A node of the view a transform returned: its address, place and JSON.
type Seen = (usize, Vec<usize>, Value);

fn exact(place: &[usize], value: &Value, p: &[usize], v: &Value) -> bool {
    p == place && v == value
}

fn moved(_: &[usize], value: &Value, _: &[usize], v: &Value) -> bool {
    v == value
}

fn changed(place: &[usize], value: &Value, p: &[usize], v: &Value) -> bool {
    p == place && v.get("type") == value.get("type")
}

/// Each kept node takes, in three passes over the nodes no earlier pass took: an equal
/// node at its place; an equal node anywhere (a transform moved it); a node of its type
/// at its place (a transform changed it).
fn match_kept<C>(kept: &[(Vec<usize>, Value, C)], found: &[Seen]) -> Vec<Option<usize>> {
    let mut taken = vec![false; found.len()];
    let mut target: Vec<Option<usize>> = vec![None; kept.len()];
    for pass in [exact, moved, changed] {
        for ((place, value, _), slot) in kept.iter().zip(target.iter_mut()) {
            if slot.is_some() {
                continue;
            }
            let (p, v): (&[usize], &Value) = (place, value);
            let hit = found
                .iter()
                .zip(taken.iter())
                .position(|((_, fp, fv), t)| !t && pass(p, v, fp, fv));
            if let Some(at) = hit {
                if let Some(t) = taken.get_mut(at) {
                    *t = true;
                }
                *slot = Some(at);
            }
        }
    }
    target
}

/// What tells a definition a document transform kept from one it added: its
/// position, or for a definition without one its JSON (C2-N-095).
fn definition_key(d: &ast::SnippetDefinition<'_>) -> String {
    match d.pos {
        Some(p) => format!("{}:{}:{}", p.start_line, p.start_offset, p.end_offset),
        None => serde_json::to_string(d).unwrap_or_default(),
    }
}

/// The keys of the definitions a document transform receives.
pub(crate) fn definition_marks(nodes: &[Node<'_>]) -> std::collections::HashSet<String> {
    let mut out = std::collections::HashSet::new();
    registry_walk(nodes, 0, None, &mut |d, _, _| {
        out.insert(definition_key(d));
    });
    out
}

/// C2-N-095: in a view a document transform returned, a snippet use is
/// written as its source text and a definition the transform added enters no
/// registry; each reports `snippet-unexpanded-transform`.
pub(crate) fn refuse_transformed<'a>(
    doc: &mut ast::Document<'a>,
    arena: &'a Arena,
    authored: &std::collections::HashSet<String>,
) -> Vec<Finding> {
    let mut found = Vec::new();
    refuse_list(doc.children, arena, authored, true, &mut found);
    found
}

fn refuse_list<'a>(
    list: &mut [Node<'a>],
    arena: &'a Arena,
    authored: &std::collections::HashSet<String>,
    top: bool,
    found: &mut Vec<Finding>,
) {
    for n in list.iter_mut() {
        refuse_node(n, arena, authored, top, found);
    }
}

fn refuse_node<'a>(
    n: &mut Node<'a>,
    arena: &'a Arena,
    authored: &std::collections::HashSet<String>,
    top: bool,
    found: &mut Vec<Finding>,
) {
    let finding = |addr| Finding {
        code: "snippet-unexpanded-transform",
        name: String::new(),
        pos: None,
        file: None,
        addr,
        limit: None,
    };
    match n {
        Node::SnippetUse(u) => {
            let out = spelled(arena, u.name, u.mode == ast::SnippetUseMode::Block, u.pos);
            found.push(finding(out.payload_addr()));
            *n = out;
        }
        Node::SnippetDefinition(d) => {
            let kept = authored.contains(&definition_key(d));
            if !top || !kept {
                found.push(finding(n.payload_addr()));
            }
        }
        Node::Include(i) => {
            if let Some(children) = &mut i.children {
                refuse_list(children, arena, authored, true, found);
            }
        }
        _ => n.for_each_slot_mut(&mut |slot| match slot {
            SlotMut::List(l) => refuse_list(l, arena, authored, false, found),
            SlotMut::One(c) => refuse_node(c, arena, authored, false, found),
            SlotMut::Json(..) => {}
        }),
    }
}
