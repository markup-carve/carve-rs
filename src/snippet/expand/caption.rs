//! C2-N-073/074: resolve only the child copy, but report refusals on the
//! positioned use in the including file. Never put parent positions on a child.
use super::{Node, Pass, Pos};

pub(super) struct Source {
    pub(super) addr: usize,
    pub(super) pos: Option<Pos>,
    pub(super) file: Option<String>,
}

impl Pass<'_, '_> {
    pub(super) fn match_caption(&mut self, original: &Node<'_>, children: &[Node<'_>]) {
        let copy = match children.first() {
            Some(Node::CodeBlock(code)) => code.caption.as_deref(),
            Some(Node::Table(table)) => table.caption.as_deref(),
            _ => None,
        };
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
    /// A supplied tree may be exposed to a transform that removes the include
    /// children. Preserve its fallback using the already completed expansion.
    pub(super) fn place_use(&mut self, u: &mut super::ast::SnippetUse<'a>) -> Vec<Node<'a>> {
        let start = self.findings.len();
        let nodes = self.expand_use(u);
        if self.settings.parsed || self.captions.is_empty() {
            return nodes;
        }
        let Some(source) = self.captions.get(&std::ptr::from_ref(u).addr()) else {
            return nodes;
        };
        let mut fallback: Vec<_> = nodes
            .iter()
            .map(|n| n.owned_in(self.arena).in_arena(self.arena))
            .collect();
        if let Some(finding) = self.findings.get_mut(start)
            && finding.addr == source.addr
            && let Some(text) = fallback.first_mut()
        {
            finding.addr = text.payload_addr();
            if let Some(pos) = text.pos_slot() {
                *pos = source.pos;
            }
        }
        for (node, copy) in nodes.iter().zip(&fallback) {
            if let Some(mut origin) = self.side.origins.get(&node.payload_addr()).cloned() {
                origin.use_position = source.pos.as_ref().map(Pos::owned);
                self.side.origins.insert(copy.payload_addr(), origin);
            }
        }
        self.fallback.insert(source.addr, fallback);
        nodes
    }

    pub(super) fn restore_caption(&mut self, node: &mut Node<'a>) {
        node.for_each_slot_mut(&mut |slot| match slot {
            super::SlotMut::One(child) => self.restore_caption(child),
            super::SlotMut::List(list) => {
                let mut out = Vec::with_capacity(list.len());
                for child in list.iter_mut() {
                    if let Some(placed) = self.fallback.remove(&child.payload_addr()) {
                        out.extend(placed);
                    } else {
                        self.restore_caption(child);
                        out.push(super::take(self.arena, child));
                    }
                }
                *list = self.arena.fill(out.into_iter());
            }
            super::SlotMut::Json(..) => {}
        });
    }
}
