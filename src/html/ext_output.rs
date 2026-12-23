//! C2-X-085: writes the checked output of an extension renderer with no
//! whitespace of its own, under the core attribute filters.

use super::{DestinationLoss, Renderer, TreeParts, attrs, esc, url};
use crate::api::extension::Returned;
use crate::api::{AttributeValue, Content, Element, Output};
use crate::ast::Node;
use crate::options::UrlPolicy;
use std::borrow::Cow;
use std::collections::HashMap;

/// A host's extension renderers (C2-X-033, C2-X-052), asked before the
/// fallback of a qualified extension node is written.
/// A renderer's checked output; `raw_as_text` writes its raw nodes as text
/// (C2-H-222).
pub(crate) struct Hooked {
    pub output: crate::api::Output,
    pub raw_as_text: bool,
}

pub(crate) trait ExtensionHook {
    /// The checked output of the node, given as its JSON value (and as the
    /// owned node a host renderer receives, when the caller holds it), and whether
    /// its raw nodes are written as text (C2-H-222); `None` when no renderer
    /// of the selected channel takes it, `Some(Err)` when the renderer or the
    /// check failed (C2-X-050, C2-X-084).
    fn render(
        &self,
        node: &serde_json::Value,
        typed: Option<&dyn Fn() -> crate::ast::owned::Node>,
        block: bool,
        depth: usize,
        captioned: bool,
    ) -> Option<Result<Hooked, ()>>;

    /// [`ExtensionHook::render`] of the typed node; `None` when its renderer
    /// reads the JSON value, `Some(None)` when no renderer takes it.
    fn render_node(
        &self,
        _node: &crate::ast::Node<'_>,
        _origin: &super::NodeOrigin<'_, '_>,
        _mark_ids: &crate::hash::AddrMap<usize, String>,
        _block: bool,
        _depth: usize,
        _captioned: bool,
    ) -> Option<Option<Result<Hooked, ()>>> {
        None
    }

    /// What a slot a renderer returns stands in.
    fn enclosing(&self) -> Enclosing {
        Enclosing::default()
    }

    fn replace_enclosing(&self, _enclosing: Enclosing) -> Enclosing {
        Enclosing::default()
    }

    /// The core render of the nodes of a content output node (C2-X-083),
    /// with its losses.
    fn content(&self, content: &crate::api::Content) -> TreeParts;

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

/// What one serialization reads besides the output.
pub(super) struct Sink<'h> {
    pub hook: &'h dyn ExtensionHook,
    pub raw_as_text: bool,
    pub policy: &'h UrlPolicy,
    pub id_prefix: &'h str,
    /// The attribute values a URL test blanked (`destination-denied`).
    pub denied: Vec<String>,
    /// The core renders of content nodes, with their losses.
    pub nested: Vec<(&'h Content, TreeParts)>,
}

impl<'h> Sink<'h> {
    pub(super) fn write(&mut self, output: &'h Output, out: &mut String) {
        match output {
            Output::Text(text) => esc::text(text, out),
            Output::Raw(html) if self.raw_as_text => esc::text(html, out),
            Output::Raw(html) => out.push_str(html),
            Output::Fragment(children) => {
                for child in children {
                    self.write(child, out);
                }
            }
            Output::Content(content) => {
                let mut parts = self.hook.content(content);
                out.push_str(&std::mem::take(&mut parts.html));
                self.nested.push((content, parts));
            }
            Output::Element(element) => self.element(element, out),
        }
    }

    fn element(&mut self, element: &'h Element, out: &mut String) {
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
        if crate::api::extension::is_void_element(name) {
            return;
        }
        for child in &element.children {
            self.write(child, out);
        }
        out.push_str("</");
        out.push_str(name);
        out.push('>');
    }

    /// The value an output attribute is written with: URL sinks under the
    /// policy (C2-H-159, C2-H-160), URL lists and `style` under C2-H-161 and
    /// C2-H-162; any other value is text and is not tested.
    fn value<'v>(&mut self, name: &str, value: &'v str) -> &'v str {
        if URL_SINKS.iter().any(|s| s.eq_ignore_ascii_case(name)) {
            if url::value_fails(value) || !url::allowed(value, self.policy) {
                self.denied.push(value.to_string());
                return "";
            }
            return value;
        }
        if !filtered_by_host(name) {
            return value;
        }
        let filtered = url::filter_value_in(name, value, Some(self.policy));
        if filtered.is_empty()
            && !value.is_empty()
            && !url::filter_value_in(name, value, None).is_empty()
        {
            self.denied.push(value.to_string());
        }
        filtered
    }

    /// C2-H-223: the host maps `idPrefix`; an output `name` is mapped on
    /// every element, as the tabs radio group needs (C2-X-048).
    fn mapped<'v>(&self, element: &str, name: &str, value: &'v str) -> Cow<'v, str> {
        if self.id_prefix.is_empty() {
            return Cow::Borrowed(value);
        }
        if name.eq_ignore_ascii_case("name") {
            return Cow::Owned(format!("{}{value}", self.id_prefix));
        }
        attrs::prefix_value(self.id_prefix, name, value, Some(element))
    }
}

impl TreeParts {
    /// The site that stands for entry `at` of `returned`; no node has such an address.
    pub(crate) const fn returned_site(at: usize) -> usize {
        usize::MAX - 1 - at
    }
}

impl Renderer<'_, '_> {
    /// C2-X-085: the HTML of a renderer's checked output; a URL value the
    /// policy blanks is a `destination-denied` loss on `n`.
    pub(super) fn hooked_html(&mut self, n: &Node<'_>, hooked: &Hooked) -> String {
        let Some(hook) = self.hook else {
            return String::new();
        };
        let mut sink = Sink {
            hook,
            raw_as_text: hooked.raw_as_text,
            policy: &self.opts.url_policy,
            id_prefix: &self.opts.id_prefix,
            denied: Vec::new(),
            nested: Vec::new(),
        };
        let mut html = String::new();
        sink.write(&hooked.output, &mut html);
        let arena = crate::Arena::new();
        let mut returned = None;
        for (content, mut parts) in sink.nested {
            self.pending.push_str(&std::mem::take(&mut parts.pending));
            if !parts.losses.is_empty() {
                let copy = || &*arena.nodes_from(&[self.origin().node(n)]);
                let returned = returned.get_or_insert_with(|| Returned::new(copy()));
                let nodes = &*arena.nodes_from(&content.nodes);
                self.nested_losses(n, returned.paths(content, nodes, &parts.paths), parts);
            }
        }
        for value in sink.denied {
            self.losses.push("destination-denied");
            self.destination_losses.push(DestinationLoss {
                image: false,
                origin: super::DestinationOrigin::Attribute(value),
                pos: n.pos().copied(),
                file: self.file_of(n.pos()),
                site: None,
                path: None,
            });
        }
        html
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
        for (site, _) in &mut parts.extension_nodes {
            *site = place(*site).unwrap_or(usize::MAX);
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
        self.losses.append(&mut parts.losses);
        self.extension_loss_nodes.append(&mut parts.extension_nodes);
        self.destination_losses.append(&mut parts.destinations);
        self.profile_losses.append(&mut parts.profiles);
        self.raw_losses.append(&mut parts.raws);
        self.carrier_losses.append(&mut parts.carriers);
    }
}
