//! Expand a definition in two bounded walks of its own slots. The first records
//! uses in structural order. The second splices in their completed copies and
//! never descends into them. Only the explicit stack spans multiple definitions.
use super::{Carrier, Entry, Node, Origin, Pass, Pos, Value, ast, owned, wrapper_bytes};
use crate::api::{OriginKind, RenderOrigin};
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Default)]
pub(super) struct Placement<'a> {
    pub(super) nodes: Vec<Node<'a>>,
    pub(super) origins: Option<Vec<Origin>>,
}

struct Frame<'a> {
    nodes: &'a mut [Node<'a>],
    uses: std::vec::IntoIter<(ast::SnippetUse<'a>, bool)>,
    completed: VecDeque<Placement<'a>>,
    carrier: Carrier,
    pos: Option<Pos>,
    attrs: Option<owned::Attrs>,
    single: bool,
    wraps: bool,
    include: usize,
    outer_file: Option<String>,
    origin: Option<RenderOrigin>,
}

impl<'a> Pass<'a, '_> {
    pub(super) fn expand_use(&mut self, u: &mut ast::SnippetUse<'a>) -> Vec<Node<'a>> {
        if let Some(done) = self.ready.pop_front() {
            self.placed = done.origins;
            return done.nodes;
        }
        let mut current = match self.begin(u, None, self.core) {
            Ok(frame) => frame,
            Err(node) => return vec![node],
        };
        let mut parents = Vec::new();
        loop {
            if let Some((mut nested, core)) = current.uses.next() {
                match self.begin(&mut nested, current.origin.as_ref(), core) {
                    Ok(next) => parents.push(std::mem::replace(&mut current, next)),
                    Err(node) => current.completed.push_back(Placement {
                        nodes: vec![node],
                        origins: None,
                    }),
                }
            } else {
                let nodes = self.finish(current);
                let Some(parent) = parents.pop() else {
                    return nodes;
                };
                current = parent;
                current.completed.push_back(Placement {
                    nodes,
                    origins: self.placed.take(),
                });
            }
        }
    }

    fn begin(
        &mut self,
        u: &mut ast::SnippetUse<'a>,
        parent: Option<&RenderOrigin>,
        core: bool,
    ) -> Result<Frame<'a>, Node<'a>> {
        let pos = u.pos.take();
        let block = u.mode == ast::SnippetUseMode::Block;
        let index = self
            .refusal(u.name)
            .map_err(|(code, limit)| self.refuse_at(u, pos, code, limit))?;
        let arena = self.arena;
        let Some(copy) = self.copy_of(index, core) else {
            return Err(self.refuse_at(u, pos, "snippet-unresolved", None));
        };
        let nodes: Vec<_> = copy.nodes.iter().map(|n| n.in_arena_deep(arena)).collect();
        let (count, bytes) = (copy.count, copy.bytes);
        let Some(entry) = self.entries.get(index) else {
            return Err(self.refuse_at(u, pos, "snippet-unresolved", None));
        };
        let (attrs, include, file, def) = (
            entry.attrs.clone(),
            entry.include,
            entry.file.clone(),
            entry.def,
        );
        let (single, wraps) = self.shape(block, attrs.is_some(), &nodes);
        let (count, bytes) = if wraps {
            (count + 1, bytes + wrapper_bytes(block, attrs.as_ref()))
        } else {
            (count, bytes)
        };
        self.admits(count, bytes)
            .map_err(|code| self.refuse_budget(u, pos, code))?;
        self.admitted += 1;
        self.stack.push(index);
        let outer_file = std::mem::replace(&mut self.file, file);
        let mut nodes = self.arena.fill(nodes.into_iter());
        if self.keeps_origins() {
            self.side.kept.set_copy(nodes, def, core);
        }
        self.planning = Some(Vec::new());
        let outer_core = std::mem::replace(&mut self.core, core);
        self.walk_list(&mut nodes);
        self.core = outer_core;
        Ok(Frame {
            nodes,
            uses: self.planning.take().unwrap_or_default().into_iter(),
            completed: VecDeque::new(),
            carrier: Carrier {
                n: self.admitted,
                block,
                name: u.name.to_string(),
                include: include != 0,
            },
            pos,
            attrs,
            single,
            wraps,
            include,
            outer_file,
            origin: self.copy_origin(u.name, pos, parent),
        })
    }

    fn copy_origin(
        &self,
        name: &str,
        pos: Option<Pos>,
        parent: Option<&RenderOrigin>,
    ) -> Option<RenderOrigin> {
        self.settings.origins.then(|| RenderOrigin {
            kind: OriginKind::Snippet,
            name: name.to_string(),
            use_position: pos.as_ref().map(Pos::owned),
            parent: parent.cloned().map(Box::new),
        })
    }

    /// Records a use of the copy being planned, and the marks of its other nodes.
    pub(super) fn plan_node(&mut self, node: &Node<'a>) {
        if let Node::SnippetUse(u) = node {
            if let Some(uses) = &mut self.planning {
                let nested = ast::SnippetUse {
                    name: u.name,
                    mode: u.mode,
                    pos: u.pos,
                    ..Default::default()
                };
                uses.push((nested, self.core));
            }
            return;
        }
        if matches!(
            node,
            Node::FootnoteRef(_)
                | Node::InlineFootnote(_)
                | Node::Link(_)
                | Node::InlineExtension(_)
        ) {
            self.side.marks.insert(node.payload_addr(), self.admitted);
        }
    }

    fn finish(&mut self, mut frame: Frame<'a>) -> Vec<Node<'a>> {
        if !frame.completed.is_empty() {
            self.ready = frame.completed;
            self.walk_list(&mut frame.nodes);
            debug_assert!(self.ready.is_empty());
        }
        self.stack.pop();
        self.file = frame.outer_file;
        let placed = if frame.wraps {
            vec![self.wrapper(
                frame.nodes,
                frame.carrier.block,
                frame.pos,
                frame.attrs.as_ref(),
                frame.carrier,
            )]
        } else {
            self.unwrapped(frame.nodes, frame.single, frame.carrier)
        };
        for node in &placed {
            // C2-N-092: a node an inner copy placed keeps the file of the inner definition.
            self.side
                .scope
                .entry(node.payload_addr())
                .or_insert(frame.include);
        }
        if let Some(origin) = frame.origin {
            for node in &placed {
                self.side
                    .origins
                    .entry(node.payload_addr())
                    .or_insert_with(|| origin.clone());
            }
        }
        placed
    }
}

/// A roundtrip link can carry the copy only if no nested use moves a note outside it.
pub(super) fn json_holds_note<'r>(
    value: &'r Value,
    names: &HashMap<String, usize>,
    entries: &'r [Entry],
) -> bool {
    let mut pending = vec![value];
    let mut seen = HashSet::new();
    while let Some(item) = pending.pop() {
        if let Value::Array(items) = item {
            pending.extend(items.iter().rev());
        } else if let Some(m) = item.as_object() {
            match m.get("type").and_then(Value::as_str) {
                Some("footnote_ref" | "inline_footnote") => return true,
                Some("snippet_use") => {
                    let name = m.get("name").and_then(Value::as_str).unwrap_or("");
                    if let Some(&i) = names.get(name)
                        && seen.insert(i)
                        && let Some(entry) = entries.get(i)
                    {
                        pending.extend(entry.children.iter().rev());
                    }
                }
                _ => pending.extend(m.values().rev()),
            }
        }
    }
    false
}
