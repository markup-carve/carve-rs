//! The output of a renderer whose lists stand in the tree, written as steps of the walk over blocks:
//! extensions nest past the depth of one file in a chain of includes.

use super::{Node, Renderer, Step};
use crate::api::extension::places::Place;
use crate::api::{Content, Output};
use crate::html::esc;
use crate::html::ext_output::{EnclosingGuard, Hooked, OwnLosses, Tags, close};
use crate::include::expanded_children;
use crate::resolve::order::addr;

/// What is left of an output. The last part runs first.
enum Part {
    Write(Output),
    /// The end tag of an element.
    Close(String),
}

/// The blocks of a slot from `at` on.
#[derive(Clone, Copy)]
pub(in crate::html) struct Body<'r, 'a> {
    nodes: &'r [Node<'a>],
    at: usize,
    depth: usize,
    /// An expanded include holds them.
    included: bool,
}

/// An extension node whose output is not written to its end.
pub(in crate::html) struct OpenOutput<'r, 'a> {
    node: &'r Node<'a>,
    rest: Vec<Part>,
    places: Vec<Place<'r, 'a>>,
    raw_as_text: bool,
    losses: OwnLosses,
    /// Held until the output is written.
    _enclosing: Option<EnclosingGuard<'r>>,
}

/// The state of the walk around a slot, which goes on behind it.
pub(in crate::html) struct Around<'r, 'a> {
    profile_depth: usize,
    verse: Option<bool>,
    bare_table: Option<usize>,
    started: bool,
    long_desc: Vec<&'r [Node<'a>]>,
    body_depth: Option<usize>,
}

/// Whether every list of `output` stands in the tree.
fn in_tree(output: &Output) -> bool {
    match output {
        Output::Content(content) => content.place.is_some(),
        Output::Element(element) => element.children.iter().all(in_tree),
        Output::Fragment(children) => children.iter().all(in_tree),
        Output::Text(_) | Output::Raw(_) => true,
    }
}

impl<'r, 'a> Renderer<'r, 'a> {
    /// Starts the output of `n` on a line of its own.
    pub(in crate::html) fn hooked_block(
        &mut self,
        n: &'r Node<'a>,
        hooked: Hooked<'r, 'a>,
        enclosing: Option<EnclosingGuard<'r>>,
        depth: usize,
    ) {
        self.line(depth, "");
        if !in_tree(&hooked.output) {
            let mut out = std::mem::take(&mut self.out);
            self.hooked_into(n, &hooked, &mut out);
            self.out = out;
            return;
        }
        let losses = self.own_losses(n, &hooked, true);
        self.outputs.push(OpenOutput {
            node: n,
            rest: vec![Part::Write(hooked.output)],
            places: hooked.places,
            raw_as_text: hooked.raw_as_text,
            losses,
            _enclosing: enclosing,
        });
        self.steps.push(Step::Output);
    }

    /// Writes the innermost open output up to its next list.
    pub(super) fn output_step(&mut self) {
        while let Some(open) = self.outputs.last_mut() {
            let (node, raw_as_text) = (open.node, open.raw_as_text);
            match open.rest.pop() {
                None => {
                    if let Some(written) = self.outputs.pop() {
                        self.report_denied(written.losses);
                    }
                    return;
                }
                Some(Part::Close(name)) => close(&name, &mut self.out),
                Some(Part::Write(Output::Text(text))) => esc::text(&text, &mut self.out),
                Some(Part::Write(Output::Raw(html))) if raw_as_text => {
                    esc::text(&html, &mut self.out);
                }
                Some(Part::Write(Output::Raw(html))) => self.out.push_str(&html),
                Some(Part::Write(Output::Fragment(children))) => {
                    open.rest.extend(children.into_iter().rev().map(Part::Write));
                }
                Some(Part::Write(Output::Element(element))) => {
                    let mut out = std::mem::take(&mut self.out);
                    let mut denied = std::mem::take(&mut open.losses.denied);
                    let tags = &mut Tags {
                        renderer: self,
                        node,
                        denied: &mut denied,
                    };
                    let filled = tags.open(&element, &mut out);
                    self.out = out;
                    let Some(open) = self.outputs.last_mut() else { return };
                    open.losses.denied = denied;
                    if filled {
                        open.rest.push(Part::Close(element.name));
                        open.rest.extend(element.children.into_iter().rev().map(Part::Write));
                    }
                }
                Some(Part::Write(Output::Content(content))) => {
                    let place = content.place.and_then(|at| open.places.get(at)).copied();
                    self.steps.push(Step::Output);
                    self.output_place(node, &content, place);
                    return;
                }
            }
        }
    }

    fn output_place(&mut self, n: &Node<'a>, content: &Content, place: Option<Place<'r, 'a>>) {
        let mut out = std::mem::take(&mut self.out);
        self.reported_content(n, content, &mut out);
        self.out = out;
        if let Some(place) = place {
            self.open_place(&place);
        }
    }

    /// Writes an inline list, or leaves the steps of a block list.
    pub(in crate::html) fn open_place(&mut self, place: &Place<'r, 'a>) {
        let bare = place.bare.then(|| place.nodes.first().map(addr)).flatten();
        // The bounds of a profile and the state of a verse line start again in a slot.
        self.around.push(Around {
            profile_depth: std::mem::take(&mut self.profile_depth),
            verse: self.verse.take(),
            bare_table: std::mem::replace(&mut self.bare_table, bare),
            started: self.started,
            long_desc: Vec::new(),
            body_depth: self.body_depth,
        });
        if !place.block {
            let mut out = std::mem::take(&mut self.out);
            self.inline_place(place, &mut out);
            self.out = out;
            self.leave_place(false);
            return;
        }
        let segments = segments(place.nodes);
        // No block of a slot is a top-level block, so no heading of it opens a section (C2-H-026).
        let depth = place.depth.unwrap_or(0);
        self.started = false;
        self.body_depth = Some(depth);
        if let Some(around) = self.around.last_mut() {
            around.long_desc = std::mem::take(&mut self.long_desc);
        }
        self.steps.push(Step::PlaceEnd);
        let bodies = segments.into_iter().rev().map(|(nodes, included)| Body {
            nodes,
            at: 0,
            depth,
            included,
        });
        self.steps.extend(bodies.map(Step::Body));
    }

    /// Puts the state around a slot back; only a block list has a body and descriptions of its own.
    pub(super) fn leave_place(&mut self, block: bool) {
        let Some(around) = self.around.pop() else { return };
        self.profile_depth = around.profile_depth;
        self.verse = around.verse;
        self.bare_table = around.bare_table;
        if block {
            self.started = around.started;
            self.long_desc = around.long_desc;
            self.body_depth = around.body_depth;
        }
    }

    /// Writes the blocks of a slot up to the first that leaves steps.
    pub(super) fn slot_body(&mut self, mut body: Body<'r, 'a>) {
        let base = self.steps.len();
        let Body { nodes, depth, .. } = body;
        while let Some(n) = nodes.get(body.at) {
            if self.opts.roundtrip && self.definitions_at(&body, n) > 0 {
                self.slot_definitions(body, n);
                return;
            }
            body.at += 1;
            self.open_block(n, depth);
            if self.steps.len() > base {
                self.steps.insert(base, Step::Body(body));
                return;
            }
        }
    }

    /// The length of the run of definitions of the kind of `first` at the start of `body`.
    fn definitions_at(&self, body: &Body<'r, 'a>, first: &Node<'a>) -> usize {
        let behind = body.nodes.get(body.at..).unwrap_or_default();
        match first {
            Node::SnippetDefinition(_) => {
                behind.iter().take_while(|n| matches!(n, Node::SnippetDefinition(_))).count()
            }
            // C2-N-079: a definition of an included file gets no template.
            Node::AbbreviationDef(_) if !body.included => self.abbreviations(body.nodes, body.at),
            _ => 0,
        }
    }

    /// One template for a run of definitions, which can go on behind the edge of an include.
    fn slot_definitions(&mut self, body: Body<'r, 'a>, first: &Node<'a>) {
        let mut run = Vec::new();
        let mut rest = Some(body);
        while let Some(mut body) = rest.take() {
            let length = self.definitions_at(&body, first);
            run.extend(body.nodes.iter().skip(body.at).take(length));
            body.at += length;
            if body.at < body.nodes.len() {
                self.steps.push(Step::Body(body));
            } else if let Some(&Step::Body(next)) = self.steps.last() {
                self.steps.pop();
                rest = Some(next);
            }
        }
        if matches!(first, Node::SnippetDefinition(_)) {
            self.snippet_template(&run, body.depth);
        } else {
            self.abbreviation_run(&run, body.depth);
        }
    }
}

/// The nodes of a slot with the children of its expanded includes in their place (C2-N-075), and
/// whether an include holds them.
fn segments<'r, 'a>(nodes: &'r [Node<'a>]) -> Vec<(&'r [Node<'a>], bool)> {
    let mut out = Vec::new();
    let mut rest = nodes;
    while let Some(at) = rest.iter().position(|n| expanded_children(n).is_some()) {
        let (head, tail) = rest.split_at(at);
        out.push((head, false));
        out.extend(tail.first().and_then(expanded_children).map(|nodes| (nodes, true)));
        rest = tail.get(1..).unwrap_or_default();
    }
    out.push((rest, false));
    out.retain(|(nodes, _)| !nodes.is_empty());
    out
}
