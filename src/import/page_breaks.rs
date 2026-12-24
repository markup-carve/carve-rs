//! C2-M-122 to C2-M-124: the page pass of the `word` and `google-docs` adapters, which reads CSS page breaks as page breaks.

use super::attrs::{Treatment, class_list, treatment};
use super::css::style_pieces;
use super::declarations::Declaration;
use super::dom::{Dom, Id};
use super::notes::is_footnote_section;
use super::paste::{element, replace, set_attrs};
use super::sections::section_heading;
use super::snippets::snippet_uses;
use std::collections::{HashMap, HashSet};

const PAGE_BREAK: &str = "page-break";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Before,
    After,
}

/// The sides of an element that get a page break; at least one is set.
#[derive(Clone, Copy)]
struct Sides {
    before: bool,
    after: bool,
}

struct Breaks {
    sides: Sides,
    /// The declarations left, joined by `; `; `None` when none is left.
    rest: Option<String>,
}

/// What a node of a flow is to the break beside it.
#[derive(Clone, Copy)]
enum Mark {
    Content,
    /// A break this pass wrote, on this side of its element.
    Break(Side),
    /// An `<hr>` that became a break.
    Rule(Sides),
}

/// Whether an element has content, or is empty (C2-M-124) with or without a page break in it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Content {
    Filled,
    Empty,
    Breaks,
}

/// The side a declaration speaks for, and whether its value forces a page break.
fn side_of(declaration: &Declaration) -> Option<(Side, bool)> {
    let (side, value) = match declaration.name.as_str() {
        "page-break-before" => (Side::Before, "always"),
        "break-before" => (Side::Before, "page"),
        "page-break-after" => (Side::After, "always"),
        "break-after" => (Side::After, "page"),
        _ => return None,
    };
    Some((side, declaration.value == value))
}

/// C2-M-122: the last declaration of a side marked important, or else the last one, decides.
fn gives_break(all: &[Declaration], side: Side) -> bool {
    let own = || {
        all.iter()
            .rev()
            .filter_map(|d| side_of(d).filter(|(s, _)| *s == side).map(|(_, b)| (d, b)))
    };
    own()
        .find(|(d, _)| d.important)
        .or_else(|| own().next())
        .is_some_and(|(_, breaks)| breaks)
}

fn breaks_of(dom: &Dom, id: Id) -> Option<Breaks> {
    let style = dom.attr(id, "style")?;
    let named = |w: &[u8]| w.eq_ignore_ascii_case(b"break-") || w.starts_with(b"/*");
    if !style.as_bytes().windows(6).any(named) {
        return None;
    }
    let all: Vec<_> = style_pieces(style)
        .iter()
        .filter_map(|piece| Declaration::read_bare(piece.text, &piece.bare))
        .collect();
    let sides = Sides {
        before: gives_break(&all, Side::Before),
        after: gives_break(&all, Side::After),
    };
    if !sides.before && !sides.after {
        return None;
    }
    let kept: Vec<_> = all
        .iter()
        .filter(|d| match side_of(d) {
            Some((Side::Before, _)) => !sides.before,
            Some((Side::After, _)) => !sides.after,
            None => true,
        })
        .map(|d| d.text.as_str())
        .collect();
    Some(Breaks {
        sides,
        rest: (!kept.is_empty()).then(|| kept.join("; ")),
    })
}

fn take_out(dom: &mut Dom, id: Id, rest: Option<String>) {
    let mut attrs = dom.attrs(id).to_vec();
    match rest {
        Some(rest) => {
            if let Some((_, value)) = attrs.iter_mut().find(|(name, _)| name == "style") {
                *value = rest;
            }
        }
        None => attrs.retain(|(name, _)| name != "style"),
    }
    set_attrs(dom, id, attrs);
}

fn mark_rule(dom: &mut Dom, id: Id) {
    let mut names = class_list(dom, id);
    if names.iter().any(|name| name == PAGE_BREAK) {
        return;
    }
    names.push(PAGE_BREAK.to_string());
    let mut attrs = dom.attrs(id).to_vec();
    attrs.retain(|(name, _)| name != "class");
    attrs.push(("class".to_string(), names.join(" ")));
    set_attrs(dom, id, attrs);
}

fn is_layout(dom: &Dom, id: Id) -> bool {
    matches!(
        dom.tag(id),
        Some(
            "p" | "h1"
                | "h2"
                | "h3"
                | "h4"
                | "h5"
                | "h6"
                | "div"
                | "section"
                | "aside"
                | "span"
                | "b"
                | "strong"
                | "i"
                | "em"
                | "u"
        )
    ) || matches!(treatment(dom, id), Treatment::Div | Treatment::Span)
}

/// C2-M-123: read as a part of its parent, or dropped, so no thematic break stands beside it.
fn takes_no_break(dom: &Dom, id: Id) -> bool {
    matches!(
        dom.tag(id),
        Some(
            "li" | "dt"
                | "dd"
                | "caption"
                | "figcaption"
                | "summary"
                | "legend"
                | "html"
                | "body"
                | "head"
        )
    ) || treatment(dom, id) == Treatment::Drop
}

fn is_flow(dom: &Dom, id: Id) -> bool {
    if dom.is(id, "div")
        && (dom.attr(id, "role") == Some("heading") || dom.has(id, "data-carve-line-block"))
    {
        return false;
    }
    matches!(
        dom.tag(id),
        Some("html" | "body" | "div" | "section" | "aside" | "blockquote" | "li" | "dd")
    ) || treatment(dom, id) == Treatment::Div
}

/// The break behind an element, while only whitespace and comments follow it.
struct Behind {
    at: usize,
    /// Whether this pass wrote it; an `<hr>` that became the break is not written.
    written: bool,
}

/// C2-M-124: the break behind one element and the break in front of the next stand at the same place, so one is written.
#[derive(Default)]
struct FlowOutput {
    nodes: Vec<Id>,
    behind: Option<Behind>,
}

impl FlowOutput {
    fn add(&mut self, dom: &Dom, id: Id, mark: Mark) {
        match (&self.behind, mark) {
            (Some(_), Mark::Break(Side::Before)) => {
                self.behind = None;
                return;
            }
            (Some(Behind { at, written: true }), Mark::Rule(Sides { before: true, .. })) => {
                self.nodes.remove(*at);
            }
            _ => {}
        }
        self.nodes.push(id);
        if dom.is_blank(id) || dom.is_comment(id) {
            return;
        }
        let written = match mark {
            Mark::Break(Side::After) => Some(true),
            Mark::Rule(Sides { after: true, .. }) => Some(false),
            _ => None,
        };
        self.behind = written.map(|written| Behind {
            at: self.nodes.len() - 1,
            written,
        });
    }
}

struct PagePass<'a, L, T> {
    dom: &'a mut Dom,
    contents: HashMap<Id, Content>,
    /// The breaks this pass wrote in front of an element.
    leading: HashSet<Id>,
    /// The paragraphs that become list items after this pass, where no snippet carrier is read.
    leaves: L,
    /// The carriers that an import of the tree as it stands accepts.
    trial: T,
    uses: Option<HashSet<Id>>,
}

impl<L: Fn(&Dom, Id) -> bool, T: Fn(Dom) -> HashSet<Id>> PagePass<'_, L, T> {
    /// Read at the first carrier: the pass drops only elements that stand for no use, so the walk then finds the same ones.
    fn is_snippet_use(&mut self, id: Id) -> bool {
        self.dom.has(id, "data-carve-snippet")
            && self
                .uses
                .get_or_insert_with(|| snippet_uses(self.dom, &self.leaves, &self.trial))
                .contains(&id)
    }

    fn content_of(&mut self, id: Id) -> Content {
        if let Some(&known) = self.contents.get(&id) {
            return known;
        }
        let result = self.read_content(id);
        self.contents.insert(id, result);
        result
    }

    fn read_content(&mut self, id: Id) -> Content {
        if self.dom.has(id, "id") || self.dom.has(id, "name") || self.is_snippet_use(id) {
            return Content::Filled;
        }
        let breaks = breaks_of(self.dom, id).is_some();
        if self.dom.is(id, "br") {
            return if breaks {
                Content::Breaks
            } else {
                Content::Filled
            };
        }
        if !is_layout(self.dom, id) {
            return Content::Filled;
        }
        match self.held_by(id) {
            Content::Empty if breaks => Content::Breaks,
            held => held,
        }
    }

    fn held_by(&mut self, id: Id) -> Content {
        let mut result = Content::Empty;
        for child in self.dom.children(id).to_vec() {
            if self.dom.is_blank(child) || self.dom.is_comment(child) {
                continue;
            }
            if !self.dom.is_element(child) {
                return Content::Filled;
            }
            match self.content_of(child) {
                Content::Filled => return Content::Filled,
                Content::Breaks => result = Content::Breaks,
                Content::Empty => {}
            }
        }
        result
    }

    fn around(&mut self, sides: Option<Sides>, inner: Vec<(Id, Mark)>) -> Vec<(Id, Mark)> {
        let Some(sides) = sides else {
            return inner;
        };
        let mut output = Vec::with_capacity(inner.len() + 2);
        if sides.before {
            output.push(self.page_break(Side::Before));
        }
        output.extend(inner);
        if sides.after {
            output.push(self.page_break(Side::After));
        }
        output
    }

    fn page_break(&mut self, side: Side) -> (Id, Mark) {
        let class = vec![("class".to_string(), PAGE_BREAK.to_string())];
        let rule = element(self.dom, "hr", class, Vec::new());
        if side == Side::Before {
            self.leading.insert(rule);
        }
        (rule, Mark::Break(side))
    }

    /// The breaks and comments an empty element leaves in its place.
    fn leavings(&mut self, id: Id) -> Vec<(Id, Mark)> {
        let mut inner = Vec::new();
        for child in self.dom.children(id).to_vec() {
            if self.dom.is_element(child) {
                inner.extend(self.leavings(child));
            } else if self.dom.is_comment(child) {
                inner.push((child, Mark::Content));
            }
        }
        let sides = breaks_of(self.dom, id).map(|breaks| breaks.sides);
        self.around(sides, inner)
    }

    fn flow(&mut self, parent: Id) {
        let mut output = FlowOutput::default();
        for child in self.dom.children(parent).to_vec() {
            if self.dom.is_element(child) {
                for (node, mark) in self.place(child) {
                    output.add(self.dom, node, mark);
                }
            } else {
                output.add(self.dom, child, Mark::Content);
            }
        }
        replace(self.dom, parent, output.nodes);
    }

    /// What stands in the place of a child of a flow.
    fn place(&mut self, id: Id) -> Vec<(Id, Mark)> {
        let held = self.content_of(id);
        if held == Content::Breaks {
            return self.leavings(id);
        }
        let lifted = held == Content::Filled && self.enter_and_lift(id);
        let own = (id, Mark::Content);
        let breaks = if takes_no_break(self.dom, id) {
            None
        } else {
            breaks_of(self.dom, id)
        };
        let Some(Breaks { mut sides, rest }) = breaks else {
            let front = lifted.then_some(Sides {
                before: true,
                after: false,
            });
            return self.around(front, vec![own]);
        };
        take_out(self.dom, id, rest);
        if self.dom.is(id, "hr") {
            mark_rule(self.dom, id);
            return vec![(id, Mark::Rule(sides))];
        }
        sides.before |= lifted;
        self.around(Some(sides), vec![own])
    }

    /// Enters an element and gives whether a break moves from its start to its front.
    fn enter_and_lift(&mut self, id: Id) -> bool {
        let opening = if self.dom.is(id, "section") {
            let mut children = self.dom.children(id).iter().copied();
            children.find(|&child| !self.dom.is_blank(child))
        } else {
            None
        };
        self.enter(id);
        opening.is_some_and(|opening| self.lift_break(id, opening))
    }

    /// C2-M-123: takes the break in front of the first node out of a section that opens at a heading.
    fn lift_break(&mut self, section: Id, opening: Id) -> bool {
        let nodes = self.dom.children(section).to_vec();
        let Some(at) = nodes
            .iter()
            .position(|&node| node == opening)
            .and_then(|at| at.checked_sub(1))
            .filter(|&at| {
                nodes
                    .get(at)
                    .is_some_and(|rule| self.leading.contains(rule))
            })
        else {
            return false;
        };
        let mut without = nodes.clone();
        without.remove(at);
        self.dom.set_children(section, without);
        if section_heading(self.dom, section).is_some() && !is_footnote_section(self.dom, section) {
            return true;
        }
        self.dom.set_children(section, nodes);
        false
    }

    /// C2-M-123: the flows below a child of a flow.
    fn enter(&mut self, id: Id) {
        match self.dom.tag(id) {
            Some("ul" | "ol" | "menu") => self.flows_of(id, "li"),
            Some("dl") => {
                self.flows_of(id, "dd");
                for group in self.dom.elements(id) {
                    if self.dom.is(group, "div") {
                        self.flows_of(group, "dd");
                    }
                }
            }
            _ if is_flow(self.dom, id) => self.flow(id),
            _ => {}
        }
    }

    fn flows_of(&mut self, parent: Id, name: &str) {
        for child in self.dom.elements(parent) {
            if self.dom.is(child, name) {
                self.flow(child);
            }
        }
    }
}

/// Whether any `style` gives a page break.
fn declared(dom: &Dom) -> bool {
    let mut pending = vec![dom.root];
    while let Some(id) = pending.pop() {
        if breaks_of(dom, id).is_some() {
            return true;
        }
        pending.extend(dom.children(id));
    }
    false
}

/// `leaves` names the paragraphs that become list items after this pass.
pub(super) fn read(
    dom: &mut Dom,
    leaves: impl Fn(&Dom, Id) -> bool,
    trial: impl Fn(Dom) -> HashSet<Id>,
) {
    if !declared(dom) {
        return;
    }
    let root = dom.root;
    PagePass {
        dom,
        contents: HashMap::new(),
        leading: HashSet::new(),
        leaves,
        trial,
        uses: None,
    }
    .flow(root);
}
