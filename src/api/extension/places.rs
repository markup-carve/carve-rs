//! The node lists a standard renderer hands back where they stand in the tree,
//! so the core writes them there and copies none.

use super::{ArenaRenderer, Content, CoreReport, Element, Error, Output, RenderContext};
use crate::ast::{self, Node, owned};
use crate::html::{NodeOrigin, wraps_fallback};
use crate::resolve::view::Reading;
use std::cell::RefCell;

/// One list below the rendered extension node.
#[derive(Clone, Copy)]
pub(crate) struct Place<'n, 'a> {
    pub nodes: &'n [Node<'a>],
    pub block: bool,
    pub depth: Option<usize>,
    /// The bytes of the first and the last text that the output leaves out.
    pub cut: (usize, usize),
    /// The table without what its figure carries: the caption, the id, the language and the direction.
    pub bare: bool,
}

/// The lists of one renderer call; a [`Content`] names its list by index.
#[derive(Default)]
pub(crate) struct Places<'n, 'a>(RefCell<Vec<Place<'n, 'a>>>);

impl<'n, 'a> Places<'n, 'a> {
    /// The blocks as the body of a container at `depth`, or as a body of their own.
    pub(crate) fn blocks(&self, nodes: &'n [Node<'a>], depth: Option<usize>) -> Output {
        self.add(Place {
            nodes,
            block: true,
            depth,
            cut: (0, 0),
            bare: false,
        })
    }

    /// The core output that a renderer keeps for its node, with the loss that says why.
    pub(crate) fn reported(
        &self,
        nodes: &'n [Node<'a>],
        depth: usize,
        report: CoreReport,
    ) -> Output {
        let mut output = self.blocks(nodes, Some(depth));
        if let Output::Content(content) = &mut output {
            content.report = Some(report);
        }
        output
    }

    pub(crate) fn inlines(&self, nodes: &'n [Node<'a>]) -> Output {
        self.inlines_cut(nodes, (0, 0))
    }

    /// The inlines without the first and last bytes of the texts at their ends.
    pub(crate) fn inlines_cut(&self, nodes: &'n [Node<'a>], cut: (usize, usize)) -> Output {
        self.add(Place {
            nodes,
            block: false,
            depth: None,
            cut,
            bare: false,
        })
    }

    /// The table of a figure that the renderer writes around it (C2-H-062).
    pub(crate) fn bare_table(&self, table: &'n Node<'a>, depth: usize) -> Output {
        self.add(Place {
            nodes: std::slice::from_ref(table),
            block: true,
            depth: Some(depth),
            cut: (0, 0),
            bare: true,
        })
    }

    fn add(&self, place: Place<'n, 'a>) -> Output {
        let mut places = self.0.borrow_mut();
        places.push(place);
        Output::Content(Content {
            nodes: Vec::new(),
            block: place.block,
            depth: place.depth,
            place: Some(places.len() - 1),
            report: None,
        })
    }

    pub(crate) fn into_inner(self) -> Vec<Place<'n, 'a>> {
        self.0.into_inner()
    }
}

/// C2-X-084: whether each list holds nodes of its role only.
pub(super) fn roles_hold(places: &[Place<'_, '_>]) -> bool {
    places.iter().all(|place| {
        let role = if place.block {
            crate::api::info::BLOCK_TYPES
        } else {
            crate::api::info::INLINE_TYPES
        };
        place.nodes.iter().all(|n| role.contains(&n.type_name()))
    })
}

/// A standard renderer that reads its node in the arena.
pub(crate) trait PlaceRenderer: Send + Sync {
    fn render<'n, 'a>(
        &self,
        node: &'n Node<'a>,
        origin: &NodeOrigin<'_, '_>,
        places: &Places<'n, 'a>,
        cx: &RenderContext<'_>,
    ) -> Result<Output, Error>;

    /// How it uses the slots of its node. Any other reading than [`Reading::Lists`] has to be named.
    fn reading(&self) -> Reading {
        Reading::Lists
    }
}

pub(crate) struct InPlace<R>(pub R);

impl<R: PlaceRenderer> ArenaRenderer for InPlace<R> {
    fn render_arena<'n, 'a>(
        &self,
        node: &'n Node<'a>,
        origin: &NodeOrigin<'_, '_>,
        places: &Places<'n, 'a>,
        cx: &RenderContext<'_>,
    ) -> Result<Output, Error> {
        self.0.render(node, origin, places, cx)
    }

    fn reading(&self) -> Reading {
        self.0.reading()
    }

    fn render_owned(&self, node: &owned::Node, cx: &RenderContext<'_>) -> Result<Output, Error> {
        owned_output(node, cx, |node, origin, places| {
            self.0.render(node, origin, places, cx)
        })
    }
}

/// The output of a renderer for a node that stands in no tree of the render: its content is owned.
pub(super) fn owned_output(
    node: &owned::Node,
    cx: &RenderContext<'_>,
    render: impl for<'n, 'a> FnOnce(
        &'n Node<'a>,
        &NodeOrigin<'_, '_>,
        &Places<'n, 'a>,
    ) -> Result<Output, Error>,
) -> Result<Output, Error> {
    let arena = crate::Arena::new();
    let origin = NodeOrigin {
        arena: Some(&arena),
        ..Default::default()
    };
    let node = node.in_arena_deep(&arena);
    let places = Places::default();
    let mut output = render(&node, &origin, &places)?;
    own(&mut output, &places.into_inner(), &origin);
    cx.number_carriers(&node);
    Ok(output)
}

fn own(output: &mut Output, places: &[Place<'_, '_>], origin: &NodeOrigin<'_, '_>) {
    match output {
        Output::Element(element) => {
            for child in &mut element.children {
                own(child, places, origin);
            }
        }
        Output::Fragment(children) => {
            for child in children {
                own(child, places, origin);
            }
        }
        Output::Content(content) => {
            if let Some(place) = content.place.take().and_then(|at| places.get(at)) {
                content.nodes = place.nodes.iter().map(|n| origin.node(n)).collect();
                cut_texts(&mut content.nodes, place.cut);
                if place.bare {
                    content.nodes.iter_mut().for_each(strip_table);
                }
            }
        }
        Output::Text(_) | Output::Raw(_) => {}
    }
}

fn strip_table(node: &mut owned::Node) {
    if let owned::Node::Table(table) = node {
        table.caption = None;
        table.lang = None;
        table.dir = None;
        if let Some(attrs) = &mut table.attrs {
            attrs.id = None;
            attrs.key_values.retain(|(key, _)| {
                !(key.eq_ignore_ascii_case("lang") || key.eq_ignore_ascii_case("dir"))
            });
        }
    }
}

fn cut_texts(nodes: &mut [owned::Node], (lead, trail): (usize, usize)) {
    if let Some(owned::Node::Text(first)) = nodes.first_mut() {
        first.value = first.value.get(lead..).unwrap_or("").to_string().into();
    }
    if let Some(owned::Node::Text(last)) = nodes.last_mut() {
        let end = last.value.len().saturating_sub(trail);
        last.value = last.value.get(..end).unwrap_or("").to_string().into();
    }
}

/// Refuses a node that is no block extension, so that its fallback is written.
pub(crate) fn needs_block(node: &Node<'_>, what: &str) -> Result<(), Error> {
    if matches!(node, Node::BlockExtension(_)) {
        return Ok(());
    }
    let reason = format!("{what} needs a block extension");
    Err(Error::option("renderer", reason))
}

/// The nodes of slot `name` of an arena extension node.
pub(crate) fn slot<'n, 'a>(node: &'n Node<'a>, name: &str) -> Option<&'n [Node<'a>]> {
    let slots: &'n [ast::ExtensionSlot<'a>] = match node {
        Node::BlockExtension(e) => e.slots.as_deref()?,
        Node::InlineExtension(e) => e.slots.as_deref()?,
        _ => return None,
    };
    slots.iter().find(|s| s.name == name).map(|s| &*s.nodes)
}

/// C2-X-035: the fallback that a renderer chooses for its node, as the core writes it for a node
/// without a renderer.
pub(crate) fn node_fallback<'n, 'a>(
    node: &'n Node<'a>,
    origin: &NodeOrigin<'_, '_>,
    places: &Places<'n, 'a>,
    cx: &RenderContext<'_>,
) -> Output {
    wrapped(node, fallback(node), origin, places, cx)
}

/// `content` in the element of C2-X-035, which carries the attributes of `node`.
pub(crate) fn wrapped<'n, 'a>(
    node: &'n Node<'a>,
    content: &'n [Node<'a>],
    origin: &NodeOrigin<'_, '_>,
    places: &Places<'n, 'a>,
    cx: &RenderContext<'_>,
) -> Output {
    let block = matches!(node, Node::BlockExtension(_));
    // C2-X-082: the figure of a captioned node takes its attributes.
    if cx.captioned() || !wraps_fallback(node) {
        return if block {
            places.blocks(content, None)
        } else {
            places.inlines(content)
        };
    }
    let attributes = cx.attributes(&origin.shell(node));
    if !block {
        let span = Element::new("span").with_attributes(attributes);
        return span.with_child(places.inlines(content)).into();
    }
    let depth = cx.block_depth();
    Element::new("div")
        .with_attributes(attributes)
        .with_child(Output::text("\n"))
        .with_child(places.blocks(content, Some(depth + 1)))
        .with_child(Output::text(format!("\n{}", "  ".repeat(depth))))
        .into()
}

/// The fallback of an arena extension node.
pub(crate) fn fallback<'n, 'a>(node: &'n Node<'a>) -> &'n [Node<'a>] {
    match node {
        Node::BlockExtension(e) => e.fallback,
        Node::InlineExtension(e) => e.fallback.as_deref().unwrap_or_default(),
        _ => &[],
    }
}
