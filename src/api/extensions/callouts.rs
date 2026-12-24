//! `codeCallouts` (carve-js#5068): a document transform (C2-X-053).

use super::{Bundle, core_fallback, declaration};
use crate::api::extension::ArenaRenderer;
use crate::api::extension::EngineTransform;
use crate::api::extension::engine_transform;
use crate::api::extension::places::{InPlace, PlaceRenderer, Places, needs_block, slot};
use crate::api::{
    Channel, DocumentTransform, Element, Error, Extension, Output, RenderContext, Tree,
};
use crate::ast::{
    self,
    owned::{self, Node},
};
use crate::html::NodeOrigin;
use serde_json::{Value, json};

const CODE: &str = "carve.codeCallouts.code";
const LIST: &str = "carve.codeCallouts.list";

/// A `<n>` that ends its line: the byte offset of `<` and the number.
fn marker(line: &str) -> Option<(usize, &str)> {
    let body = line.trim_end_matches([' ', '\t']).strip_suffix('>')?;
    let digits = body.len() - body.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let start = body.len() - digits;
    let open = start.checked_sub(1)?;
    let n = body.get(start..)?;
    (digits > 0 && body.get(open..start) == Some("<")).then_some((open, n))
}

/// A list line that starts with `<n> `: the number and the rest.
fn item(text: &str) -> Option<(&str, &str)> {
    let rest = text.strip_prefix('<')?;
    let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let after = rest.get(digits..)?.strip_prefix("> ")?;
    (digits > 0).then_some((rest.get(..digits)?, after))
}

fn is_list(node: &Node) -> bool {
    let Node::Paragraph(paragraph) = node else {
        return false;
    };
    if paragraph.role.is_some() || paragraph.caption.is_some() {
        return false;
    }
    let mut first = true;
    let mut count = 0;
    for child in &paragraph.children {
        match child {
            Node::SoftBreak(_) => first = true,
            Node::Text(text) if first && item(&text.value).is_some() => {
                first = false;
                count += 1;
            }
            _ if first => return false,
            _ => {}
        }
    }
    count > 0
}

fn code_node(block: &owned::CodeBlock) -> Node {
    let mut fallback = block.clone();
    fallback.attrs = None;
    fallback.lang = None;
    fallback.dir = None;
    Node::BlockExtension(Box::new(owned::BlockExtension {
        name: CODE.into(),
        version: "1".into(),
        attrs: block.attrs.clone(),
        lang: block.lang.clone(),
        dir: block.dir.clone(),
        pos: block.pos.clone(),
        payload: Some(vec![owned::ExtensionPayload::new(
            "text/plain",
            Value::from(&block.value),
        )]),
        props: block.syntax.as_ref().map(language_props),
        fallback: std::iter::once(Node::CodeBlock(Box::new(fallback))).collect(),
        ..Default::default()
    }))
}

fn list_node(paragraph: &owned::Paragraph) -> Node {
    let mut bare = paragraph.clone();
    bare.attrs = None;
    bare.lang = None;
    bare.dir = None;
    let mut fallback: owned::Children = std::iter::once(Node::Paragraph(Box::new(bare))).collect();
    core_fallback::lower(&mut fallback);
    Node::BlockExtension(Box::new(owned::BlockExtension {
        name: LIST.into(),
        version: "1".into(),
        attrs: paragraph.attrs.clone(),
        lang: paragraph.lang.clone(),
        dir: paragraph.dir.clone(),
        pos: paragraph.pos.clone(),
        slots: Some(
            [("lines", paragraph.children.clone())]
                .into_iter()
                .collect(),
        ),
        fallback,
        ..Default::default()
    }))
}

fn has_marker(node: &Node) -> bool {
    matches!(node, Node::CodeBlock(code) if code.value.split('\n').any(|line| marker(line).is_some()))
}

fn bind(nodes: &mut [Node]) {
    let mut at = 0;
    while let Some(node) = nodes.get_mut(at) {
        if has_marker(node) {
            if let Node::CodeBlock(code) = node {
                *node = code_node(code);
            }
            if let Some(next) = nodes.get_mut(at + 1).filter(|n| is_list(n)) {
                if let Node::Paragraph(paragraph) = next {
                    *next = list_node(paragraph);
                }
                at += 1;
            }
        }
        at += 1;
    }
}

struct Transform;

/// `props` of a callout code block.
fn language_props(language: impl Into<Value>) -> serde_json::Map<String, Value> {
    std::iter::once(("language".to_string(), language.into())).collect()
}

fn any_marker(nodes: &[Node], depth: usize) -> bool {
    if depth > crate::resolve::WALK_CAP {
        return false;
    }
    nodes.iter().any(|node| {
        has_marker(node)
            || node
                .children()
                .is_some_and(|children| any_marker(children, depth + 1))
            || match node {
                Node::BlockExtension(ext) => slots_have_marker(ext.slots.as_ref(), depth),
                Node::InlineExtension(ext) => slots_have_marker(ext.slots.as_ref(), depth),
                _ => false,
            }
    })
}

fn slots_have_marker(slots: Option<&owned::ExtensionSlots>, depth: usize) -> bool {
    slots
        .into_iter()
        .flatten()
        .any(|slot| any_marker(&slot.nodes, depth + 1))
}

fn bind_tree(nodes: &mut [Node], depth: usize) {
    if depth > crate::resolve::WALK_CAP {
        return;
    }
    bind(nodes);
    for node in nodes {
        if let Some(children) = node.children_mut() {
            bind_tree(children, depth + 1);
        }
        let slots = match node {
            Node::BlockExtension(ext) => ext.slots.as_mut(),
            Node::InlineExtension(ext) => ext.slots.as_mut(),
            _ => None,
        };
        for slot in slots.into_iter().flat_map(owned::ExtensionSlots::iter_mut) {
            bind_tree(&mut slot.nodes, depth + 1);
        }
    }
}

impl DocumentTransform for Transform {
    fn transform(&self, view: Tree) -> Result<Tree, Error> {
        if !any_marker(&view.document().children, 0) {
            return Ok(view);
        }
        let top = view.top.clone();
        let mut doc = view.into_document();
        self.transform_owned(&mut doc);
        Tree::from_owned(doc, top)
    }
}

impl EngineTransform for Transform {
    fn supports_owned(&self) -> bool {
        true
    }

    fn transform_owned(&self, doc: &mut owned::Document) {
        if !any_marker(&doc.children, 0) {
            return;
        }
        bind_tree(&mut doc.children, 0);
        doc.extensions = declared_owned(doc.extensions.as_deref());
    }

    // The binding reads code text and paragraph shapes, no resolution result.
    fn supports_parsed_arena(&self) -> bool {
        true
    }

    fn transform_parsed_arena<'a>(
        &self,
        doc: &mut crate::ast::Document<'a>,
        arena: &'a crate::Arena,
    ) {
        if !arena::any_marker(doc.children, 0) {
            return;
        }
        arena::bind_tree(doc.children, arena, 0);
        doc.extensions = declared(doc.extensions).map(|v| arena.json(v));
    }
}

/// The `extensions` of a document with the two callout extensions declared.
fn declared(extensions: Option<&Value>) -> Option<Value> {
    let mut declarations = json!({"extensions": extensions});
    crate::api::standard::declare_names(
        &mut declarations,
        &[(CODE, json!([])), (LIST, json!(["lines"]))],
    );
    declarations.get_mut("extensions").cloned()
}

fn declared_owned(
    extensions: Option<&[crate::api::ExtensionDeclaration]>,
) -> Option<Vec<crate::api::ExtensionDeclaration>> {
    let code = crate::api::ExtensionDeclaration::new(CODE, "1");
    let mut list = crate::api::ExtensionDeclaration::new(LIST, "1");
    list.slots.push("lines".into());
    super::declarations::merge(&[code, list], extensions)
}

/// The binding of the transform on a tree in an arena: a node it rewrites
/// is built as the owned binding builds it and copied into the arena.
mod arena {
    use super::{item, marker};
    use crate::ast::{ExtensionPayload, ExtensionSlot, Node};

    fn has_marker(node: &Node<'_>) -> bool {
        matches!(node, Node::CodeBlock(code) if code.value.split('\n').any(|line| marker(line).is_some()))
    }

    fn is_list(node: &Node<'_>) -> bool {
        let Node::Paragraph(paragraph) = node else {
            return false;
        };
        if paragraph.role.is_some() || paragraph.caption.is_some() {
            return false;
        }
        let mut first = true;
        let mut count = 0;
        for child in &*paragraph.children {
            match child {
                Node::SoftBreak(_) => first = true,
                Node::Text(text) if first && item(text.value).is_some() => {
                    first = false;
                    count += 1;
                }
                _ if first => return false,
                _ => {}
            }
        }
        count > 0
    }

    pub(super) fn any_marker(nodes: &[Node<'_>], depth: usize) -> bool {
        if depth > crate::resolve::WALK_CAP {
            return false;
        }
        nodes.iter().any(|node| {
            has_marker(node)
                || node
                    .children()
                    .is_some_and(|children| any_marker(children, depth + 1))
                || match node {
                    Node::BlockExtension(ext) => slots_have_marker(ext.slots.as_deref(), depth),
                    Node::InlineExtension(ext) => slots_have_marker(ext.slots.as_deref(), depth),
                    _ => false,
                }
        })
    }

    fn slots_have_marker(slots: Option<&[ExtensionSlot<'_>]>, depth: usize) -> bool {
        slots
            .into_iter()
            .flatten()
            .any(|slot| any_marker(slot.nodes, depth + 1))
    }

    /// [`super::code_node`] in the arena; the code block moves into the fallback.
    fn code_node<'a>(node: &mut Node<'a>, arena: &'a crate::Arena) {
        let Node::CodeBlock(code) = node else {
            return;
        };
        let ext = crate::ast::BlockExtension {
            name: super::CODE,
            version: "1",
            attrs: code.attrs,
            lang: code.lang,
            dir: code.dir,
            pos: code.pos,
            payload: Some(arena.slice(std::iter::once(ExtensionPayload {
                format: "text/plain",
                value: arena.json(code.value.into()),
            }))),
            props: code
                .syntax
                .map(|language| arena.map(&super::language_props(language))),
            ..Default::default()
        };
        let ext = arena.alloc(ext);
        ext.fallback = crate::api::extensions::moved_fallback(node, arena);
        *node = Node::BlockExtension(ext);
    }

    /// [`super::list_node`] in the arena; the paragraph moves into the fallback.
    fn list_node<'a>(node: &mut Node<'a>, arena: &'a crate::Arena) {
        let Node::Paragraph(paragraph) = node else {
            return;
        };
        let lines = crate::ast::owned_nodes(paragraph.children, &crate::owned_str::Texts::NONE);
        if super::core_fallback::holds_extension(&lines) {
            let mut core = lines.clone();
            super::core_fallback::lower(&mut core);
            paragraph.children = arena.nodes_from(&core);
        }
        let ext = crate::ast::BlockExtension {
            name: super::LIST,
            version: "1",
            attrs: paragraph.attrs,
            lang: paragraph.lang,
            dir: paragraph.dir,
            pos: paragraph.pos,
            slots: Some(arena.slice(std::iter::once(ExtensionSlot {
                name: "lines",
                nodes: arena.nodes_from(&lines),
            }))),
            ..Default::default()
        };
        let ext = arena.alloc(ext);
        ext.fallback = crate::api::extensions::moved_fallback(node, arena);
        *node = Node::BlockExtension(ext);
    }

    fn bind<'a>(nodes: &mut [Node<'a>], arena: &'a crate::Arena) {
        let mut at = 0;
        while let Some(node) = nodes.get_mut(at) {
            if has_marker(node) {
                code_node(node, arena);
                if let Some(next) = nodes.get_mut(at + 1).filter(|n| is_list(n)) {
                    list_node(next, arena);
                    at += 1;
                }
            }
            at += 1;
        }
    }

    pub(super) fn bind_tree<'a>(nodes: &mut [Node<'a>], arena: &'a crate::Arena, depth: usize) {
        if depth > crate::resolve::WALK_CAP {
            return;
        }
        bind(nodes, arena);
        for node in nodes {
            let slots = match node {
                Node::BlockExtension(ext) => ext.slots.is_some(),
                Node::InlineExtension(ext) => ext.slots.is_some(),
                _ => false,
            };
            if slots {
                // Nothing to bind in it: the owned binding would leave it as it is.
                if !any_marker(std::slice::from_ref(node), depth) {
                    continue;
                }
                // A node with slots binds as the owned tree does; its own
                // level is bound above, so `bind` finds nothing on it again.
                let mut one = vec![node.owned_in(arena)];
                super::bind_tree(&mut one, depth);
                if let Some(bound) = one.first() {
                    *node = bound.in_arena(arena);
                }
            } else if let Some(children) = node.children_mut() {
                bind_tree(children, arena, depth + 1);
            }
        }
    }
}

struct Code;

impl Code {
    fn line(line: &str) -> Output {
        let Some((at, n)) = marker(line) else {
            return Output::text(line);
        };
        let before = line.get(..at).unwrap_or("");
        let text = before.trim_end();
        Output::fragment([
            Output::text(text),
            Output::text(before.get(text.len()..).unwrap_or("")),
            Element::new("b")
                .with_attribute("class", "callout")
                .with_attribute("data-callout", n)
                .with_child(Output::text(n))
                .into(),
        ])
    }
}

impl ArenaRenderer for Code {
    fn render_owned(&self, node: &Node, cx: &RenderContext<'_>) -> Result<Output, Error> {
        let Node::BlockExtension(extension) = node else {
            return Err(Error::option(
                "renderer",
                "callout code needs a block extension",
            ));
        };
        let payload = extension
            .payload
            .as_ref()
            .and_then(|parts| parts.first())
            .and_then(|part| part.value.as_str())
            .unwrap_or("");
        let language = extension
            .props
            .as_ref()
            .and_then(|props| props.get("language"))
            .and_then(Value::as_str);
        let mut children = Vec::new();
        for (index, line) in payload.split('\n').enumerate() {
            if index > 0 {
                children.push(Output::text("\n"));
            }
            children.push(Self::line(line));
        }
        let mut code = Element::new("code").with_children(children);
        if let Some(language) = language {
            code = code.with_attribute("class", format!("language-{language}"));
        }
        Ok(Element::new("pre")
            .with_attributes(cx.attributes(node))
            .with_child(code)
            .into())
    }
}

struct List;

impl List {
    fn item<'n, 'a>(line: &'n [ast::Node<'a>], places: &Places<'n, 'a>) -> Option<Output> {
        let ast::Node::Text(first) = line.first()? else {
            return None;
        };
        let (number, text) = item(first.value)?;
        let marker = first.value.len() - text.len();
        Some(
            Element::new("li")
                .with_attribute("value", number)
                .with_child(places.inlines_cut(line, (marker, 0)))
                .into(),
        )
    }
}

impl PlaceRenderer for List {
    fn render<'n, 'a>(
        &self,
        node: &'n ast::Node<'a>,
        origin: &NodeOrigin<'_, '_>,
        places: &Places<'n, 'a>,
        cx: &RenderContext<'_>,
    ) -> Result<Output, Error> {
        needs_block(node, "callout list")?;
        let items = slot(node, "lines")
            .unwrap_or_default()
            .split(|child| matches!(child, ast::Node::SoftBreak(_)))
            .filter_map(|line| Self::item(line, places));
        let attrs = super::apparatus::output_attrs(&origin.shell(node), cx, &["callouts"], &[]);
        Ok(Element::new("ol")
            .with_attributes(attrs)
            .with_children(items)
            .into())
    }
}

/// The options of [`code_callouts`]; it takes none yet.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct CodeCalloutsOptions {}

/// `<n>` markers that end a code line become callout bubbles, and a
/// following `<n> text` paragraph their list. Both channels write the same
/// self-contained HTML (C2-X-052).
#[must_use]
pub fn code_callouts(_options: CodeCalloutsOptions) -> Bundle {
    Bundle {
        extensions: vec![
            Extension {
                trusted_raw: false,
                declaration: declaration(CODE, &[]),
                renderers: vec![
                    (Channel::Interactive, Box::new(Code)),
                    (Channel::BuildTime, Box::new(Code)),
                ],
                transform: Some(engine_transform(Box::new(Transform))),
            },
            Extension {
                trusted_raw: false,
                declaration: declaration(LIST, &["lines"]),
                renderers: vec![
                    (Channel::Interactive, Box::new(InPlace(List))),
                    (Channel::BuildTime, Box::new(InPlace(List))),
                ],
                transform: None,
            },
        ],
        host: super::HostFields::default(),
        matchers: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_transform_skips_fallback_and_metadata() {
        let code = json!({"type": "code_block", "value": "x <1>"});
        let outer = json!({
            "type": "block_extension", "name": "sample.outer", "version": "1",
            "children": [], "fallback": [code.clone()],
            "props": {"shadow": code.clone()},
            "slots": {"nested": [code]}
        });
        let mut nodes: Vec<Node> =
            vec![owned::from_value(outer).unwrap_or_else(|_| Node::Div(Box::default()))];
        bind_tree(&mut nodes, 0);
        let slots = owned::to_value(&nodes).unwrap_or_default();
        assert_eq!(
            slots.pointer("/0/fallback/0/type"),
            Some(&json!("code_block"))
        );
        assert_eq!(
            slots.pointer("/0/props/shadow/type"),
            Some(&json!("code_block"))
        );
        assert_eq!(
            slots.pointer("/0/slots/nested/0/type"),
            Some(&json!("block_extension"))
        );
    }
}
