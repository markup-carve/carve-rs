//! C2-N-096 and C2-B-236: the snippet rules, which read the authored tree.

use super::{LintOptions, active};
use crate::diagnostic::Diagnostic;
use crate::source::Source;
use crate::view::V;
use std::collections::{HashMap, HashSet};

/// The names every authored use names, those inside definitions included (C2-N-096).
fn used_names<'a>(v: V<'a>, out: &mut HashSet<&'a str>) {
    if let Some(arr) = v.as_array() {
        for at in 0..arr.len() {
            if let Some(item) = arr.get(at) {
                used_names(item, out);
            }
        }
        return;
    }
    if v.get("type").and_then(V::as_str) == Some("snippet_use") {
        if let Some(name) = v.get("name").and_then(V::as_str) {
            out.insert(name);
        }
        return;
    }
    v.each(&mut |key, x| {
        if key != "pos" && x.is_container() {
            used_names(x, out);
        }
    });
}

fn start_of(node: V<'_>) -> Option<(usize, u64)> {
    let pos = node.get("pos")?;
    let start = usize::try_from(pos.get("startOffset")?.as_u64()?).ok()?;
    Some((start, pos.get("startColumn")?.as_u64()?))
}

/// Whether an attribute line among `lines` holds an id.
fn lines_hold_id(lines: &str) -> bool {
    lines.split('\n').any(|line| {
        let line = line.strip_suffix('\r').unwrap_or(line);
        line.starts_with('{')
            && crate::attr::parse_glued(line, 0).is_some_and(|(b, end)| {
                !b.empty
                    && line.get(end..).is_some_and(crate::chars::is_blank_line)
                    && crate::snippet::holds_id(&b)
            })
    })
}

/// C2-B-236: the end of the marker at `start`, the first line of a paragraph
/// that begins at `block`, when an id in the marker or in the attribute lines
/// between made it text.
fn id_marker(source: &str, block: usize, start: usize) -> Option<usize> {
    let rest = source.get(start..)?;
    let line = rest
        .split_once('\n')
        .map_or(rest, |(line, _)| line.strip_suffix('\r').unwrap_or(line));
    if !line.starts_with("{$") {
        return None;
    }
    let m = crate::snippet::marker(line)?;
    let value = line.get(m.end..)?;
    let id = m.has_id || source.get(block..start).is_some_and(lines_hold_id);
    (id && value.starts_with(' ') && !crate::chars::is_blank_line(value)).then_some(start + m.end)
}

struct Scan<'s, 'v> {
    positions: &'s Source<'s>,
    used: HashSet<&'v str>,
    seen: HashSet<&'v str>,
    unused: bool,
    ids: bool,
    heading_ids: bool,
}

impl<'v> Scan<'_, 'v> {
    fn child(&mut self, source: &str, child: V<'v>, index: usize, out: &mut Vec<Diagnostic>) {
        let Some((start, column)) = start_of(child) else {
            return;
        };
        match child.get("type").and_then(V::as_str) {
            Some("snippet_definition") if self.unused => {
                let name = child.get("name").and_then(V::as_str).unwrap_or("");
                if !self.seen.insert(name) || self.used.contains(name) {
                    return;
                }
                let pos = self.positions.pos(start + 1, start + 2 + name.len());
                let mut d =
                    Diagnostic::nth("unused-snippet", 0, &[("name", name)], None, Some(pos));
                d.path = Some(format!("/children/{index}"));
                out.push(d);
            }
            Some("paragraph") if self.ids && column == 1 => {
                // C2-A-148: the paragraph starts at the attribute lines it took; its text starts at the marker.
                let first = child
                    .get("children")
                    .and_then(V::as_array)
                    .and_then(|c| c.get(0))
                    .and_then(start_of);
                let Some((text, 1)) = first else { return };
                let Some(end) = id_marker(source, start, text) else {
                    return;
                };
                let pos = self.positions.pos(text, end);
                let mut d = Diagnostic::nth("snippet-definition-id", 0, &[], None, Some(pos));
                d.path = Some(format!("/children/{index}"));
                out.push(d);
            }
            _ => {}
        }
    }
}

fn silent(node: V<'_>) -> bool {
    matches!(
        node.get("type").and_then(V::as_str),
        Some(
            "footnote_ref"
                | "inline_footnote"
                | "xref"
                | "symbol"
                | "raw_inline"
                | "critic_comment"
                | "comment"
                | "citation_group"
        )
    ) || (node.get("type").and_then(V::as_str) == Some("inline_extension")
        && matches!(
            node.get("name").and_then(V::as_str),
            Some("index" | "carve.indexTerm")
        ))
}

pub(super) fn first_use(node: V<'_>) -> Option<(usize, usize, &str)> {
    fn visit<'a>(node: V<'a>, found: &mut Option<(usize, usize, &'a str)>) {
        if silent(node) {
            return;
        }
        if node.get("type").and_then(V::as_str) == Some("snippet_use")
            && let (Some((start, end)), Some(name)) =
                (node.offsets(), node.get("name").and_then(V::as_str))
            && found.is_none_or(|(old, _, _)| start < old)
        {
            *found = Some((start, end, name));
        }
        if node.get("type").and_then(V::as_str) == Some("ruby")
            && let Some(pairs) = node.get("pairs").and_then(V::as_array)
        {
            for pair in pairs {
                for slot in ["base", "annotation"] {
                    if let Some(children) = pair.get(slot).and_then(V::as_array) {
                        for child in children {
                            visit(child, found);
                        }
                    }
                }
            }
        } else if let Some((_, children)) = super::data_model::authored_inlines(node) {
            for child in children {
                visit(child, found);
            }
        }
    }
    let mut found = None;
    if let Some(children) = node.get("children").and_then(V::as_array) {
        for child in children {
            visit(child, &mut found);
        }
    }
    found
}

/// The headings without an authored id, each at its authored place. A lowered
/// copy in a fallback has the range of its heading and can lose the extension
/// names C2-N-097 leaves out of the id.
#[derive(Default)]
struct Headings<'v> {
    found: Vec<(usize, String, V<'v>)>,
    at: HashMap<(usize, usize), usize>,
}

impl<'v> Headings<'v> {
    fn collect(&mut self, node: V<'v>, path: &str, copies: usize) {
        if node.get("type").and_then(V::as_str) == Some("heading") {
            self.record(node, path, copies);
        }
        crate::write::node::for_each_slot(node, true, &mut |slot, step, single| {
            let copies = copies + usize::from(step == "fallback");
            for (index, child) in slot.into_iter().enumerate() {
                let path = if single {
                    format!("{path}/{step}")
                } else {
                    format!("{path}/{step}/{index}")
                };
                self.collect(child, &path, copies);
            }
        });
    }

    fn record(&mut self, node: V<'v>, path: &str, copies: usize) {
        let known = node.offsets().map(|range| {
            let next = self.found.len();
            *self.at.entry(range).or_insert(next)
        });
        match known.and_then(|at| self.found.get_mut(at)) {
            Some(held) if copies < held.0 => *held = (copies, path.to_string(), node),
            Some(_) => {}
            None => self.found.push((copies, path.to_string(), node)),
        }
    }

    fn report(self, positions: &Source<'_>, out: &mut Vec<Diagnostic>) {
        for (_, path, node) in self.found {
            let id = node.get("attrs").and_then(|a| a.get("id"));
            if id.and_then(V::as_str).is_some() {
                continue;
            }
            let Some((start, end, name)) = first_use(node) else {
                continue;
            };
            let mut d = Diagnostic::nth(
                "snippet-in-heading-id",
                0,
                &[("name", name)],
                None,
                Some(positions.pos(start, end)),
            );
            d.path = Some(path);
            out.push(d);
        }
    }
}

/// `authored` is the tree before extension claims: a claim that flattens its
/// content drops the snippet uses in it.
pub(super) fn scan<'s, 'v>(
    source: &'s str,
    positions: &'s Source<'s>,
    (tree, authored): (V<'v>, V<'v>),
    opts: &LintOptions,
    out: &mut Vec<Diagnostic>,
) {
    if !source.contains("{{") && !source.contains("{$") {
        return;
    }
    let unused = active("unused-snippet", opts);
    let ids = active("snippet-definition-id", opts);
    let heading_ids = active("snippet-in-heading-id", opts)
        && opts.heading_ids != crate::options::HeadingIds::Off;
    let Some(children) = tree.get("children").and_then(V::as_array) else {
        return;
    };
    let mut scan = Scan {
        positions,
        used: HashSet::new(),
        seen: HashSet::new(),
        unused,
        ids,
        heading_ids,
    };
    if unused {
        used_names(authored, &mut scan.used);
    }
    for index in 0..children.len() {
        if let Some(child) = children.get(index) {
            scan.child(source, child, index, out);
        }
    }
    if scan.heading_ids {
        let mut headings = Headings::default();
        headings.collect(tree, "", 0);
        headings.report(scan.positions, out);
    }
}
