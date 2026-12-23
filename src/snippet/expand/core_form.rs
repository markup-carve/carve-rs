//! C2-X-022: a fallback holds core content only, so the copy of a snippet in one
//! holds the core form of each extension. The slot of the same node keeps the extension.

use super::owned::{
    Attrs, BlockExtension, Children, Div, InlineExtension, Metadata, Node, SlotMut, Span,
};
use crate::ast::ExtensionForm;

/// A copy for a fallback, and for each of its nodes the definition child it comes from.
pub(super) struct CoreCopy {
    pub(super) nodes: Vec<Node>,
    pub(super) from: Vec<usize>,
}

/// `nodes` with each extension in its core form.
pub(super) fn of(nodes: &[Node]) -> CoreCopy {
    let mut out = CoreCopy {
        nodes: Vec::with_capacity(nodes.len()),
        from: Vec::with_capacity(nodes.len()),
    };
    for (index, node) in nodes.iter().enumerate() {
        let mut lowered = Children::from(vec![node.clone()]);
        lower(&mut lowered);
        out.from.extend(lowered.iter().map(|_| index));
        out.nodes.extend(lowered);
    }
    out
}

fn is_extension(node: &Node) -> bool {
    matches!(node, Node::InlineExtension(_) | Node::BlockExtension(_))
}

fn lower(nodes: &mut Children) {
    while nodes.iter().any(is_extension) {
        *nodes = std::mem::take(nodes).into_iter().flat_map(form).collect();
    }
    nodes.iter_mut().for_each(lower_slots);
}

fn lower_slots(node: &mut Node) {
    node.for_each_slot_mut(&mut |slot| match slot {
        SlotMut::List(nodes) => lower(nodes),
        SlotMut::One(node) => lower_slots(node),
        SlotMut::Locator(locator) => lower(&mut locator.children),
        SlotMut::Metadata(metadata) => lower_metadata(metadata),
        SlotMut::Json(..) => {}
    });
}

/// The titles of a node; the other node lists of metadata belong to a document.
fn lower_metadata(metadata: &mut Metadata) {
    let bibliography = metadata.bibliography.as_mut();
    let [title, container] = bibliography.map_or([None, None], |b| {
        [b.title.as_mut(), b.container_title.as_mut()]
    });
    [metadata.title.as_mut(), metadata.subtitle.as_mut(), title, container]
        .into_iter()
        .flatten()
        .for_each(lower);
}

/// What stands for `node`: the span of an inline source form, or its fallback, in an
/// element where the node has attributes, a language or a direction (C2-X-035).
fn form(node: Node) -> Children {
    match node {
        Node::InlineExtension(ext) => inline_form(*ext),
        Node::BlockExtension(ext) => block_form(*ext),
        other => vec![other].into(),
    }
}

fn inline_form(mut ext: InlineExtension) -> Children {
    if !ext.name.contains('.') {
        let (name, children) = (ext.name.clone(), std::mem::take(&mut ext.children));
        return named_span(&name, ext, children);
    }
    let children = ext.fallback.take().unwrap_or_default();
    match ext.source.take() {
        Some(source) if source.form == ExtensionForm::Inline && !children.is_empty() => {
            named_span(&source.name, ext, children)
        }
        _ if is_bare(ext.attrs.as_deref()) && ext.lang.is_none() && ext.dir.is_none() => children,
        _ => span(ext, children),
    }
}

/// The span the renderer writes for an unqualified inline extension (C2-A-124, C2-H-076).
fn named_span(name: &str, mut ext: InlineExtension, children: Children) -> Children {
    let attrs = ext.attrs.get_or_insert_default();
    attrs.classes.insert(0, format!("ext-{name}"));
    span(ext, children)
}

fn span(ext: InlineExtension, children: Children) -> Children {
    vec![Node::Span(Box::new(Span {
        attrs: ext.attrs,
        children,
        lang: ext.lang,
        dir: ext.dir,
        ..Default::default()
    }))]
    .into()
}

fn block_form(ext: BlockExtension) -> Children {
    let bare = is_bare(ext.attrs.as_deref()) && ext.lang.is_none() && ext.dir.is_none();
    if bare || is_captioned_fence(&ext) {
        return ext.fallback;
    }
    vec![Node::Div(Box::new(Div {
        attrs: ext.attrs,
        children: ext.fallback,
        lang: ext.lang,
        dir: ext.dir,
        ..Default::default()
    }))]
    .into()
}

/// Whether an element with `attrs` would carry none: a copy has no id (C2-N-092).
fn is_bare(attrs: Option<&Attrs>) -> bool {
    attrs.is_none_or(|a| a.classes.is_empty() && a.key_values.is_empty())
}

/// C2-X-082, as `resolve::order::captioned_fence` tells it of an arena node.
fn is_captioned_fence(ext: &BlockExtension) -> bool {
    let claimed = ext.source.as_ref().map_or_else(
        || ext.children.is_empty() && ext.slots.is_none(),
        |source| source.form == ExtensionForm::Fence,
    );
    claimed && matches!(&*ext.fallback, [Node::CodeBlock(code)] if code.caption.is_some())
}
