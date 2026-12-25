//! C2-X-022: the core content that a document transform puts in a fallback. Each extension becomes
//! the core nodes that render as it does without a renderer (C2-X-035).

use super::semantic_span::SEMANTIC_SPAN_KEYS;
use crate::ast::owned::{Attrs, BlockExtension, Children, Div, InlineExtension, Node, Span, Text};
use crate::snippet::expand::core_form::{
    is_captioned_fence, is_extension, lower_lists, move_block,
};

/// Gives each extension at and below `nodes` in its core form.
pub(super) fn lower(nodes: &mut Children) {
    lower_lists(nodes, &core_list);
}

pub(super) fn holds_extension(nodes: &[Node]) -> bool {
    nodes.iter().any(|node| {
        let mut found = is_extension(node);
        node.for_each_child(&mut |child| {
            found = found || holds_extension(std::slice::from_ref(child));
        });
        found
    })
}

fn core_list(nodes: Children) -> Children {
    let mut out = Children::new();
    let mut inline = false;
    let mut pending: Vec<Node> = nodes.into_iter().rev().collect();
    while let Some(node) = pending.pop() {
        let core = match node {
            Node::InlineExtension(ext) => {
                inline = true;
                core_inline(*ext)
            }
            Node::BlockExtension(ext) => core_block(*ext),
            other => {
                out.push(other);
                continue;
            }
        };
        pending.extend(core.into_iter().rev());
    }
    // A paragraph that held an extension is written with its attributes, one without content is not.
    if inline && out.iter().all(is_unseen) {
        out.push(Node::Text(Box::<Text>::default()));
    }
    out
}

const fn is_unseen(node: &Node) -> bool {
    matches!(
        node,
        Node::Comment(_) | Node::SoftBreak(_) | Node::HardBreak(_)
    )
}

fn core_inline(mut ext: InlineExtension) -> Children {
    let children = if ext.name.contains('.') {
        let children = ext.fallback.take().unwrap_or(ext.children);
        if !carries(
            ext.attrs.as_deref(),
            ext.lang.is_some() || ext.dir.is_some(),
        ) {
            return children;
        }
        children
    } else {
        let attrs = ext.attrs.get_or_insert_default();
        attrs.classes.insert(0, format!("ext-{}", ext.name));
        ext.children
    };
    if let Some(attrs) = &mut ext.attrs {
        plain_keys(attrs);
    }
    one(Node::Span(Box::new(Span {
        attrs: ext.attrs,
        children,
        lang: ext.lang,
        dir: ext.dir,
        pos: ext.pos,
        ..Default::default()
    })))
}

fn core_block(mut ext: BlockExtension) -> Children {
    if is_captioned_fence(&ext) {
        move_block(&mut ext);
        return ext.fallback;
    }
    if !carries(
        ext.attrs.as_deref(),
        ext.lang.is_some() || ext.dir.is_some(),
    ) {
        return ext.fallback;
    }
    one(Node::Div(Box::new(Div {
        attrs: ext.attrs,
        children: ext.fallback,
        lang: ext.lang,
        dir: ext.dir,
        pos: ext.pos,
        ..Default::default()
    })))
}

fn one(node: Node) -> Children {
    std::iter::once(node).collect()
}

/// A span reads a semantic key such as `abbr` as an element, an extension as an attribute. The key
/// is case-sensitive and an HTML attribute name is not, so the uppercase key stays an attribute.
fn plain_keys(attrs: &mut Attrs) {
    for (key, _) in &mut attrs.key_values {
        if SEMANTIC_SPAN_KEYS
            .keys()
            .iter()
            .any(|(name, _)| name == key)
        {
            key.make_ascii_uppercase();
        }
    }
}

/// C2-X-035: an attribute that the renderer drops counts, as does an empty `lang`.
fn carries(attrs: Option<&Attrs>, locale: bool) -> bool {
    locale
        || attrs.is_some_and(|attrs| {
            attrs.id.is_some() || !attrs.classes.is_empty() || !attrs.key_values.is_empty()
        })
}
