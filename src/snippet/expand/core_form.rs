//! C2-X-022: a fallback holds core content only, so the copy of a snippet in one
//! holds the core form of each extension. The slot of the same node keeps the extension.

use super::owned::{
    Attrs, BlockExtension, Children, Div, ExtensionSlot, InlineExtension, Metadata, Node, SlotMut,
    Span,
};
use super::{Copy, copying};
use crate::ast::ExtensionForm;
use crate::write::{Definition, SourceScope};

/// The field of a [`Shape`] whose content is read from the source record.
const SOURCE: &str = "/source";

/// What the expanded tree defines, its included files too.
pub(super) fn scope(nodes: &[crate::ast::Node<'_>]) -> SourceScope {
    let defines = |node: &crate::ast::Node<'_>| Definition::of_arena(node).is_some();
    let found = crate::resolve::nodes_where(nodes, defines);
    SourceScope::new(found.into_iter().filter_map(Definition::of_arena))
}

/// `nodes` with each extension in its core form; `scope` is what the document defines.
pub(super) fn of(nodes: &[Node], scope: &SourceScope) -> Vec<Node> {
    let mut lowered = Children::from(nodes.to_vec());
    lower_lists(&mut lowered, &|nodes| forms(nodes, scope));
    lowered.into_iter().collect()
}

/// The list of an extension its core form holds, and the element around it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Shape {
    pub(crate) field: std::borrow::Cow<'static, str>,
    pub(crate) wrap: Wrap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wrap {
    Bare,
    /// The span the renderer writes for an unqualified inline extension (C2-A-124, C2-H-076).
    Named,
    /// An element with the attributes, language and direction of the node (C2-X-035).
    Plain,
}

/// The core form of an inline extension: its `ext-NAME` span or its own fallback.
pub(crate) fn inline_shape(ext: &InlineExtension) -> Shape {
    if !ext.name.contains('.') {
        return Shape { field: "/children".into(), wrap: Wrap::Named };
    }
    if keeps_only_source(ext) {
        return Shape { field: SOURCE.into(), wrap: Wrap::Named };
    }
    let filled = ext.fallback.as_ref().is_some_and(|list| !list.is_empty());
    // carve#8661: a text with no fallback, such as an index entry, reads as it is written there.
    if let Some(slot) = written_slot(ext).filter(|_| !filled) {
        return Shape { field: format!("/slots/{}", slot.name()).into(), wrap: Wrap::Named };
    }
    let inline = ext
        .source
        .as_ref()
        .is_some_and(|s| s.form == ExtensionForm::Inline && (filled || s.body.is_empty()));
    let bare = is_bare(ext.attrs.as_deref()) && ext.lang.is_none() && ext.dir.is_none();
    let wrap = match (inline, bare) {
        (true, _) => Wrap::Named,
        (false, true) => Wrap::Bare,
        (false, false) => Wrap::Plain,
    };
    Shape { field: "/fallback".into(), wrap }
}

/// Whether an inline-form extension holds its text in no node, as a wiki link or a citation does:
/// its fallback has another text (carve#8682).
fn keeps_only_source(ext: &InlineExtension) -> bool {
    let empty = ext.children.is_empty() && ext.slots.iter().flatten().next().is_none();
    let source = ext.source.as_ref();
    empty && source.is_some_and(|s| s.form == ExtensionForm::Inline && !s.body.is_empty())
}

/// The content of the inline source form of `ext` as a copy of it (C2-N-092).
fn source_content(ext: &InlineExtension, scope: &SourceScope) -> Option<Children> {
    let source = ext.source.as_ref()?;
    let text = format!(":{}[{}]", source.name, source.body);
    let mut tree = crate::write::parse_in_scope(&text, &scope.of_text(&text))?;
    // The places in `text` are none of the document.
    let mut pending = vec![&mut tree];
    while let Some(value) = pending.pop() {
        if value.is_array() {
            pending.extend(value.as_array_mut().into_iter().flatten());
        } else if let Some(fields) = value.as_object_mut() {
            fields.remove("pos");
            pending.extend(fields.values_mut());
        }
    }
    let [paragraph] = tree.get("children")?.as_array()?.as_slice() else {
        return None;
    };
    let [node] = paragraph.get("children")?.as_array()?.as_slice() else {
        return None;
    };
    let Node::InlineExtension(read) = copying::decode(Copy::default().node(node))? else {
        return None;
    };
    (read.name == source.name).then_some(read.children)
}

/// The one slot that holds the text of an inline-form extension, when it has a text.
fn written_slot(ext: &InlineExtension) -> Option<&ExtensionSlot> {
    let source = ext.source.as_ref()?;
    let mut slots = ext.slots.iter().flatten();
    let slot = slots.next()?;
    (source.form == ExtensionForm::Inline && !source.body.is_empty() && slots.next().is_none())
        .then_some(slot)
}

/// The core form of a block extension: its fallback, in a div where it has attributes.
pub(crate) fn block_shape(ext: &BlockExtension) -> Shape {
    let bare = is_bare(ext.attrs.as_deref()) && ext.lang.is_none() && ext.dir.is_none();
    let wrap = if bare || is_captioned_fence(ext) { Wrap::Bare } else { Wrap::Plain };
    Shape { field: "/fallback".into(), wrap }
}

pub(crate) fn is_extension(node: &Node) -> bool {
    matches!(node, Node::InlineExtension(_) | Node::BlockExtension(_))
}

/// The nodes of a list that holds an extension, each extension in its core form.
fn forms(mut nodes: Children, scope: &SourceScope) -> Children {
    while nodes.iter().any(is_extension) {
        nodes = nodes.into_iter().flat_map(|node| form(node, scope)).collect();
    }
    nodes
}

/// Rewrites with `core` each list at and below `nodes` that holds an extension.
pub(crate) fn lower_lists(nodes: &mut Children, core: &dyn Fn(Children) -> Children) {
    if nodes.iter().any(is_extension) {
        *nodes = core(std::mem::take(nodes));
    }
    for node in nodes {
        lower_slots(node, core);
    }
}

fn lower_slots(node: &mut Node, core: &dyn Fn(Children) -> Children) {
    node.for_each_slot_mut(&mut |slot| match slot {
        SlotMut::List(nodes) => lower_lists(nodes, core),
        SlotMut::One(node) => lower_slots(node, core),
        SlotMut::Locator(locator) => lower_lists(&mut locator.children, core),
        SlotMut::Metadata(metadata) => lower_metadata(metadata, core),
        SlotMut::Json(..) => {}
    });
}

/// The titles of a node; the other node lists of metadata belong to a document.
fn lower_metadata(metadata: &mut Metadata, core: &dyn Fn(Children) -> Children) {
    let bibliography = metadata.bibliography.as_mut();
    let [title, container] = bibliography.map_or([None, None], |b| {
        [b.title.as_mut(), b.container_title.as_mut()]
    });
    [metadata.title.as_mut(), metadata.subtitle.as_mut(), title, container]
        .into_iter()
        .flatten()
        .for_each(|nodes| lower_lists(nodes, core));
}

/// What stands for `node`.
fn form(node: Node, scope: &SourceScope) -> Children {
    match node {
        Node::InlineExtension(ext) => inline_form(*ext, scope),
        Node::BlockExtension(ext) => block_form(*ext),
        other => vec![other].into(),
    }
}

fn inline_form(mut ext: InlineExtension, scope: &SourceScope) -> Children {
    let Shape { field, wrap } = inline_shape(&ext);
    let read = (field == SOURCE).then(|| source_content(&ext, scope)).flatten();
    let name = match ext.source.take() {
        Some(source) if ext.name.contains('.') => source.name,
        _ => ext.name.clone(),
    };
    let children = match field.strip_prefix("/slots/") {
        Some(slot) => ext
            .slots
            .as_mut()
            .and_then(|slots| slots.get_mut(slot))
            .map(std::mem::take)
            .unwrap_or_default(),
        None if read.is_some() => read.unwrap_or_default(),
        None if ext.name.contains('.') => ext.fallback.take().unwrap_or_default(),
        None => std::mem::take(&mut ext.children),
    };
    match wrap {
        Wrap::Bare => return children,
        Wrap::Plain => {}
        Wrap::Named => {
            let attrs = ext.attrs.get_or_insert_default();
            attrs.classes.insert(0, format!("ext-{name}"));
        }
    }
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

fn block_form(mut ext: BlockExtension) -> Children {
    if is_captioned_fence(&ext) {
        move_block(&mut ext);
    }
    if block_shape(&ext).wrap == Wrap::Bare {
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

/// C2-X-082: the figure of a claimed fence takes the attributes, language and direction of the extension.
pub(crate) fn move_block(ext: &mut BlockExtension) {
    let Some(Node::CodeBlock(code)) = ext.fallback.iter_mut().next() else {
        return;
    };
    if ext.attrs.is_some() {
        code.attrs = ext.attrs.take();
    }
    if ext.lang.is_some() {
        code.lang = ext.lang.take();
    }
    if ext.dir.is_some() {
        code.dir = ext.dir.take();
    }
}

/// Whether an element with `attrs` would carry none: a copy has no id (C2-N-092).
fn is_bare(attrs: Option<&Attrs>) -> bool {
    attrs.is_none_or(|a| a.classes.is_empty() && a.key_values.is_empty())
}

/// C2-X-082, as `resolve::order::captioned_fence` tells it of an arena node.
pub(crate) fn is_captioned_fence(ext: &BlockExtension) -> bool {
    let claimed = ext.source.as_ref().map_or_else(
        || ext.children.is_empty() && ext.slots.is_none(),
        |source| source.form == ExtensionForm::Fence,
    );
    claimed && matches!(&*ext.fallback, [Node::CodeBlock(code)] if code.caption.is_some())
}
