//! Editor line ends (C2-B-010), before a mark can part the CR from the LF.
use super::Mapping;
use super::kit::{self, carve_of, nodes, text, type_of, typed};
use super::legacy::Spelled;
use super::to_tree::{Node, Saver};
use super::to_tree_helpers::{Leaf, content, mark_key};

struct Endings<'a> {
    mapping: &'a Mapping,
    loading: bool,
}

impl Endings<'_> {
    fn visit(&self, node: &mut Node) {
        let host = self.mapping.node(text(node, "type").unwrap_or_default());
        let mut meta = carve_of(node);
        let literal = kit::flag(&meta, "$literalCr") == Some(true);
        let mut found = !literal && host.is_none() && self.attributes(node);
        let prose = text(node, "type") == Some("paragraph") && !meta.contains_key("$type");
        if let Some(children) = node.get_mut("content").and_then(|v| v.as_array_mut()) {
            let siblings = children.iter_mut().filter_map(|v| v.as_object_mut());
            found |= self.children(siblings, literal, prose);
        }
        if self.loading && found && host.is_none_or(super::MappingEntry::carve) {
            meta.insert("$literalCr".into(), true.into());
            let mut attrs = kit::attrs_of(node);
            attrs.insert("carve".into(), meta.into());
            node.insert("attrs".into(), attrs.into());
        }
    }

    fn children<'a>(
        &self,
        siblings: impl DoubleEndedIterator<Item = &'a mut Node>,
        literal: bool,
        prose: bool,
    ) -> bool {
        let mut found = false;
        let mut next_lf = false;
        for node in siblings.rev() {
            if text(node, "type") != Some("text") {
                self.visit(node);
                next_lf = false;
                continue;
            }
            let value = text(node, "text").unwrap_or_default();
            let split = next_lf && value.ends_with('\r');
            // Test the original sibling before its own CRLF becomes LF.
            next_lf = value.starts_with('\n');
            if !(split || value.contains("\r\n"))
                || (literal && (!prose || is_literal(node, false)))
            {
                continue;
            }
            found = true;
            if !self.loading {
                let value = if split {
                    value.strip_suffix('\r').unwrap_or(value)
                } else {
                    value
                };
                let normalized = value.replace("\r\n", "\n");
                node.insert("text".into(), normalized.into());
            }
        }
        found
    }

    fn attributes(&self, node: &mut Node) -> bool {
        let Some(attrs) = node.get_mut("attrs").and_then(|v| v.as_object_mut()) else {
            return false;
        };
        let mut found = false;
        for (key, value) in attrs {
            if matches!(key.as_str(), "src" | "href") {
                continue;
            }
            if let Some(s) = value.as_str().filter(|s| s.contains("\r\n")) {
                found = true;
                if !self.loading {
                    *value = s.replace("\r\n", "\n").into();
                }
            }
        }
        found
    }
}

/// A pair left after parsing contains a literal CR. Only its immediate owner
/// should protect it, including when a host cannot carry metadata itself.
pub(super) fn note(blocks: &mut [Node], mapping: &Mapping) {
    let endings = Endings {
        mapping,
        loading: true,
    };
    for block in blocks {
        endings.visit(block);
    }
}

pub(super) fn blocks(doc: &Node, mapping: &Mapping) -> Vec<Node> {
    let mut blocks = content(doc);
    let endings = Endings {
        mapping,
        loading: false,
    };
    for block in &mut blocks {
        endings.visit(block);
    }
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
        if let Some(s) = value
            .filter(|s| s.contains('\n') && !is_literal(node, cell) && known_marks(node, mapping))
        {
            let feeds = s.bytes().filter(|&b| b == b'\n').count();
            for (index, part) in s.split('\n').enumerate() {
                if index > 0 && !out.is_empty() {
                    pending = Some((at, marked_piece(node, cell.then_some(" "))));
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
                out.push((at, marked_piece(node, Some(part))));
            }
        } else {
            out.extend(pending.take());
            out.push((at, node.clone()));
        }
    }
    out
}

fn marked_piece(original: &Node, value: Option<&str>) -> Node {
    let mut piece = if let Some(value) = value {
        let mut piece = typed("text");
        piece.insert("text".into(), value.into());
        piece
    } else {
        typed("carveSoftBreak")
    };
    if let Some(marks) = original.get("marks") {
        piece.insert("marks".into(), marks.clone());
    }
    piece
}

fn is_literal(node: &Node, cell: bool) -> bool {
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
