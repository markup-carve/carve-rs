//! C2-W-088, C2-W-125: the repairs of a tree line that opened a block in the bare parse join the bulk candidate.
//! "No placement waits for a later round": the line is written with its proposed line escape and parsed alone.

use super::super::inline::write_inlines;
use super::super::node::{N, children, id, is_break, is_inline_parent, line_inlines, text};
use super::super::state::{Spelling, Writer};
use super::blank_paragraphs::starts_at_lone_cr;
use super::opener_shape::has_opener_shape;
use super::probe::probe_spelling;
use super::probe_chain::add_probe_escape;
use super::{
    Check, Chunk, RepairProcedure, RoundKind, compare::is_leaf_block, compare_inlines, escape_at,
    escape_line_start, pos_field, refs,
};
use crate::ast::NodeKind;
use crate::hash::AddrSet;
use crate::view::{Arr, V};
use crate::write::node::kind;
use std::collections::HashSet;

/// The escape a line that opened a block asks for, and whether it reports its kind.
#[derive(Clone, Copy)]
pub(in crate::write) struct OpenedEscape<'t> {
    node: N<'t>,
    at: usize,
    construct: bool,
}

/// The line at the start of `nodes`, a line of paragraph `owner`, opened the block `opened` in the bare parse, so
/// the comparison does not read its content. The repair rows apply to its nodes as they read behind the line escapes
/// of `proposed` (the line escapes `c` placed where None): the line is written with them and parsed alone. Its
/// constructs are reported only where `opened` holds the line as inline content, as a heading does.
pub(super) fn repair_opened_line<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    nodes: &[N<'t>],
    owner: N<'t>,
    opened: Option<V<'_>>,
    proposed: Option<&Check<'t>>,
) {
    if c.procedure != RepairProcedure::StageB
        || c.round == RoundKind::Repeated
        || kind(owner) != NodeKind::Paragraph
    {
        return;
    }
    let line = nodes
        .get(
            ..nodes
                .iter()
                .position(|n| is_break(Some(*n)))
                .unwrap_or(nodes.len()),
        )
        .unwrap_or_default();
    let leaf = opened.and_then(line_leaf);
    // Plain text on both sides: the leaf already read the line's content as the tree holds it.
    if let Some(leaf) = leaf {
        let text = |n: &V<'_>| kind(*n) == NodeKind::Text;
        let held = children(leaf);
        let end = held
            .iter()
            .position(|n| is_break(Some(n)))
            .unwrap_or(held.len());
        if line.iter().all(text) && held.iter().take(end).all(|n| text(&n)) {
            return;
        }
    }
    let (sp, escaped) = line_spelling(w, line, owner, &proposed.unwrap_or(c).line_escapes);
    if !escaped {
        return;
    }
    compare_line(
        w,
        c,
        line,
        owner,
        (sp, proposed.is_none() && leaf.is_some()),
    );
}

/// The spelling of `line` with its escapes among `line_escapes`, and whether it has one. It holds the line alone, as the
/// probes of C2-W-125 take it: a copy of the document's would cost its size.
fn line_spelling<'t>(
    w: &Writer<'t>,
    line: &[N<'t>],
    owner: N<'t>,
    line_escapes: &HashSet<(usize, usize)>,
) -> (Spelling<'t>, bool) {
    let mut sp = probe_spelling(w, line, owner);
    let mut escaped = false;
    for &node in line.iter().filter(|n| kind(**n) == NodeKind::Text) {
        for &(_, at) in line_escapes.iter().filter(|(n, _)| *n == id(node)) {
            add_probe_escape(&mut sp, node, at);
            escaped = true;
        }
    }
    (sp, escaped)
}

/// The parse read each line of the paragraph `owner` behind the marker of a lone CR, and otherwise than the tree holds
/// it. Each line is written and parsed alone. Adds the nodes that read back so to `read`.
pub(super) fn repair_marker_lines<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    owner: N<'t>,
    read: &mut AddrSet<usize>,
) {
    if c.procedure != RepairProcedure::StageB || c.round == RoundKind::Repeated {
        return;
    }
    let marker = usize::from(starts_at_lone_cr(owner));
    for line in refs(children(owner))
        .split(|n| is_break(Some(*n)))
        .skip(marker)
    {
        if !line.is_empty() {
            // Behind the marker its opener is text. The line alone needs the escape.
            let mut opened = Check::default();
            if has_opener_shape(line, 0) {
                escape_line_start(w, &mut opened, line, 0, owner);
            }
            let (sp, _) = line_spelling(w, line, owner, &opened.line_escapes);
            if let Some(forms) = compare_line(w, c, line, owner, (sp, true)) {
                let forms: AddrSet<_> = forms.into_iter().map(id).collect();
                read.extend(line.iter().map(|n| id(*n)).filter(|n| !forms.contains(n)));
            }
        }
    }
}

/// Writes `line` of `owner` with the spelling `sp`, parses it alone and keeps the escapes its comparison asks for.
/// `report` says whether their constructs are reported. Gives the nodes that ask for another form, unless the line
/// opens a block.
fn compare_line<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    line: &[N<'t>],
    owner: N<'t>,
    (mut sp, report): (Spelling<'t>, bool),
) -> Option<Vec<N<'t>>> {
    std::mem::swap(&mut w.sp, &mut sp);
    let written = write_inlines(w, line, c.flags);
    std::mem::swap(&mut w.sp, &mut sp);
    let chunk = Chunk::new(format!("{written}\n"));
    let parsed = chunk.parse(w);
    let block = children(parsed)
        .single()
        .filter(|b| kind(*b) == NodeKind::Paragraph)?;
    let mut probe = Check {
        procedure: RepairProcedure::StageB,
        flags: c.flags,
        source: Some(chunk.text().into()),
        identity_v1: c.identity_v1,
        ..Check::default()
    };
    compare_inlines(w, &mut probe, line, children(block), owner);
    let reported = if report { &probe.constructs[..] } else { &[] };
    let constructs: HashSet<_> = reported.iter().map(|(n, at)| (id(*n), *at)).collect();
    for &(node, at) in &probe.escapes {
        let construct = constructs.contains(&(id(node), at));
        c.opened_lines.push(OpenedEscape {
            node,
            at,
            construct,
        });
    }
    Some(probe.forms)
}

/// The line at `nodes[from]` starts the content of a leaf that opened on an attribute line above it. Its opener is
/// no reported construct; its repairs are read behind the escape a bulk kind or a verify parse would give it.
pub(super) fn repair_content_line<'t>(
    w: &mut Writer<'t>,
    c: &mut Check<'t>,
    nodes: &[N<'t>],
    from: usize,
    owner: N<'t>,
) {
    let line = nodes.get(from..).unwrap_or_default();
    let mut proposed = Check {
        procedure: RepairProcedure::StageB,
        ..Check::default()
    };
    // The line alone: its own opener takes the escape, not the attribute lines above it.
    escape_line_start(w, &mut proposed, line, 0, owner);
    repair_opened_line(w, c, line, owner, None, Some(&proposed));
}

/// Places the escapes `repair_opened_line` found. They wait for the line openers of the round (`escape_openers`),
/// which a repair placed on the same text first would keep from the line.
pub fn place_opened_line_escapes<'t>(w: &Writer<'t>, c: &mut Check<'t>) {
    for OpenedEscape {
        node,
        at,
        construct,
    } in std::mem::take(&mut c.opened_lines)
    {
        if escape_at(w, c, node, at) && construct {
            c.constructs.push((node, at));
        }
    }
}

/// The leaf of `opened` that holds the inlines of its first line, as a heading does.
fn line_leaf(opened: V<'_>) -> Option<V<'_>> {
    let line = pos_field(opened, "startLine");
    let mut node = Some(opened);
    while let Some(n) = node.filter(|n| pos_field(*n, "startLine") == line) {
        if is_leaf_block(n) {
            let first = children(n).first().and_then(|f| pos_field(f, "startLine"));
            return (first.is_some() && first == line).then_some(n);
        }
        node = children(n).first();
    }
    None
}

/// C2-B-123, C2-W-092: the first of `lines` ends its line block, and so would every later line that is a bare colon
/// run. One round escapes all of them.
pub(super) fn escape_closers<'t>(w: &Writer<'t>, c: &mut Check<'t>, lines: Arr<'t>) {
    for (at, line) in lines.iter().enumerate() {
        if at == 0 {
            escape_line_start(w, c, &refs(children(line)), 0, line);
        } else {
            escape_closer(w, c, line);
        }
    }
}

/// The same for every line block in `blocks`, which stand behind one that a line closed, at any depth.
pub(super) fn escape_later_closers<'t>(w: &Writer<'t>, c: &mut Check<'t>, blocks: Arr<'t>) {
    let mut pending: Vec<_> = blocks.iter().collect();
    while let Some(block) = pending.pop() {
        if kind(block) == NodeKind::Line {
            escape_closer(w, c, block);
        } else if !is_inline_parent(block) || kind(block) == NodeKind::LineBlock {
            pending.extend(children(block));
        }
    }
}

/// C2-B-024: a lazy comment stands on a line of its own, so the colons in front of it still close the block.
fn escape_closer<'t>(w: &Writer<'t>, c: &mut Check<'t>, line: V<'t>) {
    let nodes = refs(line_inlines(children(line)));
    if let [node] = nodes[..]
        && is_bare_div_line(node)
        && !w.has_escapes(node)
    {
        escape_line_start(w, c, &nodes, 0, line);
    }
}

/// Whether `node` is a text of three or more colons, with blanks around them at most.
fn is_bare_div_line(node: V<'_>) -> bool {
    let value = if kind(node) == NodeKind::Text {
        text(node)
    } else {
        ""
    };
    let run = value.trim_matches([' ', '\t']);
    run.len() >= 3 && run.bytes().all(|b| b == b':')
}
