//! The claim surface of a matcher: what a claimer receives and returns.

use super::Form;
use crate::api::Error;
use crate::api::ast::{BlockExtension, InlineExtension, Node};
use serde_json::{Map, Value};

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
    if depth > crate::resolve::WALK_CAP {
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
/// the canonical spelling of the body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ClaimSource<'a> {
    /// The source form.
    pub form: Form,
    /// The source name.
    pub name: &'a str,
    /// The body as the canonical writer spells it.
    pub body: &'a str,
    /// The plain text of the title of a div or fence.
    pub title: Option<&'a str>,
    /// The group label of a div or fence in a group.
    pub group_label: Option<&'a str>,
}

impl<'a> ClaimSource<'a> {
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
    /// The node as the tree JSON gives it.
    pub(crate) fn into_value(self) -> Result<Value, Error> {
        let node = match self {
            Self::Block(ext) => Node::BlockExtension(Box::new(ext)),
            Self::Inline(ext) => Node::InlineExtension(Box::new(ext)),
        };
        serde_json::to_value(node).map_err(|e| Error::option("extensions", e.to_string()))
    }

    /// The node of an extension JSON value; `None` for any other value.
    pub(crate) fn of_value(value: Value) -> Option<Self> {
        match serde_json::from_value(value).ok()? {
            Node::BlockExtension(ext) => Some(Self::Block(*ext)),
            Node::InlineExtension(ext) => Some(Self::Inline(*ext)),
            _ => None,
        }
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

    /// The claim as tree JSON; engine claimers make it directly.
    #[doc(hidden)]
    fn claim_json(&self, claim: &Claim<'_>) -> Result<Option<Value>, Error> {
        self.claim(claim)?.map(Claimed::into_value).transpose()
    }

    /// Whether the claimer is engine code whose nodes need no read-back.
    #[doc(hidden)]
    fn engine(&self) -> bool {
        false
    }

    /// The typed form of an engine claimer, which claims in the arena.
    #[doc(hidden)]
    fn typed(&self) -> Option<&super::Typed> {
        None
    }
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

impl Claimer for Engine {
    fn claim(&self, claim: &Claim<'_>) -> Result<Option<Claimed>, Error> {
        Ok((self.0)(claim).and_then(Claimed::of_value))
    }

    fn claim_json(&self, claim: &Claim<'_>) -> Result<Option<Value>, Error> {
        Ok((self.0)(claim))
    }

    fn engine(&self) -> bool {
        true
    }
}

/// An engine claimer with its typed form.
pub(crate) struct TypedEngine(
    pub(crate) fn(&Claim<'_>) -> Option<Value>,
    pub(crate) super::Typed,
);

impl Claimer for TypedEngine {
    fn claim(&self, claim: &Claim<'_>) -> Result<Option<Claimed>, Error> {
        Ok((self.0)(claim).and_then(Claimed::of_value))
    }

    fn claim_json(&self, claim: &Claim<'_>) -> Result<Option<Value>, Error> {
        Ok((self.0)(claim))
    }

    fn engine(&self) -> bool {
        true
    }

    fn typed(&self) -> Option<&super::Typed> {
        Some(&self.1)
    }
}
