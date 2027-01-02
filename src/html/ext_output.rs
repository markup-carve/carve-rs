//! C2-X-085: writes the checked output of an extension renderer with no
//! whitespace of its own, under the core attribute filters.

use super::destination::DestinationField;
use super::reserved::numbers_of;
use super::{DestinationLoss, DestinationOrigin, Renderer, TreeParts, attrs, esc, url};
use crate::api::extension::Returned;
use crate::api::extension::places::Place;
use crate::api::{AttributeValue, Content, Element, Output};
use crate::ast::deep::nodes_in_arena;
use crate::ast::Node;
use crate::snippet::expand::Kept;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

/// A renderer's checked output; `raw_as_text` writes its raw nodes as text
/// (C2-H-222).
pub(crate) struct Hooked<'n, 'a> {
    pub output: crate::api::Output,
    /// The lists in the tree the output refers to.
    pub places: Vec<Place<'n, 'a>>,
    pub raw_as_text: bool,
    /// The nodes with a reserved key whose attributes the renderer took for its elements.
    pub carriers: Vec<Taken>,
}

/// A node whose attributes a renderer took.
pub(crate) enum Taken {
    /// A node of the tree, by address.
    Node(usize),
    /// A node that the extension node holds, by its number in there; 0 is the extension node.
    Number(usize),
    /// An owned copy.
    Copy {
        /// Its address while the renderer ran.
        at: usize,
        /// In source order.
        keys: Vec<(String, String)>,
        /// Its number in the node that the renderer got, unless it is a copy of its own.
        number: Option<usize>,
    },
}

/// A host's extension renderers (C2-X-033, C2-X-052), asked before the
/// fallback of a qualified extension node is written.
pub(crate) trait ExtensionHook {
    /// The checked output of a node that stands in no tree of the render;
    /// `None` when no renderer of the selected channel takes it, `Some(Err)`
    /// when the renderer or the check failed (C2-X-050, C2-X-084).
    fn render_owned<'n, 'a>(
        &self,
        node: &crate::ast::owned::Node,
        block: bool,
        depth: usize,
        captioned: bool,
    ) -> Option<Result<Hooked<'n, 'a>, ()>>;

    /// [`ExtensionHook::render_owned`] of a node of the tree.
    fn render_node<'n, 'a>(
        &self,
        node: &'n Node<'a>,
        origin: &super::NodeOrigin<'_, '_>,
        block: bool,
        depth: usize,
        captioned: bool,
    ) -> Option<Result<Hooked<'n, 'a>, ()>>;

    /// What a slot a renderer returns stands in.
    fn enclosing(&self) -> Enclosing {
        Enclosing::default()
    }

    fn replace_enclosing(&self, _enclosing: Enclosing) -> Enclosing {
        Enclosing::default()
    }

    /// The core render of the nodes of a content output node (C2-X-083),
    /// with its losses. `kept` holds what its snippet copies carry.
    fn content(&self, content: &crate::api::Content, kept: Option<&mut Kept>) -> TreeParts;

    /// The span keys of a registered `semanticSpan` (C2-H-075).
    fn semantic_keys(&self) -> Option<crate::api::extensions::KeyList> {
        None
    }

    /// The quote glyphs of a registered `smartQuotes`.
    fn quotes(&self) -> Option<&crate::resolve::plain::QuoteGlyphs> {
        None
    }
}

pub(crate) type SharedNotes = std::rc::Rc<[String]>;

/// The state of a render that the core render of a returned slot goes on with.
#[derive(Clone, Default)]
pub(crate) struct Enclosing {
    /// The document's note targets.
    pub(super) notes: Option<SharedNotes>,
    /// Whether the slot stands in link text, where no anchor opens (C2-H-081).
    pub(super) in_link: bool,
    /// Whether it stands in an abbreviation, where no other opens.
    pub(super) in_abbr: bool,
    /// The use a note mark that leaves the slot for the end of the link names (C2-H-215).
    pub(super) mark: Option<usize>,
}

/// Holds the state a hook gives to slots, and puts the one before back when it drops.
pub(super) struct EnclosingGuard<'a> {
    hook: &'a dyn ExtensionHook,
    previous: Enclosing,
}

impl<'a> EnclosingGuard<'a> {
    pub(super) fn new(hook: &'a dyn ExtensionHook, enclosing: Enclosing) -> Self {
        Self {
            hook,
            previous: hook.replace_enclosing(enclosing),
        }
    }
}

impl Drop for EnclosingGuard<'_> {
    fn drop(&mut self) {
        self.hook
            .replace_enclosing(std::mem::take(&mut self.previous));
    }
}

const URL_SINKS: &[&str] = &["href", "xlink:href", "src", "action", "poster", "cite"];

/// Whether the host filters an attribute of this name when it writes it:
/// URL sinks, URL lists and `style` (C2-X-085).
pub(crate) fn filtered_by_host(name: &str) -> bool {
    URL_SINKS.iter().any(|s| s.eq_ignore_ascii_case(name))
        || name.eq_ignore_ascii_case("style")
        || crate::tables::URL_LIST_ATTRIBUTES
            .iter()
            .any(|(n, _)| n.eq_ignore_ascii_case(name))
}

/// Writes the tags of a checked output under the core attribute filters.
pub(super) struct Tags<'s, 'o, 'r, 'a> {
    pub renderer: &'s mut Renderer<'r, 'a>,
    pub node: &'o Node<'a>,
    pub own: &'s mut OwnLosses,
}

/// Where the losses of an output start, and what is known of them once it is written.
#[derive(Default)]
pub(super) struct OwnLosses {
    codes: usize,
    destinations: usize,
    /// The reserved keys that the renderer took.
    carriers: std::ops::Range<usize>,
    /// The denied values of the output itself.
    denied: Vec<DestinationLoss>,
    /// The reserved keys that the core reported in returned content, each behind the address of its node in the copy
    /// that [`Returned`] holds.
    returned: HashSet<(usize, String)>,
}

/// Writes one checked output with the renderer of the extension node.
struct Sink<'s, 'o, 'r, 'a> {
    tags: Tags<'s, 'o, 'r, 'a>,
    hook: &'r dyn ExtensionHook,
    places: &'o [Place<'r, 'a>],
    raw_as_text: bool,
    /// What the snippet copies below the node carry, for the copies in owned content.
    kept: Option<Kept>,
    /// Holds the copies that say where owned content stands in the node, made for its first loss.
    arena: &'s crate::Arena,
    returned: Option<Returned<'s>>,
}

impl<'o> Sink<'_, 'o, '_, '_> {
    fn write(&mut self, output: &'o Output, out: &mut String) {
        match output {
            Output::Text(text) => esc::text(text, out),
            Output::Raw(html) if self.raw_as_text => esc::text(html, out),
            Output::Raw(html) => out.push_str(html),
            Output::Fragment(children) => {
                for child in children {
                    self.write(child, out);
                }
            }
            Output::Content(content) => self.content(content, out),
            Output::Element(element) => self.element(element, out),
        }
    }

    fn content(&mut self, content: &'o Content, out: &mut String) {
        self.tags.renderer.reported_content(self.tags.node, content, out);
        if let Some(place) = content.place.and_then(|at| self.places.get(at)) {
            self.tags.renderer.place(place, out);
            return;
        }
        if self.tags.renderer.snippets.is_some() && self.kept.is_none() {
            self.kept = Some(crate::snippet::expand::keep_rendered(self.tags.node));
        }
        let mut parts = self.hook.content(content, self.kept.as_mut());
        out.push_str(&std::mem::take(&mut parts.html));
        self.tags.renderer
            .pending
            .push_str(&std::mem::take(&mut parts.pending));
        if parts.losses.is_empty() {
            return;
        }
        let arena = self.arena;
        let copy = || &*nodes_in_arena(&[self.tags.renderer.origin().node(self.tags.node)], arena);
        let returned = self.returned.get_or_insert_with(|| Returned::new(copy()));
        let nodes = &*nodes_in_arena(&content.nodes, arena);
        let paths = returned.paths(content, nodes, &parts.paths);
        let node = self.tags.node;
        if !self.tags.own.carriers.is_empty() {
            let carriers = parts.carriers.iter().filter_map(|loss| {
                // Equal nodes without a position can stand for each other, and a second report is better than none.
                loss.pos?;
                let path = paths.get(&loss.site?)?;
                Some((returned.address(path)?, loss.key.clone()))
            });
            self.tags.own.returned.extend(carriers);
        }
        self.tags.renderer.nested_losses(node, paths, parts);
    }

    /// Takes back the losses of the nodes that the renderer read and returned too.
    fn drop_returned(&mut self) {
        if let Some(copy) = self.returned.as_ref().and_then(Returned::node) {
            let Tags { renderer, node, own } = &mut self.tags;
            renderer.drop_returned(node, copy, own);
        }
    }

    fn element(&mut self, element: &'o Element, out: &mut String) {
        if !self.tags.open(element, out) {
            return;
        }
        for child in &element.children {
            self.write(child, out);
        }
        close(element.name.as_str(), out);
    }
}

pub(super) fn close(name: &str, out: &mut String) {
    out.push_str("</");
    out.push_str(name);
    out.push('>');
}

impl Tags<'_, '_, '_, '_> {
    /// A value that a URL test blanked is a loss on the extension node: an entry of a list or `style`, or the whole
    /// value.
    fn denied(&mut self, origin: DestinationOrigin) {
        let node = self.node;
        let file = self.renderer.file_of(node.pos());
        self.own.denied.push(DestinationLoss {
            image: false,
            origin,
            pos: node.pos().copied(),
            file,
            site: Some((crate::resolve::order::addr(node), DestinationField::Output)),
            path: None,
        });
    }

    /// Writes the start tag; false where the element has no content and no end tag.
    pub(super) fn open(&mut self, element: &Element, out: &mut String) -> bool {
        let name = element.name.as_str();
        out.push('<');
        out.push_str(name);
        for attribute in &element.attributes {
            let key = attribute.name.as_str();
            if url::dropped_name(key) {
                continue;
            }
            out.push(' ');
            out.push_str(key);
            if let AttributeValue::Text(value) = &attribute.value {
                let value = if element.sanitized_svg_source && name == "img" && key == "src" {
                    value.as_str()
                } else {
                    self.value(key, value)
                };
                out.push_str("=\"");
                esc::attr(&self.mapped(name, key, value), out);
                out.push('"');
            }
        }
        out.push('>');
        !crate::api::extension::is_void_element(name)
    }

    /// The value an output attribute is written with: URL sinks under the
    /// policy (C2-H-159, C2-H-160), URL lists and `style` under C2-H-161 and
    /// C2-H-162; any other value is text and is not tested.
    fn value<'v>(&mut self, name: &str, value: &'v str) -> &'v str {
        if URL_SINKS.iter().any(|s| s.eq_ignore_ascii_case(name)) {
            if url::value_fails(value) || !url::allowed(value, &self.renderer.opts.url_policy) {
                self.denied(DestinationOrigin::Generated);
                return "";
            }
            return value;
        }
        if !filtered_by_host(name) {
            return value;
        }
        let filtered = url::filter_value_in(name, value, Some(&self.renderer.opts.url_policy));
        if filtered.is_empty()
            && !value.is_empty()
            && !url::filter_value_in(name, value, None).is_empty()
        {
            self.denied(DestinationOrigin::Attribute(value.to_string()));
        }
        filtered
    }

    /// C2-H-223: the host maps `idPrefix`; an output `name` is mapped on
    /// every element, as the tabs radio group needs (C2-X-048).
    fn mapped<'v>(&self, element: &str, name: &str, value: &'v str) -> Cow<'v, str> {
        let prefix = &self.renderer.opts.id_prefix;
        if prefix.is_empty() {
            return Cow::Borrowed(value);
        }
        if name.eq_ignore_ascii_case("name") {
            return Cow::Owned(format!("{prefix}{value}"));
        }
        attrs::prefix_value(prefix, name, value, Some(element))
    }
}

impl TreeParts {
    /// The site that stands for entry `at` of `returned`; no node has such an address.
    pub(crate) const fn returned_site(at: usize) -> usize {
        usize::MAX - 1 - at
    }
}

impl<'r, 'a> Renderer<'r, 'a> {
    /// C2-X-085: appends the HTML of a renderer's checked output; a URL value
    /// the policy blanks is a `destination-denied` loss on `n`.
    pub(super) fn hooked_into(&mut self, n: &Node<'a>, hooked: &Hooked<'r, 'a>, out: &mut String) {
        self.hooked_output(n, hooked, true, out);
    }

    /// [`Renderer::hooked_into`]; `reports_own` is false where another element took the attributes of `n`.
    pub(super) fn hooked_output(
        &mut self,
        n: &Node<'a>,
        hooked: &Hooked<'r, 'a>,
        reports_own: bool,
        out: &mut String,
    ) {
        let Some(hook) = self.hook else {
            return;
        };
        let mut own = self.own_losses(n, hooked, reports_own);
        let arena = crate::Arena::new();
        let mut sink = Sink {
            tags: Tags {
                renderer: self,
                node: n,
                own: &mut own,
            },
            hook,
            places: &hooked.places,
            raw_as_text: hooked.raw_as_text,
            kept: None,
            arena: &arena,
            returned: None,
        };
        sink.write(&hooked.output, out);
        sink.drop_returned();
        self.report_denied(own);
    }

    /// Reports the attributes that the renderer of `n` took, ahead of its output.
    pub(super) fn own_losses(
        &mut self,
        n: &Node<'a>,
        hooked: &Hooked<'r, 'a>,
        reports_own: bool,
    ) -> OwnLosses {
        let (codes, destinations) = (self.losses.len(), self.destination_losses.len());
        let carriers = self.carrier_losses.len();
        self.renderer_carriers(n, hooked, reports_own);
        OwnLosses {
            codes,
            destinations,
            carriers: carriers..self.carrier_losses.len(),
            ..OwnLosses::default()
        }
    }

    /// C2-H-205: the entries of a node stand before those of what it holds.
    pub(super) fn report_denied(&mut self, own: OwnLosses) {
        let codes = own.denied.iter().map(|_| "destination-denied");
        self.losses.splice(own.codes..own.codes, codes);
        self.destination_losses
            .splice(own.destinations..own.destinations, own.denied);
    }

    /// Takes back the keys of the nodes of `n` that the renderer read and returned too: the core reported them there, in
    /// `copy`, whose nodes have the same numbers.
    fn drop_returned(&mut self, n: &Node<'a>, copy: &Node<'_>, own: &OwnLosses) {
        if own.returned.is_empty() {
            return;
        }
        let addresses = own.returned.iter().map(|(at, _)| *at).collect();
        let numbers = numbers_of(copy, &addresses);
        let returned = own.returned.iter();
        let returned = returned.filter_map(|(at, key)| Some((*numbers.get(at)?, key.as_str())));
        let returned: HashSet<_> = returned.collect();

        let read: Vec<_> = self.carrier_losses.drain(own.carriers.clone()).collect();
        let numbers = numbers_of(n, &read.iter().filter_map(|loss| loss.site).collect());
        let count = read.len();
        let mut kept = read;
        kept.retain(|loss| {
            let number = loss.site.and_then(|site| numbers.get(&site));
            number.is_none_or(|number| !returned.contains(&(*number, loss.key.as_str())))
        });
        // The codes of these losses are all the same.
        self.losses.drain(own.codes..own.codes + count - kept.len());
        let start = own.carriers.start;
        self.carrier_losses.splice(start..start, kept);
    }

    /// The loss that says why a renderer kept the core output of `n`, before that output.
    pub(super) fn reported_content(&mut self, n: &Node<'a>, content: &Content, out: &mut String) {
        let Some(report) = &content.report else { return };
        self.core_output_loss(n, report);
        // The line of the node is indented already, and the core indents its first line too.
        let indent = "  ".repeat(content.depth.unwrap_or(0));
        if out.ends_with(&indent) {
            out.truncate(out.len() - indent.len());
        }
    }

    /// Writes a list of the tree as the core renders it in a body of its own.
    fn place(&mut self, place: &Place<'r, 'a>, out: &mut String) {
        std::mem::swap(&mut self.out, out);
        let base = self.steps.len();
        self.open_place(place);
        self.drain(base);
        std::mem::swap(&mut self.out, out);
    }

    pub(super) fn inline_place(&mut self, place: &Place<'r, 'a>, out: &mut String) {
        if self.only_comments(place.nodes) {
            self.report_comments(place.nodes);
            return;
        }
        let start = out.len();
        self.leaf_into(place.nodes, out);
        let text = |node: Option<&Node<'a>>| match node {
            Some(Node::Text(text)) => text.value,
            _ => "",
        };
        let (lead, trail) = place.cut;
        let first = text(place.nodes.first()).get(..lead).unwrap_or("");
        let last = text(place.nodes.last());
        let last = last.get(last.len().saturating_sub(trail)..).unwrap_or("");
        let last = esc::text_str(last);
        if !last.is_empty() && out.get(start..).is_some_and(|html| html.ends_with(&last)) {
            out.truncate(out.len() - last.len());
        }
        let first = esc::text_str(first);
        if !first.is_empty() && out.get(start..).is_some_and(|html| html.starts_with(&first)) {
            out.replace_range(start..start + first.len(), "");
        }
    }

    /// The losses of a content node a renderer returned, which the core rendered apart: `paths`
    /// holds the place of each site below `n`, and a site without one gives no path.
    fn nested_losses(
        &mut self,
        n: &Node<'_>,
        mut paths: HashMap<usize, String>,
        mut parts: TreeParts,
    ) {
        let returned = &mut self.returned_losses;
        let mut sites = HashMap::new();
        let mut place = |site: usize| {
            *sites.entry(site).or_insert_with(|| {
                returned.push((crate::resolve::order::addr(n), paths.remove(&site)?));
                Some(TreeParts::returned_site(returned.len() - 1))
            })
        };
        for loss in &mut parts.extensions {
            loss.site = place(loss.site).unwrap_or(usize::MAX);
        }
        for loss in &mut parts.profiles {
            loss.site = place(loss.site).unwrap_or(usize::MAX);
        }
        for loss in &mut parts.destinations {
            loss.site = loss
                .site
                .take()
                .and_then(|(site, field)| Some((place(site)?, field)));
        }
        for loss in &mut parts.carriers {
            loss.site = loss.site.and_then(&mut place);
        }
        for loss in &mut parts.raws {
            loss.site = place(loss.site).unwrap_or(usize::MAX);
        }
        self.losses.append(&mut parts.losses);
        self.include_losses.append(&mut parts.includes);
        self.extension_losses.append(&mut parts.extensions);
        self.destination_losses.append(&mut parts.destinations);
        self.profile_losses.append(&mut parts.profiles);
        self.raw_losses.append(&mut parts.raws);
        self.carrier_losses.append(&mut parts.carriers);
    }
}
