//! Heading shifts of an expanded tree (C2-N-048 to C2-N-051).

use crate::ast::Node;
use crate::diagnostic::{Diagnostic, IncludeSite};
use serde_json::Value;

const MIN_LEVEL: i64 = 1;
const MAX_LEVEL: i64 = 6;

/// The level of the last heading of each open container, innermost last.
struct Walk<'d> {
    levels: Vec<i64>,
    diags: &'d mut Vec<Diagnostic>,
    /// The include sites around the walk and the file each one read (C2-N-087).
    chain: Vec<IncludeSite>,
    files: Vec<String>,
}

/// What is open around the walk, innermost last. A list and not the stack: a chain of includes nests past the depth
/// of one file, and the host sizes the stack on WASM.
enum Open<'r, 'a> {
    /// The nodes still to visit.
    Nodes(std::slice::IterMut<'r, Node<'a>>),
    /// A container with a level of its own.
    Level,
    /// An expanded include, and whether it has a site in the chain.
    Include(bool),
}

/// C2-N-050: include by include in tree order, an include before the includes inside it.
pub(super) fn apply(nodes: &mut [Node<'_>], diags: &mut Vec<Diagnostic>) {
    let mut w = Walk {
        levels: vec![0],
        diags,
        chain: Vec::new(),
        files: Vec::new(),
    };
    let mut open = vec![Open::Nodes(nodes.iter_mut())];
    while let Some(last) = open.last_mut() {
        match last {
            Open::Nodes(rest) => {
                if let Some(n) = rest.next() {
                    node(&mut w, n, &mut open);
                    continue;
                }
            }
            Open::Level => {
                w.levels.pop();
            }
            Open::Include(sited) => {
                w.files.pop();
                if *sited {
                    w.chain.pop();
                }
            }
        }
        open.pop();
    }
}

fn node<'r, 'a>(w: &mut Walk<'_>, n: &'r mut Node<'a>, open: &mut Vec<Open<'r, 'a>>) {
    match n {
        Node::Heading(h) => {
            if let Some(l) = w.levels.last_mut() {
                *l = h.level;
            }
        }
        // C2-N-049: an expanded include is no container.
        Node::Include(i) => {
            let file = i.file;
            let Some(children) = i.children.as_deref_mut() else {
                return;
            };
            let site = i.pos.map(|pos| IncludeSite {
                file: w.files.last().cloned(),
                line: pos.start_line,
                column: pos.start_column,
                start_offset: pos.start(),
                end_offset: pos.end(),
            });
            open.push(Open::Include(site.is_some()));
            w.chain.extend(site);
            w.files.push(file.unwrap_or_default().to_string());
            if let Some(by) = i.options.and_then(|o| o.get("shift")) {
                shift_include(w, children, by, file);
            }
            open.push(Open::Nodes(children.iter_mut()));
        }
        Node::List(_) | Node::DefinitionList(_) => {
            open.extend(n.children_mut().map(|c| Open::Nodes(c.iter_mut())));
        }
        _ if super::expand::holds_blocks(n) || matches!(n, Node::DefinitionDescription(_)) => {
            if let Some(children) = n.children_mut() {
                w.levels.push(0);
                open.push(Open::Level);
                open.push(Open::Nodes(children.iter_mut()));
            }
        }
        _ => {}
    }
}

/// The headings among the children, in tree order.
fn headings<'r, 'a>(nodes: &'r mut [Node<'a>]) -> Vec<&'r mut crate::ast::Heading<'a>> {
    let mut out = Vec::new();
    let mut open = vec![nodes.iter_mut()];
    while let Some(rest) = open.last_mut() {
        match rest.next() {
            Some(Node::Heading(h)) => out.push(&mut **h),
            Some(n) => open.extend(block_children(n).map(|c| c.iter_mut())),
            None => {
                open.pop();
            }
        }
    }
    out
}

fn block_children<'r, 'a>(n: &'r mut Node<'a>) -> Option<&'r mut [Node<'a>]> {
    if matches!(n, Node::Include(_)) || super::expand::holds_blocks(n) {
        n.children_mut()
    } else {
        None
    }
}

/// C2-N-048, C2-N-049: adds the shift to every heading among the children, clamped to levels 1 to 6.
fn shift_include(w: &mut Walk<'_>, children: &mut [Node<'_>], by: &Value, file: Option<&str>) {
    let found = headings(children);
    let Some(lowest) = found.iter().map(|h| h.level).min() else {
        return;
    };
    let by = if by.as_str() == Some("auto") {
        let context = w
            .levels
            .iter()
            .rev()
            .find(|&&l| l > 0)
            .copied()
            .unwrap_or(0);
        context + 1 - lowest
    } else {
        by.as_i64().unwrap_or(0)
    };
    if by == 0 {
        return;
    }
    for h in found {
        let level = h.level.saturating_add(by);
        h.level = level.clamp(MIN_LEVEL, MAX_LEVEL);
        if h.level != level {
            let text = crate::resolve::plain::text_of(h.children);
            let shown = h.level.to_string();
            let mut diag = Diagnostic::new(
                "include-heading-clamp",
                &[("text", text.as_str()), ("level", shown.as_str())],
                file,
                h.pos,
            );
            diag.included_by.clone_from(&w.chain);
            w.diags.push(diag);
        }
    }
}
