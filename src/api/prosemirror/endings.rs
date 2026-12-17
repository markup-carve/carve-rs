//! Editor line ends (C2-B-010), before a mark can part the CR from the LF.
use super::Mapping;
use super::kit::{self, carve_of, nodes, text, type_of, typed};
use super::legacy::Spelled;
use super::to_tree::{Node, Saver};
use super::to_tree_helpers::{Leaf, content, mark_key};

struct Endings<'a> {
    mapping: &'a Mapping,
    loading: bool,
    literal: bool,
}

impl Endings<'_> {
    fn visit(&mut self, siblings: &mut dyn DoubleEndedIterator<Item = &mut Node>) {
        let mut next_lf = false;
        for node in siblings.rev() {
            if node
                .get("attrs")
                .and_then(|a| a.get("carve"))
                .and_then(|v| v.get("$literalCr"))
                .is_some_and(|v| v == true)
            {
                next_lf = false;
                continue;
            }
            let is_text = text(node, "type") == Some("text");
            if let Some(value) = node.get("text").and_then(|v| v.as_str()) {
                let split = is_text && next_lf && value.ends_with('\r');
                let trimmed = if split {
                    value.strip_suffix('\r').unwrap_or(value)
                } else {
                    value
                };
                if split || trimmed.contains("\r\n") {
                    if self.loading {
                        self.literal = true;
                    } else {
                        let normalized = trimmed.replace("\r\n", "\n");
                        node.insert("text".into(), normalized.into());
                    }
                }
            }
            next_lf = is_text && text(node, "text").is_some_and(|s| s.starts_with('\n'));
            self.attributes(node);
            if let Some(children) = node.get_mut("content").and_then(|v| v.as_array_mut()) {
                self.visit(&mut children.iter_mut().filter_map(|v| v.as_object_mut()));
            }
        }
    }

    fn attributes(&mut self, node: &mut Node) {
        if self
            .mapping
            .node(text(node, "type").unwrap_or_default())
            .is_some()
        {
            return;
        }
        let Some(attrs) = node.get_mut("attrs").and_then(|v| v.as_object_mut()) else {
            return;
        };
        for (key, value) in attrs {
            if matches!(key.as_str(), "src" | "href") {
                continue;
            }
            if let Some(s) = value.as_str().filter(|s| s.contains("\r\n")) {
                if self.loading {
                    self.literal = true;
                } else {
                    *value = s.replace("\r\n", "\n").into();
                }
            }
        }
    }
}

/// A pair left in this block after parsing contains a literal CR.
pub(super) fn metadata(block: &mut Node, mapping: &Mapping) -> Node {
    let mut meta = carve_of(block);
    let mut endings = Endings {
        mapping,
        loading: true,
        literal: false,
    };
    endings.visit(&mut std::iter::once(block));
    if endings.literal {
        meta.insert("$literalCr".into(), true.into());
    }
    meta
}

pub(super) fn blocks(doc: &Node, mapping: &Mapping) -> Vec<Node> {
    let mut blocks = content(doc);
    Endings {
        mapping,
        loading: false,
        literal: false,
    }
    .visit(&mut blocks.iter_mut());
    blocks
}

/// Keep the editor index for each piece, including the break carrying the LF's marks.
fn inlines(content: &[Node], cell: bool, mapping: &Mapping) -> Vec<(usize, Node)> {
    let mut out = Vec::with_capacity(content.len());
    let mut pending = None;
    for (at, node) in content.iter().enumerate() {
        let value = text(node, "text").filter(|_| text(node, "type") == Some("text"));
        if value == Some("") && known_marks(node, mapping) {
            continue;
        }
        if let Some(s) = value.filter(|s| s.contains('\n') && !literal(node, cell)) {
            let feeds = s.bytes().filter(|&b| b == b'\n').count();
            for (index, part) in s.split('\n').enumerate() {
                if index > 0 && !out.is_empty() {
                    let mut br = if cell {
                        let mut space = typed("text");
                        space.insert("text".into(), " ".into());
                        space
                    } else {
                        typed("carveSoftBreak")
                    };
                    if let Some(marks) = node.get("marks") {
                        br.insert("marks".into(), marks.clone());
                    }
                    pending = Some((at, br));
                }
                let part = if index > 0 {
                    part.trim_start_matches([' ', '\t'])
                } else {
                    part
                };
                let part = if index < feeds {
                    part.trim_end_matches([' ', '\t'])
                } else {
                    part
                };
                if part.is_empty() {
                    continue;
                }
                out.extend(pending.take());
                let mut piece = typed("text");
                if let Some(marks) = node.get("marks") {
                    piece.insert("marks".into(), marks.clone());
                }
                piece.insert("text".into(), part.into());
                out.push((at, piece));
            }
        } else {
            out.extend(pending.take());
            out.push((at, node.clone()));
        }
    }
    out
}

fn literal(node: &Node, cell: bool) -> bool {
    let marks = nodes(node.get("marks"));
    (cell && marks.is_empty()) || marks.iter().any(|m| text(m, "type") == Some("code"))
}

impl Saver {
    /// Each inline node with its pointer and the marks that wrap it.
    pub(super) fn leaves(&self, content: &[Node], base: &str, offset: usize) -> Vec<Leaf> {
        let mut leaves = Vec::with_capacity(content.len());
        for (at, pm) in inlines(content, self.cell, &self.mapping) {
            let pointer = format!("{base}/content/{}", at + offset);
            if Spelled::is_nameless(&pm) && self.mapping.node(&type_of(&pm)).is_none() {
                continue;
            }
            let mut marks = Vec::new();
            let mut mark_pointers = Vec::new();
            for (index, mark) in kit::nodes(pm.get("marks")).into_iter().enumerate() {
                if type_of(&mark) != "code" {
                    mark_pointers.push(format!("{pointer}/marks/{index}"));
                    marks.push(mark);
                }
            }
            let keys = marks
                .iter()
                .map(|mark| mark_key(mark, &self.mapping))
                .collect();
            leaves.push(Leaf {
                pm,
                pointer,
                marks,
                mark_pointers,
                keys,
            });
        }
        leaves
    }
}

fn known_marks(node: &Node, mapping: &Mapping) -> bool {
    nodes(node.get("marks")).iter().all(|mark| {
        let name = type_of(mark);
        name == "code" || mapping.mark(&name).is_some() || kit::by_name(kit::MARKS, &name).is_some()
    })
}
