//! The claim surface of a matcher: what a claimer receives and returns.

use super::Form;
use crate::api::Error;
use crate::api::ast::{BlockExtension, InlineExtension, Node};
use crate::write::SourceScope;
use serde_json::{Map, Value, json};

/// What a claimer receives: the core node and its source record.
#[non_exhaustive]
pub struct Claim<'a> {
    /// The source form this matcher claims.
    pub form: Form,
    /// The source name the matcher claims.
    pub name: &'a str,
    /// The claimed core node. Its positions are offsets in [`Claim::file`].
    pub node: &'a Node,
    /// The id of the included file the claimed node came from; `None` for
    /// the top file (C2-N-019).
    pub file: Option<&'a str>,
    /// The source record the claimed node carries (C2-X-024).
    pub source: ClaimSource<'a>,
    pub(crate) json: &'a Value,
    pub(crate) opener: &'a dyn Fn(Option<&str>, usize) -> Option<String>,
}

impl Claim<'_> {
    /// The source name of a fence or div: the claimed node or one in its
    /// body, including one an expanded include in the body holds.
    #[must_use]
    pub fn source_name(&self, node: &Node) -> Option<String> {
        match node {
            Node::CodeBlock(code) => code.syntax.as_ref().map(ToString::to_string),
            Node::Div(div) => {
                let at = div.pos.as_ref()?.start();
                let file = file_in(self.node, node, self.file.map(str::to_string), 0)
                    .unwrap_or_else(|| self.file.map(str::to_string));
                (self.opener)(file.as_deref(), at)
            }
            _ => None,
        }
    }
}

/// The source name of a JSON code block or div.
pub(crate) fn json_source_name(
    node: &Map<String, Value>,
    opener: &dyn Fn(Option<&str>, usize) -> Option<String>,
) -> Option<String> {
    match node.get("type").and_then(Value::as_str)? {
        "code_block" => node
            .get("syntax")
            .and_then(Value::as_str)
            .map(str::to_string),
        "div" => {
            let pos = node.get("pos")?;
            let at = usize::try_from(pos.get("startOffset")?.as_u64()?).ok()?;
            opener(pos.get("file").and_then(Value::as_str), at)
        }
        _ => None,
    }
}

/// The file of `target` found by identity below `node`, which belongs to
/// `file`: `Some(file)` when found, `None` when it is not there.
fn file_in(
    node: &Node,
    target: &Node,
    file: Option<String>,
    depth: usize,
) -> Option<Option<String>> {
    if std::ptr::eq(node, target) {
        return Some(file);
    }
    if depth > crate::resolve::VIEW_WALK_CAP {
        return None;
    }
    let inner = match node {
        Node::Include(include) if include.children.is_some() => {
            include.file.as_ref().map(ToString::to_string).or(file)
        }
        _ => file,
    };
    let mut found = None;
    node.for_each_child(&mut |child| {
        if found.is_none() {
            found = file_in(child, target, inner.clone(), depth + 1);
        }
    });
    found
}

/// The source record of a claim (C2-X-024): the form, the source name and
/// the canonical spelling of the body. It is the `source` the claimed
/// extension node carries.
pub type ClaimSource<'a> = crate::ast::ExtensionSource<'a>;

impl<'a> crate::ast::ExtensionSource<'a> {
    pub(crate) const fn blank(form: Form) -> Self {
        Self {
            form,
            name: "",
            body: "",
            title: None,
            group_label: None,
        }
    }

    pub(crate) fn of(form: Form, record: &'a Value) -> Self {
        let text = |key: &str| record.get(key).and_then(Value::as_str);
        Self {
            form,
            name: text("name").unwrap_or_default(),
            body: text("body").unwrap_or_default(),
            title: text("title"),
            group_label: text("groupLabel"),
        }
    }
}

/// The extension node a claimer makes, without `source`, `pos` and the
/// attributes of the core node, which the engine attaches.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Claimed {
    /// A `block_extension`, for a fence, div or leaf claim.
    Block(BlockExtension),
    /// An `inline_extension`, for an inline claim.
    Inline(InlineExtension),
}

impl Claimed {
    /// The node as the tree JSON gives it, or null if it nests deeper than any
    /// tree a reader takes: serialization recurses.
    pub(crate) fn into_value(self) -> Result<Value, Error> {
        let node = match self {
            Self::Block(ext) => Node::BlockExtension(Box::new(ext)),
            Self::Inline(ext) => Node::InlineExtension(Box::new(ext)),
        };
        if nests_deeper(&node, MAX_LEVELS) {
            discard(node);
            return Ok(Value::Null);
        }
        crate::ast::owned::to_value(&node).map_err(|e| Error::option("extensions", e.to_string()))
    }
}

/// C2-A-171: above the levels of a tree at both nesting limits, with the
/// nodes between them that neither limit counts.
const MAX_LEVELS: usize = 2 * crate::resolve::WALK_CAP;

/// Whether more than `left` nodes stand on one path below `node`, counted
/// again from each include (C2-N-015).
fn nests_deeper(node: &Node, left: usize) -> bool {
    let below = if matches!(node, Node::Include(_)) {
        Some(MAX_LEVELS)
    } else {
        left.checked_sub(1)
    };
    let mut deeper = false;
    node.for_each_child(&mut |child| {
        deeper = deeper || below.is_none_or(|left| nests_deeper(child, left));
    });
    deeper
}

/// Drops `node` without recursion, however deep it nests.
fn discard(node: Node) {
    let mut pending = vec![node];
    while let Some(mut node) = pending.pop() {
        node.for_each_child_mut(&mut |child| {
            pending.push(std::mem::replace(child, Node::Text(Box::default())));
        });
    }
}

/// Host code that turns a claim into an extension node, or declines it.
pub trait Claimer: Send + Sync {
    /// The extension node, named and versioned as the matcher's extension
    /// declares it; `None` keeps the core node.
    ///
    /// # Errors
    ///
    /// Any error; the core node stays and `extension-transform-failed` is
    /// reported.
    fn claim(&self, claim: &Claim<'_>) -> Result<Option<Claimed>, Error>;
}

impl<F> Claimer for F
where
    F: Fn(&Claim<'_>) -> Option<Claimed> + Send + Sync,
{
    fn claim(&self, claim: &Claim<'_>) -> Result<Option<Claimed>, Error> {
        Ok(self(claim))
    }
}

/// A claimer of this crate's standard extensions, which builds tree JSON.
pub(crate) struct Engine(pub(crate) fn(&Claim<'_>) -> Option<Value>);

/// An engine claimer with its typed form.
pub(crate) struct TypedEngine(
    pub(crate) fn(&Claim<'_>) -> Option<Value>,
    pub(crate) super::Typed,
);

/// The claimer of a matcher: host code, or an engine claimer, whose nodes
/// need no read-back (C2-X-031).
pub(crate) enum ClaimerSlot {
    Host(Box<dyn Claimer>),
    Engine(Engine),
    Typed(TypedEngine),
}

impl ClaimerSlot {
    /// The claim as tree JSON; engine claimers make it directly.
    pub(crate) fn claim_json(&self, claim: &Claim<'_>) -> Result<Option<Value>, Error> {
        match self {
            Self::Host(host) => host.claim(claim)?.map(Claimed::into_value).transpose(),
            Self::Engine(Engine(json)) | Self::Typed(TypedEngine(json, _)) => Ok(json(claim)),
        }
    }

    /// Whether the claimer is engine code whose nodes need no read-back.
    pub(crate) const fn engine(&self) -> bool {
        !matches!(self, Self::Host(_))
    }

    /// The typed form of an engine claimer, which claims in the arena.
    pub(crate) const fn typed(&self) -> Option<&super::Typed> {
        match self {
            Self::Typed(TypedEngine(_, typed)) => Some(typed),
            _ => None,
        }
    }
}

/// A matcher: the source form and name it claims, and the extension its
/// claims produce.
#[non_exhaustive]
pub struct Matcher {
    pub(crate) extension: String,
    pub(crate) form: Form,
    pub(crate) name: String,
    pub(crate) claimer: ClaimerSlot,
}

impl Matcher {
    /// A matcher with its source form, name, and claimer.
    #[must_use]
    pub fn new(
        extension: impl Into<String>,
        form: Form,
        name: impl Into<String>,
        claimer: impl Claimer + 'static,
    ) -> Self {
        Self {
            extension: extension.into(),
            form,
            name: name.into(),
            claimer: ClaimerSlot::Host(Box::new(claimer)),
        }
    }

    /// The qualified name of the extension the claim produces.
    #[must_use]
    pub fn extension(&self) -> &str {
        &self.extension
    }

    /// The source form this matcher claims.
    #[must_use]
    pub const fn form(&self) -> Form {
        self.form
    }

    /// The source name this matcher claims.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }
}

impl std::fmt::Debug for Matcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Matcher")
            .field("extension", &self.extension)
            .field("form", &self.form)
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

/// The core node moved out of `node` without its attributes, as the one
/// fallback block of a claim (C2-X-035).
pub(crate) fn moved_fallback<'a>(
    node: &mut crate::ast::Node<'a>,
    arena: &'a crate::Arena,
) -> &'a mut [crate::ast::Node<'a>] {
    let placeholder =
        crate::ast::Node::ThematicBreak(arena.alloc(crate::ast::ThematicBreak::default()));
    let mut core = std::mem::replace(node, placeholder);
    match &mut core {
        crate::ast::Node::CodeBlock(code) => {
            code.attrs = None;
            code.lang = None;
            code.dir = None;
        }
        crate::ast::Node::Paragraph(paragraph) => {
            paragraph.attrs = None;
            paragraph.lang = None;
            paragraph.dir = None;
        }
        _ => {}
    }
    arena.one(core)
}

/// The source record of a claimed node that is no div.
pub(super) fn source_record(
    form: Form,
    name: &str,
    map: &Map<String, Value>,
    scope: &SourceScope,
) -> Option<Value> {
    match form {
        Form::Div => None,
        Form::Inline => Some(json!({
            "form": "inline",
            "name": name,
            "body": crate::api::standard::inline_body(map, name, scope)?,
        })),
        Form::Leaf => Some(json!({
            "form": "leaf",
            "name": name,
            "body": crate::api::standard::leaf_body(map, name, scope)?,
        })),
        Form::Fence => {
            let mut source = Map::new();
            source.insert("form".into(), "fence".into());
            source.insert("name".into(), name.into());
            source.insert(
                "body".into(),
                map.get("value").cloned().unwrap_or_else(|| "".into()),
            );
            if let Some(title) = map.get("title").and_then(Value::as_array) {
                source.insert(
                    "title".into(),
                    crate::api::standard::plain_text(title).into(),
                );
            }
            if let Some(label) = map.get("groupLabel") {
                source.insert("groupLabel".into(), label.clone());
            }
            Some(Value::Object(source))
        }
    }
}

/// [`source_record`] of a claimed fence.
pub(super) fn typed_fence_source(
    name: &str,
    code: &crate::ast::CodeBlock<'_>,
) -> Result<Value, Error> {
    let mut source = Map::new();
    source.insert("form".into(), "fence".into());
    source.insert("name".into(), name.into());
    source.insert("body".into(), code.value.into());
    if let Some(title) = &code.title {
        let title = serde_json::to_value(&**title)
            .map_err(|e| Error::option("extensions", e.to_string()))?;
        let title = title.as_array().map_or(&[][..], Vec::as_slice);
        source.insert(
            "title".into(),
            crate::api::standard::plain_text(title).into(),
        );
    }
    if let Some(label) = code.group_label {
        source.insert("groupLabel".into(), label.into());
    }
    Ok(Value::Object(source))
}
