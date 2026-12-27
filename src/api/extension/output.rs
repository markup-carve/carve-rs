//! The structured output of an extension renderer (C2-X-083) and the check
//! the host runs on it before writing it (C2-X-084).

use super::Error;
use crate::api::ast::Node;
use serde_json::{Map, Value};

/// C2-X-084: output nested deeper than this fails the check; the nodes of a
/// [`Content`] do not count.
pub const MAX_OUTPUT_DEPTH: usize = 256;

/// One output node of a renderer (C2-X-083). The host escapes, filters and
/// writes it (C2-X-085).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Output {
    /// An element with attributes and children.
    Element(Element),
    /// Text, escaped by the host.
    Text(String),
    /// Output nodes written one after another.
    Fragment(Vec<Output>),
    /// Tree nodes the core renders with all its checks.
    Content(Content),
    /// HTML written unchanged; only from an extension registered with
    /// [`Extension::with_trusted_raw`](super::Extension::with_trusted_raw) (C2-X-086).
    Raw(String),
}

impl Output {
    /// A text node.
    #[must_use]
    pub fn text(value: impl Into<String>) -> Self {
        Self::Text(value.into())
    }

    /// A fragment of output nodes.
    #[must_use]
    pub fn fragment(children: impl IntoIterator<Item = Self>) -> Self {
        Self::Fragment(children.into_iter().collect())
    }

    /// A raw HTML node (C2-X-086).
    #[must_use]
    pub fn raw(html: impl Into<String>) -> Self {
        Self::Raw(html.into())
    }

    /// The output node of its C2-X-083 JSON spelling, as a binding or the
    /// conformance corpus gives it.
    ///
    /// # Errors
    ///
    /// [`Error::Option`] for a value that is no output node, or one nested
    /// deeper than [`MAX_OUTPUT_DEPTH`].
    pub fn from_value(value: &Value) -> Result<Self, Error> {
        read(value, 1).map_err(|why| Error::option("renderers", why))
    }
}

impl From<Element> for Output {
    fn from(element: Element) -> Self {
        Self::Element(element)
    }
}

impl From<Content> for Output {
    fn from(content: Content) -> Self {
        Self::Content(content)
    }
}

/// An output element (C2-X-083).
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct Element {
    /// The element name.
    pub name: String,
    /// The attributes in written order.
    pub attributes: Vec<Attribute>,
    /// The children; a void element has none.
    pub children: Vec<Output>,
    pub(crate) sanitized_svg_source: bool,
}

impl Element {
    /// An element with no attributes or children.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    /// Adds an attribute with a value.
    #[must_use]
    pub fn with_attribute(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.attributes.push(Attribute::new(name, value));
        self
    }

    /// Adds a bare attribute name, written without a value.
    #[must_use]
    pub fn with_flag(mut self, name: impl Into<String>) -> Self {
        self.attributes.push(Attribute::flag(name));
        self
    }

    /// Adds attributes, such as those [`RenderContext::attributes`](super::RenderContext::attributes) returns.
    #[must_use]
    pub fn with_attributes(mut self, attributes: impl IntoIterator<Item = Attribute>) -> Self {
        self.attributes.extend(attributes);
        self
    }

    /// Adds a child.
    #[must_use]
    pub fn with_child(mut self, child: impl Into<Output>) -> Self {
        self.children.push(child.into());
        self
    }

    /// Adds children.
    #[must_use]
    pub fn with_children(mut self, children: impl IntoIterator<Item = Output>) -> Self {
        self.children.extend(children);
        self
    }

    pub(crate) fn with_sanitized_svg_source(mut self) -> Self {
        self.sanitized_svg_source = true;
        self
    }
}

/// An attribute of an output element.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Attribute {
    /// The attribute name.
    pub name: String,
    /// Its value.
    pub value: AttributeValue,
}

impl Attribute {
    /// An attribute with a value.
    #[must_use]
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: AttributeValue::Text(value.into()),
        }
    }

    /// A bare attribute name (`true` in the JSON spelling).
    #[must_use]
    pub fn flag(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: AttributeValue::Present,
        }
    }
}

/// The value of an output attribute.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum AttributeValue {
    /// A value, written quoted.
    Text(String),
    /// No value: the bare name is written.
    Present,
}

/// Tree nodes the core renders (C2-X-083): the blocks or inlines that
/// [`RenderContext::blocks`](super::RenderContext::blocks) and
/// [`RenderContext::inlines`](super::RenderContext::inlines) return.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Content {
    pub(crate) nodes: Vec<Node>,
    pub(crate) block: bool,
    pub(crate) depth: Option<usize>,
    /// The list in the tree that stands for `nodes`, in the places of the call.
    pub(crate) place: Option<usize>,
    pub(crate) report: Option<CoreReport>,
}

/// Why a standard renderer keeps the core output of its node, reported before the content is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CoreReport {
    pub slot: &'static str,
    /// The way from the slot to the node the report stands at: an index in each list.
    pub steps: Vec<usize>,
    pub message: String,
}

impl CoreReport {
    /// The node in the slot of `extension`, or `extension` where the way does not lead to one.
    pub(crate) fn node<'n, 'a>(
        &self,
        extension: &'n crate::ast::Node<'a>,
    ) -> &'n crate::ast::Node<'a> {
        let mut nodes = super::places::slot(extension, self.slot);
        let mut found = extension;
        for step in &self.steps {
            match nodes.and_then(|nodes| nodes.get(*step)) {
                Some(node) => (found, nodes) = (node, node.children()),
                None => return extension,
            }
        }
        found
    }
}

impl Content {
    /// Block nodes, written at the block depth `depth` (C2-H-042), or as a
    /// body of their own when `None`.
    #[must_use]
    pub fn blocks(nodes: Vec<Node>, depth: Option<usize>) -> Self {
        Self {
            nodes,
            block: true,
            depth,
            place: None,
            report: None,
        }
    }

    /// Inline nodes.
    #[must_use]
    pub fn inlines(nodes: Vec<Node>) -> Self {
        Self {
            nodes,
            block: false,
            depth: None,
            place: None,
            report: None,
        }
    }

    /// The nodes.
    #[must_use]
    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    /// Whether the nodes are blocks.
    #[must_use]
    pub const fn is_block(&self) -> bool {
        self.block
    }
}

fn read(value: &Value, depth: usize) -> Result<Output, String> {
    if depth > MAX_OUTPUT_DEPTH {
        return Err(format!("output nested deeper than {MAX_OUTPUT_DEPTH}"));
    }
    let object = value.as_object().ok_or("a value is not an output node")?;
    match object.get("type").and_then(Value::as_str) {
        Some("element") => Ok(Output::Element(Element {
            name: read_string(object, "name")?,
            attributes: read_attributes(object.get("attributes"))?,
            children: read_children(object.get("children"), true, depth)?,
            sanitized_svg_source: false,
        })),
        Some("text") => Ok(Output::Text(read_string(object, "value")?)),
        Some("fragment") => Ok(Output::Fragment(read_children(
            object.get("children"),
            false,
            depth,
        )?)),
        Some("raw") => Ok(Output::Raw(read_string(object, "html")?)),
        Some("content") => read_content(object),
        other => Err(format!("no output node type {}", other.unwrap_or(""))),
    }
}

fn read_string(object: &Map<String, Value>, key: &str) -> Result<String, String> {
    object
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| format!("an output node has no string {key}"))
}

fn read_children(
    value: Option<&Value>,
    optional: bool,
    depth: usize,
) -> Result<Vec<Output>, String> {
    match value {
        None if optional => Ok(Vec::new()),
        Some(Value::Array(items)) => items.iter().map(|v| read(v, depth + 1)).collect(),
        _ => Err("children are not a list".to_string()),
    }
}

fn read_attributes(value: Option<&Value>) -> Result<Vec<Attribute>, String> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let pairs = value.as_array().ok_or("the attributes are not a list")?;
    pairs
        .iter()
        .map(|pair| match pair.as_array().map(Vec::as_slice) {
            Some([Value::String(name), Value::String(value)]) => {
                Ok(Attribute::new(name.clone(), value.clone()))
            }
            Some([Value::String(name), Value::Bool(true)]) => Ok(Attribute::flag(name.clone())),
            Some([Value::String(name), _]) => {
                Err(format!("the value of {name} is not a string or true"))
            }
            _ => Err("an attribute is not a name and value pair".to_string()),
        })
        .collect()
}

fn read_content(object: &Map<String, Value>) -> Result<Output, String> {
    let block = object
        .get("block")
        .and_then(Value::as_bool)
        .ok_or("a content node has no boolean block")?;
    let depth = match object.get("depth") {
        None => None,
        Some(depth) => Some(
            depth
                .as_u64()
                .and_then(|d| usize::try_from(d).ok())
                .ok_or("invalid content depth")?,
        ),
    };
    let nodes: Vec<Node> = object
        .get("nodes")
        .map(|nodes| crate::ast::owned::Wire::de(nodes).map_err(|e| e.to_string()))
        .transpose()?
        .ok_or("the nodes of a content node are not a list")?;
    Ok(Output::Content(Content {
        nodes,
        block,
        depth: depth.filter(|_| block),
        place: None,
        report: None,
    }))
}

const VOID_ELEMENTS: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track",
    "wbr",
];

const REFUSED_ELEMENTS: &[&str] = &[
    "animate",
    "applet",
    "base",
    "embed",
    "frame",
    "frameset",
    "iframe",
    "link",
    "meta",
    "noembed",
    "noframes",
    "noscript",
    "object",
    "plaintext",
    "script",
    "set",
    "style",
    "template",
    "title",
    "xmp",
];

pub(crate) fn is_void(name: &str) -> bool {
    VOID_ELEMENTS.iter().any(|v| v.eq_ignore_ascii_case(name))
}

fn element_name_ok(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes.next().is_some_and(|b| b.is_ascii_alphabetic())
        && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// C2-X-084, carve#7855: the first character may be `_`, matching C2-I-030 keys.
fn attribute_name_ok(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes
        .next()
        .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
        && bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b':' | b'-'))
}

/// C2-X-084: why the host cannot write `output`, or `Ok` when it can.
pub(crate) fn check(output: &Output, trusted_raw: bool) -> Result<(), String> {
    check_node(output, 1, trusted_raw)
}

fn check_node(output: &Output, depth: usize, trusted_raw: bool) -> Result<(), String> {
    if depth > MAX_OUTPUT_DEPTH {
        return Err(format!("output nested deeper than {MAX_OUTPUT_DEPTH}"));
    }
    match output {
        Output::Element(element) => check_element(element, depth, trusted_raw),
        Output::Text(_) => Ok(()),
        Output::Fragment(children) => children
            .iter()
            .try_for_each(|child| check_node(child, depth + 1, trusted_raw)),
        Output::Content(content) => check_content(content),
        Output::Raw(_) if trusted_raw => Ok(()),
        Output::Raw(_) => Err("a raw node from a renderer registered without trustedRaw".into()),
    }
}

fn check_element(element: &Element, depth: usize, trusted_raw: bool) -> Result<(), String> {
    let name = element.name.as_str();
    if !element_name_ok(name) {
        return Err(format!("invalid element name {name}"));
    }
    if REFUSED_ELEMENTS
        .iter()
        .any(|r| r.eq_ignore_ascii_case(name))
    {
        return Err(format!("the element {name} is refused"));
    }
    for (at, attribute) in element.attributes.iter().enumerate() {
        if !attribute_name_ok(&attribute.name) {
            return Err(format!("invalid attribute name {}", attribute.name));
        }
        if element
            .attributes
            .iter()
            .take(at)
            .any(|before| before.name.eq_ignore_ascii_case(&attribute.name))
        {
            return Err(format!("the attribute {} is written twice", attribute.name));
        }
    }
    if !element.children.is_empty() && is_void(name) {
        return Err(format!("the void element {name} has children"));
    }
    element
        .children
        .iter()
        .try_for_each(|child| check_node(child, depth + 1, trusted_raw))
}

fn check_content(content: &Content) -> Result<(), String> {
    // Each level indents every line by two spaces; past the output bound it is no layout.
    if content.depth.is_some_and(|depth| depth > MAX_OUTPUT_DEPTH) {
        return Err(format!("content indented deeper than {MAX_OUTPUT_DEPTH}"));
    }
    let role = if content.block {
        crate::api::info::BLOCK_TYPES
    } else {
        crate::api::info::INLINE_TYPES
    };
    match content
        .nodes
        .iter()
        .find(|node| !role.contains(&node.type_name()))
    {
        Some(_) if content.block => Err("a content node holds a node that is not a block".into()),
        Some(_) => Err("a content node holds a node that is not an inline".into()),
        None => Ok(()),
    }
}
