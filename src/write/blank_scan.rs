//! Which bodies of a tree write nothing, and which blank blocks and line breaks open the others (C2-W-057, C2-W-117).

use super::blank_lines::Line;
use super::grammar::delimiter;
use super::node::{caption, children, kind, list, s, text};
use crate::ast::NodeKind;
use crate::view::{Arr, V};
use std::collections::HashSet;

/// Reads which nodes of a tree are blank.
pub(super) struct BlankScan {
    /// The line behind a marker in the slot that is read.
    pub(super) start: Line,
    /// The extensions that are written as their fallback, although they have a source.
    pub(super) refused: HashSet<String>,
}

/// Whether `node` is a footnote, an item, a description or a term that is left with no content, or that blank blocks open, or
/// a footnote that an attribute line keeps.
/// `crs`: whether a line of one CR is blank. Each body that is blank without it is blank with it.
pub(super) fn is_blank_body(node: V<'_>, crs: bool) -> bool {
    !opens_with_text(node) && scan_blank_body(node, crs)
}

/// [`is_blank_body`] by a scan of the body.
pub(super) fn scan_blank_body(node: V<'_>, crs: bool) -> bool {
    let scan = BlankScan::new(crs, HashSet::new());
    if scan.is_empty(node, "") || scan.is_empty_note(node, "") || scan.is_kept_by_line(node, "") {
        return true;
    }
    if kind(node) == NodeKind::Heading {
        return !scan.opening_breaks(node, "", true).is_empty();
    }
    let leads = scan.leads(node, "");
    !leads.blocks.is_empty() || !leads.breaks.is_empty()
}

/// Whether the first text of `node`, or of the paragraph or heading that opens it, has content on its first line. Such a
/// body is not blank, which spares most bodies the scan.
fn opens_with_text(node: V<'_>) -> bool {
    let Some(mut first) = children(node).first() else {
        return false;
    };
    if matches!(kind(first), NodeKind::Paragraph | NodeKind::Heading) {
        let Some(inline) = children(first).first() else {
            return false;
        };
        first = inline;
    }
    kind(first) == NodeKind::Text
        && text(first)
            .trim_start_matches([' ', '\t'])
            .starts_with(|c| !matches!(c, '\n' | '\r'))
}

/// The first `count` blocks of `nodes`, which stand at the path `slot`.
pub(super) struct Lead<'t> {
    pub(super) nodes: Arr<'t>,
    pub(super) slot: String,
    pub(super) count: usize,
}

/// Blank inline nodes up to a line break in front of the first content of a body.
pub(super) struct BreakLead<'t> {
    pub(super) lead: Lead<'t>,
    /// Whether the nodes stand in small caps, whose loss names the breaks in them.
    pub(super) in_caps: bool,
    /// The end of the line breaks that open the text behind the nodes, or 0.
    pub(super) opened: usize,
}

/// What stands before the first content of a body.
#[derive(Default)]
pub(super) struct Leads<'t> {
    pub(super) blocks: Vec<Lead<'t>>,
    pub(super) breaks: Vec<BreakLead<'t>>,
    /// The path of the heading that is that content.
    pub(super) heading: Option<String>,
}

/// The line that the content of a block of a body stands behind.
#[derive(Clone, Copy)]
struct BlockLines {
    paragraph: Line,
    /// Behind the attribute line of a paragraph.
    attributed: Line,
    /// Behind the marker of a heading.
    heading: Line,
}

/// Where the lines of some inline nodes start.
#[derive(Clone, Copy)]
struct Opening {
    in_caps: bool,
    line: Line,
    /// Whether the nodes end in a CR with content behind it on its line.
    before_content: bool,
}

/// The node at `at`, which the first line with content starts in, and the line in front of it.
#[derive(Clone, Copy)]
struct Start {
    at: usize,
    line: Line,
    /// Whether that line starts with a CR, which the node ends in.
    is_cr: bool,
}

pub(super) fn is_qualified(node: V<'_>) -> bool {
    kind(node) == NodeKind::BlockExtension || s(node, "name").is_some_and(|n| n.contains('.'))
}

/// Whether an attribute line stands in front of the paragraph `node`.
pub(super) fn is_attributed(node: V<'_>) -> bool {
    node.get("attrs").is_some() || node.get("lang").is_some()
}

/// The fallback of an extension, with the step to it.
pub(super) fn fallback(node: V<'_>) -> (Arr<'_>, &'static str) {
    list(node, "fallback").map_or_else(|| (children(node), "children"), |own| (own, "fallback"))
}

impl Opening {
    fn at(line: Line) -> Self {
        Self {
            in_caps: false,
            line,
            before_content: false,
        }
    }
}

impl Start {
    fn content(at: usize, line: Line) -> Self {
        Self {
            at,
            line,
            is_cr: false,
        }
    }
}

impl BlankScan {
    /// `crs`: whether a line of one CR is blank.
    pub(super) fn new(crs: bool, refused: HashSet<String>) -> Self {
        let start = if crs { Line::Blank } else { Line::Strict };
        Self { start, refused }
    }

    fn drops_source(&self, node: V<'_>, path: &str) -> bool {
        node.get("source").is_none() || self.refused.contains(path)
    }

    pub(super) fn is_empty(&self, node: V<'_>, path: &str) -> bool {
        let slot = || format!("{path}/children");
        match kind(node) {
            NodeKind::DefinitionTerm => self.are_blank(children(node), &slot, self.start),
            NodeKind::ListItem | NodeKind::DefinitionDescription => {
                self.are_bare(children(node), &slot, self.block_lines(node, path))
            }
            _ => false,
        }
    }

    pub(super) fn is_empty_note(&self, node: V<'_>, path: &str) -> bool {
        kind(node) == NodeKind::Footnote
            && self.are_bare(
                children(node),
                &|| format!("{path}/children"),
                self.block_lines(node, path),
            )
    }

    /// Whether `node` is a footnote that only the attribute line in front of a CR keeps.
    pub(super) fn is_kept_by_line(&self, node: V<'_>, path: &str) -> bool {
        kind(node) == NodeKind::Footnote
            && self.block_lines(node, path).attributed == Line::Attributed
            && !self.is_empty_note(node, path)
    }

    /// The lines in the body `node`. No comment stands in for the content of a note (C2-W-057), so there the marker of a
    /// heading is written in front of a CR, and an attribute line where nothing else keeps the note.
    fn block_lines(&self, node: V<'_>, path: &str) -> BlockLines {
        let mut lines = BlockLines {
            paragraph: self.start,
            attributed: self.start,
            heading: self.start,
        };
        if kind(node) == NodeKind::Footnote && self.start != Line::Strict {
            lines.heading = Line::Strict;
            if self.are_bare(children(node), &|| format!("{path}/children"), lines) {
                lines.attributed = Line::Attributed;
            }
        }
        lines
    }

    /// Whether each of the blocks at `slot` writes nothing.
    fn are_bare(&self, blocks: Arr<'_>, slot: &dyn Fn() -> String, lines: BlockLines) -> bool {
        (blocks.iter().enumerate())
            .all(|(at, block)| self.is_bare(block, &|| format!("{}/{at}", slot()), lines))
    }

    /// Whether the block at `path` writes nothing.
    fn is_bare(&self, block: V<'_>, path: &dyn Fn() -> String, lines: BlockLines) -> bool {
        let inner = || format!("{}/children", path());
        match kind(block) {
            NodeKind::Paragraph => {
                let line = if is_attributed(block) {
                    lines.attributed
                } else {
                    lines.paragraph
                };
                caption(block).is_none() && self.are_blank(children(block), &inner, line)
            }
            NodeKind::Heading => self.are_blank(children(block), &inner, lines.heading),
            NodeKind::List | NodeKind::DefinitionList => children(block).is_empty(),
            NodeKind::Section => self.are_bare(children(block), &inner, lines),
            NodeKind::BlockExtension => {
                let path = path();
                self.is_unspelled(block, &path) && {
                    let (own, step) = fallback(block);
                    self.are_bare(own, &|| format!("{path}/{step}"), lines)
                }
            }
            _ => false,
        }
    }

    /// What stands before the first content of the item, description or footnote `node`: the bare blocks, also those in a
    /// section or an extension that gives that content, and the line breaks that open it. None where the body is empty.
    pub(super) fn leads<'t>(&self, node: V<'t>, path: &str) -> Leads<'t> {
        let mut leads = Leads::default();
        if !matches!(
            kind(node),
            NodeKind::ListItem | NodeKind::DefinitionDescription | NodeKind::Footnote
        ) {
            return leads;
        }
        let lines = self.block_lines(node, path);
        let (mut nodes, mut slot) = (children(node), format!("{path}/children"));
        loop {
            let first = (nodes.iter().enumerate())
                .find(|(at, block)| !self.is_bare(*block, &|| format!("{slot}/{at}"), lines));
            let Some((count, first)) = first else {
                return Leads::default();
            };
            let path = format!("{slot}/{count}");
            if count > 0 {
                leads.blocks.push(Lead { nodes, slot, count });
            }
            let (own, step) = match kind(first) {
                NodeKind::Section => (children(first), "children"),
                NodeKind::BlockExtension if self.drops_source(first, &path) => fallback(first),
                NodeKind::Paragraph => {
                    leads.breaks = self.opening_breaks(first, &path, true);
                    break;
                }
                NodeKind::Heading => {
                    leads.breaks = self.opening_breaks(first, &path, true);
                    leads.heading = Some(path);
                    break;
                }
                _ => break,
            };
            (nodes, slot) = (own, format!("{path}/{step}"));
        }
        leads
    }

    /// The line breaks that open the paragraph or heading `node`, whose attribute line or marker stands in front of a line of
    /// one CR where it holds nothing else. `opens_body`: whether it is the first content of a body.
    pub(super) fn opening_breaks<'t>(
        &self,
        node: V<'t>,
        path: &str,
        opens_body: bool,
    ) -> Vec<BreakLead<'t>> {
        let slot = format!("{path}/children");
        let nodes = children(node);
        let line = if opens_body && !self.are_blank(nodes, &|| slot.clone(), self.start) {
            self.start
        } else if kind(node) == NodeKind::Paragraph {
            Line::Attributed
        } else {
            Line::Strict
        };
        let mut breaks = Vec::new();
        self.find_breaks(nodes, &slot, Opening::at(line), &mut breaks);
        breaks
    }

    /// Adds to `found` the blank nodes up to the last line break in front of the first content of the inline nodes at
    /// `slot`, also those in that content. Returns whether it added any.
    fn find_breaks<'t>(
        &self,
        nodes: Arr<'t>,
        slot: &str,
        opening: Opening,
        found: &mut Vec<BreakLead<'t>>,
    ) -> bool {
        let (content, cr) = self.starts(nodes, slot, opening.line);
        if content.at == nodes.len() && !opening.before_content {
            return false;
        }
        let known = found.len();
        let opens_content = self.add_lead((nodes, slot), content, opening.in_caps, found);
        // A break in the content itself ends the line of the CR in front of it.
        if let Some(cr) = cr.filter(|_| !opens_content) {
            found.truncate(known);
            self.add_lead((nodes, slot), cr, opening.in_caps, found);
        }
        found.len() > known
    }

    /// The first content of the inline nodes at `slot` behind `line`, and the CR in front of it on its line.
    fn starts(&self, nodes: Arr<'_>, slot: &str, mut line: Line) -> (Start, Option<Start>) {
        let mut cr = None;
        for (at, node) in nodes.iter().enumerate() {
            let path = || format!("{slot}/{at}");
            let behind = self.line_behind(node, &path, line);
            if behind == Line::Content {
                return (Start::content(at, line), cr);
            }
            if behind != Line::Cr {
                cr = None;
            } else if line != Line::Cr || self.breaks_line(node, &path()) {
                cr = Some(Start {
                    at,
                    line,
                    is_cr: true,
                });
            }
            line = behind;
        }
        (Start::content(nodes.len(), line), cr)
    }

    /// Adds to `found` the nodes at `slot` up to the last line break in or in front of the node at `start`. Returns whether
    /// a break opens that node.
    fn add_lead<'t>(
        &self,
        (nodes, slot): (Arr<'t>, &str),
        start: Start,
        in_caps: bool,
        found: &mut Vec<BreakLead<'t>>,
    ) -> bool {
        let Some(first) = nodes.iter().nth(start.at) else {
            return false;
        };
        let opened = match kind(first) {
            NodeKind::Text => start.line.read(text(first)).1,
            _ => 0,
        };
        let path = format!("{slot}/{}", start.at);
        let opens_below = self.inner(first, &path).is_some_and(|(own, step)| {
            let opening = Opening {
                in_caps: kind(first) == NodeKind::SmallCaps,
                line: start.line,
                before_content: start.is_cr,
            };
            self.find_breaks(own, &format!("{path}/{step}"), opening, found)
        });
        let opens_first = opened > 0 || opens_below;
        let count = if opens_first {
            start.at
        } else {
            (nodes.iter().take(start.at).enumerate())
                .rfind(|(at, node)| self.breaks_line(*node, &format!("{slot}/{at}")))
                .map_or(0, |(at, _)| at + 1)
        };
        if count > 0 || opened > 0 {
            let slot = slot.to_string();
            found.push(BreakLead {
                lead: Lead { nodes, slot, count },
                in_caps,
                opened,
            });
        }
        opens_first
    }

    /// The inline content that the writer writes in the place of the node at `path`, which has no form of its own.
    pub(super) fn inner<'t>(&self, node: V<'t>, path: &str) -> Option<(Arr<'t>, &'static str)> {
        match kind(node) {
            NodeKind::SmallCaps => Some((children(node), "children")),
            NodeKind::InlineExtension if self.is_unspelled(node, path) => Some(fallback(node)),
            _ => None,
        }
    }

    /// Whether the blank inline node at `path` starts a line.
    fn breaks_line(&self, node: V<'_>, path: &str) -> bool {
        match kind(node) {
            NodeKind::Text => text(node).contains('\n'),
            NodeKind::SoftBreak => true,
            _ => self.inner(node, path).is_some_and(|(own, step)| {
                (own.iter().enumerate())
                    .any(|(at, child)| self.breaks_line(child, &format!("{path}/{step}/{at}")))
            }),
        }
    }

    /// Whether the inline nodes at `slot`, which stand behind `line`, leave each of their lines empty.
    fn are_blank(&self, nodes: Arr<'_>, slot: &dyn Fn() -> String, line: Line) -> bool {
        self.line_behind_all(nodes, slot, line) != Line::Content
    }

    fn line_behind_all(&self, nodes: Arr<'_>, slot: &dyn Fn() -> String, mut line: Line) -> Line {
        for (at, node) in nodes.iter().enumerate() {
            line = self.line_behind(node, &|| format!("{}/{at}", slot()), line);
            if line == Line::Content {
                break;
            }
        }
        line
    }

    /// The line behind the inline node at `path`, which stands behind `line`.
    pub(super) fn line_behind(&self, node: V<'_>, path: &dyn Fn() -> String, line: Line) -> Line {
        match kind(node) {
            NodeKind::Text => line.read(text(node)).0,
            NodeKind::SoftBreak => line.broken(),
            NodeKind::SmallCaps => {
                let slot = || format!("{}/children", path());
                self.line_behind_all(children(node), &slot, line)
            }
            NodeKind::InlineExtension => {
                let path = path();
                if !self.is_unspelled(node, &path) {
                    return Line::Content;
                }
                let (own, step) = fallback(node);
                self.line_behind_all(own, &|| format!("{path}/{step}"), line)
            }
            NodeKind::Ruby if list(node, "pairs").is_none_or(Arr::is_empty) => line,
            _ if self.holds_nothing(node, path) => line,
            _ => Line::Content,
        }
    }

    /// Whether the node at `path` is a pair whose content writes nothing (C2-W-117).
    fn holds_nothing(&self, node: V<'_>, path: &dyn Fn() -> String) -> bool {
        delimiter(kind(node)).is_some()
            && (children(node).iter().enumerate()).all(|(at, child)| {
                self.writes_nothing(child, &|| format!("{}/children/{at}", path()))
            })
    }

    fn writes_nothing(&self, node: V<'_>, path: &dyn Fn() -> String) -> bool {
        let own = |(nodes, step): (Arr<'_>, &str)| {
            (nodes.iter().enumerate()).all(|(at, child)| {
                self.writes_nothing(child, &|| format!("{}/{step}/{at}", path()))
            })
        };
        match kind(node) {
            NodeKind::Text => text(node).is_empty(),
            NodeKind::SmallCaps => own((children(node), "children")),
            NodeKind::InlineExtension => {
                is_qualified(node) && self.drops_source(node, &path()) && own(fallback(node))
            }
            _ => self.holds_nothing(node, path),
        }
    }

    /// Whether the extension at `path` is written as its fallback.
    pub(super) fn is_unspelled(&self, node: V<'_>, path: &str) -> bool {
        is_qualified(node) && self.drops_source(node, path)
    }

    /// The texts in the blank inline `nodes` at `slot` that hold one of `chars`, each with its path.
    pub(super) fn texts_with<'t>(
        &self,
        nodes: Arr<'t>,
        slot: &str,
        chars: &[char],
    ) -> Vec<(V<'t>, String)> {
        let mut found = Vec::new();
        for (at, node) in nodes.iter().enumerate() {
            self.add_texts_with(node, format!("{slot}/{at}"), chars, &mut found);
        }
        found
    }

    /// [`EmptyBodies::texts_with`] of the one `node` at `path`.
    pub(super) fn add_texts_with<'t>(
        &self,
        node: V<'t>,
        path: String,
        chars: &[char],
        found: &mut Vec<(V<'t>, String)>,
    ) {
        if let Some((own, step)) = self.inner(node, &path) {
            for (at, child) in own.iter().enumerate() {
                self.add_texts_with(child, format!("{path}/{step}/{at}"), chars, found);
            }
        } else if kind(node) == NodeKind::Text && text(node).contains(chars) {
            found.push((node, path));
        }
    }
}
