//! The whole-document facts a `render_diff` fragment resolves against
//! (C2-H-219): a fragment holds one block of its tree, but its references,
//! cross-references and numbers read the tree it came from, as a render does.

use super::order::{Order, addr};
use super::{Needs, Res, caption_mark, caption_numbers, every_node, heading_ids, lookups};
use crate::Arena;
use crate::ast::{Document, Node};
use crate::hash::AddrMap;
use crate::options::Options;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// A cross-reference target: its id, its text and, under `xrefDisplay`, its caption title.
pub(crate) type TargetText = (String, String, Option<String>);

/// The resolution facts of one whole tree.
#[derive(Default)]
pub(crate) struct Facts {
    targets: HashMap<String, String>,
    heading_ids: Vec<String>,
    heading_by_text: HashMap<String, usize>,
    /// Caption and equation numbers by source span; `None` where one span holds two numbers.
    numbers: HashMap<(u32, u32), Option<i64>>,
    texts: Vec<TargetText>,
}

thread_local! {
    static FACTS: RefCell<Option<Rc<Facts>>> = const { RefCell::new(None) };
}

impl Facts {
    /// The facts of `doc`, an unresolved tree, and the target texts of its resolved render.
    pub(crate) fn of<'a>(doc: &Document<'a>, opts: &Options, arena: &'a Arena) -> Self {
        let mut order = Order::build_collecting(doc, None);
        let all = order.take_found().unwrap_or_else(|| {
            let mut all = Vec::new();
            every_node(&*doc.children, &mut all, 1);
            all
        });
        let mut res = AddrMap::default();
        let (ids, _) = heading_ids(&all, &order, opts.heading_ids, &mut res, arena, &mut Vec::new());
        let owners = caption_numbers(&order, opts, &mut res);
        let needs = Needs {
            headings: true,
            targets: true,
        };
        let (heading_ids, heading_by_text, targets) = lookups(&order, &ids, &owners, needs);
        let mut numbers = HashMap::new();
        for node in numbered(&order, opts) {
            if let (Some(Res::Number(n)), Some(pos)) = (res.get(&addr(node)), node.pos()) {
                numbers
                    .entry((pos.start_offset, pos.end_offset))
                    .and_modify(|seen: &mut Option<i64>| {
                        if *seen != Some(*n) {
                            *seen = None;
                        }
                    })
                    .or_insert(Some(*n));
            }
        }
        Self {
            targets: targets.into_iter().map(|(k, v)| (k, v.to_string())).collect(),
            heading_ids: heading_ids.into_iter().map(str::to_string).collect(),
            heading_by_text,
            numbers,
            texts: Vec::new(),
        }
    }

    pub(crate) fn with_texts(mut self, texts: Vec<TargetText>) -> Self {
        self.texts = texts;
        self
    }

    /// Runs `f` with `facts` standing for the resolution of every tree it resolves.
    pub(crate) fn scope<T>(facts: Option<&Rc<Self>>, f: impl FnOnce() -> T) -> T {
        let Some(facts) = facts else {
            return f();
        };
        let _restore = crate::scoped::replace(&FACTS, Some(Rc::clone(facts)));
        f()
    }
}

fn current() -> Option<Rc<Facts>> {
    FACTS.with(|cell| cell.borrow().clone())
}

/// The caption marks and display equations `caption_numbers` numbers.
fn numbered<'r, 'a>(order: &Order<'r, 'a>, opts: &Options) -> Vec<&'r Node<'a>> {
    order
        .visits
        .iter()
        .filter_map(|v| match caption_mark(v, opts) {
            Some((mark, _)) => Some(mark),
            None => matches!(v.node, Node::Math(m) if m.display && m.number_prefix.is_some() && !v.in_marked_figure)
                .then_some(v.node),
        })
        .collect()
}

/// The numbers of the scoped whole tree replace the fragment's own.
pub(super) fn renumber<'a>(order: &Order<'_, 'a>, opts: &Options, res: &mut AddrMap<usize, Res<'a>>) {
    let Some(facts) = current() else { return };
    for node in numbered(order, opts) {
        if let Some(Some(n)) = node
            .pos()
            .and_then(|pos| facts.numbers.get(&(pos.start_offset, pos.end_offset)))
        {
            res.insert(addr(node), Res::Number(*n));
        }
    }
}

/// The lookups of the scoped whole tree, in place of the fragment's own.
pub(super) fn lookups_of(arena: &Arena) -> Option<super::Lookups<'_>> {
    let facts = current()?;
    Some((
        facts.heading_ids.iter().map(|id| arena.str(id)).collect(),
        facts.heading_by_text.clone(),
        facts
            .targets
            .iter()
            .map(|(key, id)| (key.clone(), arena.str(id)))
            .collect(),
    ))
}

/// Runs `f` with the cross-reference target texts of the scoped whole tree, if any.
pub(crate) fn with_target_texts<T>(f: impl FnOnce(Option<&[TargetText]>) -> T) -> T {
    match current() {
        Some(facts) => f(Some(&facts.texts)),
        None => f(None),
    }
}
