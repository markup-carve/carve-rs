//! C2-N-073/074: resolve only the child copy, but report refusals on the
//! positioned use in the including file. Never put parent positions on a child.
use super::{AddrMap, Node, Pass, Pos, SlotMut, TreeKind, ast};
use crate::api::JsonPayload;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Mirrors<'a> {
    placements: AddrMap<usize, Vec<Node<'a>>>,
    parents: AddrMap<usize, usize>,
    fields: HashMap<(usize, &'static str), (JsonPayload, JsonPayload)>,
}

pub(super) struct Source {
    pub(super) addr: usize,
    pub(super) pos: Option<Pos>,
    pub(super) file: Option<String>,
}

impl Pass<'_, '_> {
    pub(super) fn match_caption(&mut self, original: &Node<'_>, children: &[Node<'_>]) {
        let copy = children.first().and_then(crate::resolve::order::caption_of);
        if let Some(copy) = copy {
            self.match_uses(original, copy);
        }
    }

    fn match_uses(&mut self, original: &Node<'_>, copy: &Node<'_>) {
        if let (Node::SnippetUse(authored), Node::SnippetUse(child)) = (original, copy) {
            if authored.name == child.name {
                self.captions.insert(
                    copy.payload_addr(),
                    Source {
                        addr: original.payload_addr(),
                        pos: authored.pos,
                        file: self.file.clone(),
                    },
                );
            }
            return;
        }
        if self.settings.origins && original.type_name() == copy.type_name() {
            self.mirrors
                .parents
                .insert(copy.payload_addr(), original.payload_addr());
        }
        let mut sources = Vec::new();
        original.for_each_child(&mut |node| sources.push(node));
        let mut sources = sources.into_iter();
        copy.for_each_child(&mut |node| {
            if let Some(source) = sources.next() {
                self.match_uses(source, node);
            }
        });
    }
}

impl<'a> Pass<'a, '_> {
    /// Reuse a completed placement in the fallback. The ordinary list walker
    /// keeps authored indices and expands unmatched uses in supplied views.
    pub(super) fn place_use(&mut self, u: &mut ast::SnippetUse<'a>) -> Vec<Node<'a>> {
        let addr = std::ptr::from_ref(u).addr();
        if let Some(placed) = self.mirrors.placements.remove(&addr) {
            self.placed = None;
            return placed;
        }
        let start = self.findings.len();
        let admitted = self.admitted;
        let nodes = self.expand_use(u);
        if self.settings.tree != TreeKind::OwnedView {
            return nodes;
        }
        let Some(source) = self.captions.remove(&addr) else {
            return nodes;
        };
        let mut fallback = Vec::with_capacity(nodes.len());
        for node in &nodes {
            let mut copy = node.owned_deep(self.arena).in_arena_deep(self.arena);
            if self.admitted == admitted {
                if let Some(pos) = copy.pos_slot() {
                    *pos = source.pos;
                }
                if let Some(finding) = self.findings.get_mut(start) {
                    finding.addr = copy.payload_addr();
                }
            } else if self.settings.origins {
                self.copy_origins(node, &copy, source.pos);
            }
            fallback.push(copy);
        }
        self.mirrors.placements.insert(source.addr, fallback);
        nodes
    }

    fn copy_origins(&mut self, node: &Node<'_>, copy: &Node<'_>, pos: Option<Pos>) {
        if let Some(mut origin) = self.side.origins.get(&node.payload_addr()).cloned() {
            let mut outer = &mut origin;
            while let Some(ref mut parent) = outer.parent {
                outer = parent;
            }
            outer.use_position = pos.as_ref().map(Pos::owned);
            self.side.origins.insert(copy.payload_addr(), origin);
        }
        let mut children = Vec::new();
        node.for_each_child(&mut |n| children.push(n));
        let mut children = children.into_iter();
        copy.for_each_child(&mut |n| {
            if let Some(child) = children.next() {
                self.copy_origins(child, n, pos);
            }
        });
    }

    pub(super) fn mirror_field(&mut self, addr: usize, slot: SlotMut<'_, 'a>, ty: &str) {
        let SlotMut::Json(field, root) = slot else {
            return;
        };
        let Some(before) = *field else { return };
        if let Some((original, expanded)) = self.mirrors.fields.remove(&(addr, root))
            && original.as_value() == before
        {
            *field = Some(self.arena.json(expanded.into_value()));
            return;
        }
        self.walk_json_field(field, ty, root);
        if let Some(&parent) = self.mirrors.parents.get(&addr)
            && let Some(after) = *field
            && before != after
        {
            self.mirrors.fields.insert(
                (parent, root),
                (
                    JsonPayload::from_value(before.clone()),
                    JsonPayload::from_value(after.clone()),
                ),
            );
        }
    }
}
