//! Mutable normalization of an owned AST before the Carve writer reads it.

#[path = "owned_empty_pair.rs"]
mod empty_pair;
#[path = "owned_line_comments.rs"]
mod line_comments;
pub(crate) use line_comments::strip_line_comments;

use super::super::{
    Coalesced, Entry, JsonFacts, Value, facts, loss_entry, table,
    trim::{self, Behind, LineEnds, PathMap, TrimmedText},
};
use crate::ast::owned::{
    Attrs, Children, CitationLocator, Document, ExtensionPayload, ExtensionSlots, Node,
};
use crate::view::V;
use empty_pair::is_empty_pair;
use std::collections::HashMap;

trait Visit {
    fn attrs(&mut self, attrs: Option<&mut Attrs>, path: &str);
    fn json(&mut self, _: &mut Value, _: &str, _: &str) {}
    fn locator(&mut self, value: &mut CitationLocator, path: &str) {
        crate::ast::owned::with_typed_json_mut(value, |json| self.json(json, path, "citation"));
    }
    fn list(&mut self, nodes: &mut Children, path: &str);
    fn one(&mut self, node: &mut Node, path: &str) {
        self.node(node, path);
    }
    fn node(&mut self, node: &mut Node, path: &str) {
        visit_fields(node, path, self);
    }
}

struct NodeWalk<'a> {
    visit: &'a mut dyn FnMut(&mut Node, &str) -> bool,
    done: bool,
}

impl Visit for NodeWalk<'_> {
    fn attrs(&mut self, _: Option<&mut Attrs>, _: &str) {}

    fn locator(&mut self, value: &mut CitationLocator, path: &str) {
        self.list(&mut value.children, &format!("{path}/children"));
    }

    fn list(&mut self, nodes: &mut Children, path: &str) {
        for (index, node) in nodes.iter_mut().enumerate() {
            if self.done {
                break;
            }
            self.node(node, &format!("{path}/{index}"));
        }
    }

    fn node(&mut self, node: &mut Node, path: &str) {
        if self.done {
            return;
        }
        self.done = (self.visit)(node, path);
        if !self.done {
            visit_fields(node, path, self);
        }
    }
}

/// Visit every typed node-bearing slot in source order, stopping when requested.
pub(crate) fn for_each_owned_node_mut(
    doc: &mut Document,
    visit: &mut dyn FnMut(&mut Node, &str) -> bool,
) {
    NodeWalk { visit, done: false }.list(&mut doc.children, "/children");
}

struct ReadWalk<'a> {
    visit: &'a mut dyn FnMut(&Node, &str) -> bool,
    done: bool,
}

impl ReadWalk<'_> {
    fn list(&mut self, nodes: &Children, path: &str) {
        for (index, node) in nodes.iter().enumerate() {
            if self.done {
                break;
            }
            self.node(node, &format!("{path}/{index}"));
        }
    }

    fn node(&mut self, node: &Node, path: &str) {
        if self.done {
            return;
        }
        self.done = (self.visit)(node, path);
        if !self.done {
            read_fields(node, path, self);
        }
    }
}

/// Visit typed node-bearing slots without copying the supplied document.
pub(crate) fn for_each_owned_node(doc: &Document, visit: &mut dyn FnMut(&Node, &str) -> bool) {
    ReadWalk { visit, done: false }.list(&doc.children, "/children");
}

fn read_slots(node: &Node, path: &str, visitor: &mut ReadWalk<'_>) {
    let slots = match node {
        Node::BlockExtension(extension) => extension.slots.as_ref(),
        Node::InlineExtension(extension) => extension.slots.as_ref(),
        _ => None,
    };
    for slot in slots.into_iter().flatten() {
        let name = slot.name.replace('~', "~0").replace('/', "~1");
        visitor.list(&slot.nodes, &format!("{path}/slots/{name}"));
    }
}

macro_rules! read_field {
    ($visitor:ident, $node:ident, $path:ident, $field:ident, list) => {
        $visitor.list(&$node.$field, &format!("{}/{}", $path, field_name!($field)));
    };
    ($visitor:ident, $node:ident, $path:ident, $field:ident, optional_list) => {
        if let Some(nodes) = &$node.$field {
            $visitor.list(nodes, &format!("{}/{}", $path, field_name!($field)));
        }
    };
    ($visitor:ident, $node:ident, $path:ident, $field:ident, one) => {
        if let Some(node) = &$node.$field {
            $visitor.node(node, &format!("{}/{}", $path, field_name!($field)));
        }
    };
}

macro_rules! read_variants {
    ($node:ident, $path:ident, $visitor:ident; $( $variant:ident { $( $field:ident : $kind:ident ),* } ),* $(,)?) => {
        match $node {
            $( Node::$variant(n) => {
                let _ = n;
                $( read_field!($visitor, n, $path, $field, $kind); )*
            } ),*,
            Node::SnippetUse(_) => {}
        }
    };
}

macro_rules! field_name {
    (long_description) => {
        "longDescription"
    };
    ($field:ident) => {
        stringify!($field)
    };
}

macro_rules! visit_field {
    ($visitor:ident, $node:ident, $path:ident, $field:ident, list) => {
        $visitor.list(
            &mut $node.$field,
            &format!("{}/{}", $path, field_name!($field)),
        );
    };
    ($visitor:ident, $node:ident, $path:ident, $field:ident, optional_list) => {
        if let Some(nodes) = &mut $node.$field {
            $visitor.list(nodes, &format!("{}/{}", $path, field_name!($field)));
        }
    };
    ($visitor:ident, $node:ident, $path:ident, $field:ident, one) => {
        if let Some(node) = &mut $node.$field {
            $visitor.one(node, &format!("{}/{}", $path, field_name!($field)));
        }
    };
}

macro_rules! visit_variants {
    ($node:ident, $path:ident, $visitor:ident; $( $variant:ident { $( $field:ident : $kind:ident ),* } ),* $(,)?) => {
        let owner = $node.type_name();
        match $node {
            $( Node::$variant(n) => {
                $visitor.attrs(n.attrs.as_deref_mut(), $path);
                if let Some(value) = n.data.as_deref_mut() {
                    $visitor.json(value, &format!("{}/data", $path), owner);
                }
                if let Some(value) = n.metadata.as_deref_mut() {
                    crate::ast::owned::with_typed_json_mut(value, |json| {
                        $visitor.json(json, &format!("{}/metadata", $path), owner);
                    });
                }
                $( visit_field!($visitor, n, $path, $field, $kind); )*
            } ),*,
            Node::SnippetUse(n) => {
                if let Some(value) = n.data.as_deref_mut() {
                    $visitor.json(value, &format!("{}/data", $path), "snippet_use");
                }
            }
        }
    };
}

macro_rules! define_visit_fields {
    ($($fields:tt)*) => {
        fn visit_fields<V: Visit + ?Sized>(node: &mut Node, path: &str, visitor: &mut V) {
            visit_opaque_fields(node, path, visitor);
            visit_variants!(node, path, visitor; $($fields)*);
        }

        fn read_fields(node: &Node, path: &str, visitor: &mut ReadWalk<'_>) {
            read_slots(node, path, visitor);
            read_variants!(node, path, visitor; $($fields)*);
        }
    };
}

define_visit_fields!(
    Abbreviation {},
    AbbreviationDef {},
    Admonition {
        title: optional_list,
        children: list
    },
    Autolink {},
    BlockExtension {
        children: list,
        fallback: list
    },
    BlockQuote {
        children: list,
        caption: one
    },
    Caption {
        children: list,
        short: optional_list
    },
    CaptionNumber {},
    CellParagraph { children: list },
    Citation {
        prefix: optional_list,
        suffix: optional_list
    },
    CitationDefinition { children: list },
    CitationGroup { children: list },
    Code {},
    CodeBlock {
        title: optional_list,
        caption: one
    },
    Comment {},
    CriticComment {},
    DefinitionDescription { children: list },
    DefinitionList { children: list },
    DefinitionTerm { children: list },
    Delete { children: list },
    Directive {
        title: optional_list,
        children: list
    },
    Div {
        title: optional_list,
        children: list
    },
    Document { children: list },
    Emphasis { children: list },
    FigureGroup {
        children: list,
        caption: one
    },
    Footnote { children: list },
    FootnoteRef {},
    Frontmatter {},
    HardBreak {},
    Heading { children: list },
    Highlight { children: list },
    Image {
        long_description: optional_list
    },
    Include {
        children: optional_list,
        caption: one
    },
    InlineExtension {
        children: list,
        fallback: optional_list
    },
    InlineFootnote { children: list },
    Insert { children: list },
    LeafExtension { children: list },
    Line { children: list },
    LineBlock { children: list },
    Link { children: list },
    LinkReferenceDefinition {},
    List { children: list },
    ListItem { children: list },
    LiteralInline {},
    Math {},
    Mention {},
    NonBreakingSpace {},
    Paragraph {
        children: list,
        caption: one
    },
    RawBlock {},
    RawInline {},
    Ruby { pairs: list },
    RubyPair {
        annotation: list,
        base: list
    },
    Section { children: list },
    SmallCaps { children: list },
    SmartPunctuation {},
    SnippetDefinition { children: list },
    SoftBreak {},
    Span { children: list },
    Strike { children: list },
    Strong { children: list },
    Subscript { children: list },
    Superscript { children: list },
    Symbol {},
    Table {
        children: list,
        caption: one,
        columns: list
    },
    TableBody { children: list },
    TableCell { children: list },
    TableColumn {},
    TableFoot { children: list },
    TableHead { children: list },
    TableRow { children: list },
    Tag {},
    Text {},
    ThematicBreak {},
    Underline { children: list },
    Xref {},
);

fn visit_opaque_fields<V: Visit + ?Sized>(node: &mut Node, path: &str, visitor: &mut V) {
    let owner = node.type_name();
    let mut visit = |field: &str, value: Option<&mut Value>| {
        if let Some(value) = value {
            visitor.json(value, &format!("{path}/{field}"), owner);
        }
    };
    match node {
        Node::BlockExtension(n) => {
            visit_extension(&mut n.payload, &mut n.props, &mut visit);
            visit_slots(n.slots.as_mut(), path, visitor);
        }
        Node::InlineExtension(n) => {
            visit_extension(&mut n.payload, &mut n.props, &mut visit);
            visit_slots(n.slots.as_mut(), path, visitor);
        }
        Node::Citation(n) => {
            if let Some(value) = n.locator.as_mut() {
                visitor.locator(value, &format!("{path}/locator"));
            }
        }
        Node::Include(n) => {
            if let Some(value) = n.options.as_mut() {
                crate::ast::owned::with_typed_json_mut(value, |json| visit("options", Some(json)));
            }
        }
        Node::Document(n) => {
            if let Some(value) = n.extensions.as_mut() {
                crate::ast::owned::with_typed_json_mut(value, |json| {
                    visit("extensions", Some(json));
                });
            }
            if let Some(value) = n.resources.as_mut() {
                crate::ast::owned::with_typed_json_mut(value, |json| {
                    visit("resources", Some(json));
                });
            }
        }
        _ => {}
    }
}

/// The free JSON of an extension node: its payload values and props.
fn visit_extension(
    payload: &mut Option<Vec<ExtensionPayload>>,
    props: &mut Option<serde_json::Map<String, Value>>,
    visit: &mut dyn FnMut(&str, Option<&mut Value>),
) {
    for (index, entry) in payload.iter_mut().flatten().enumerate() {
        visit(&format!("payload/{index}/value"), Some(&mut entry.value));
    }
    if let Some(map) = props {
        let mut value = Value::Object(std::mem::take(map));
        visit("props", Some(&mut value));
        if let Value::Object(visited) = value {
            *map = visited;
        }
    }
}

fn visit_slots<V: Visit + ?Sized>(slots: Option<&mut ExtensionSlots>, path: &str, visitor: &mut V) {
    for slot in slots.into_iter().flat_map(ExtensionSlots::iter_mut) {
        let name = slot.name.replace('~', "~0").replace('/', "~1");
        visitor.list(&mut slot.nodes, &format!("{path}/slots/{name}"));
    }
}

pub(super) fn normalize(doc: &mut Document) -> (Coalesced, Vec<Entry>) {
    let mut coalesced = Coalescer {
        kept: HashMap::new(),
        offsets: HashMap::new(),
    };
    coalesced.attrs(doc.attrs.as_deref_mut(), "");
    visit_document_json(doc, &mut coalesced);
    coalesced.list(&mut doc.children, "/children");
    let paths = Coalesced {
        kept: coalesced.kept,
        offsets: coalesced.offsets,
    };
    let mut attributes = AttributeLines { losses: Vec::new() };
    attributes.attrs(doc.attrs.as_deref_mut(), "");
    visit_document_json(doc, &mut attributes);
    attributes.list(&mut doc.children, "/children");
    (paths, attributes.losses)
}

/// Trim line-end spaces on the owned tree and retain original pointer indexes.
pub(super) fn trim(doc: &mut Document, layout: Option<&[facts::Entry]>) -> PathMap {
    let mut visitor = Trimmer {
        layout,
        paths: PathMap::default(),
        content: Content::default(),
        skip: None,
        line_ends: LineEnds::Text,
    };
    visit_document_json(doc, &mut visitor);
    visitor.list(&mut doc.children, "/children");
    visitor.paths
}

fn visit_document_json<V: Visit>(doc: &mut Document, visitor: &mut V) {
    if let Some(value) = doc.data.as_deref_mut() {
        visitor.json(value, "/data", "document");
    }
    if let Some(value) = doc.metadata.as_deref_mut() {
        crate::ast::owned::with_typed_json_mut(value, |json| {
            visitor.json(json, "/metadata", "document");
        });
    }
    if let Some(value) = doc.extensions.as_mut() {
        crate::ast::owned::with_typed_json_mut(value, |json| {
            visitor.json(json, "/extensions", "document");
        });
    }
    if let Some(value) = doc.resources.as_mut() {
        crate::ast::owned::with_typed_json_mut(value, |json| {
            visitor.json(json, "/resources", "document");
        });
    }
}

struct Coalescer {
    kept: HashMap<String, Vec<usize>>,
    offsets: HashMap<String, usize>,
}

fn plain_text(node: &Node) -> Option<&str> {
    let Node::Text(text) = node else { return None };
    (text.attrs.is_none()
        && text.data.is_none()
        && text.dir.is_none()
        && text.lang.is_none()
        && text.metadata.is_none()
        && text.pos.is_none()
        && text.segments.is_none())
    .then_some(text.value.as_str())
}

impl Coalescer {
    fn coalesce_list(&mut self, nodes: &mut Children, path: &str) {
        let len = nodes.len();
        let mut retained = Children::with_capacity(len);
        let mut kept = Vec::with_capacity(len);
        let mut source = std::mem::take(nodes).into_iter().enumerate().peekable();
        while let Some((index, mut node)) = source.next() {
            if let Some(first) = plain_text(&node) {
                let mut joined = first.to_string();
                while source
                    .peek()
                    .and_then(|(_, next)| plain_text(next))
                    .is_some()
                {
                    if let Some((next_index, next)) = source.next()
                        && let Some(piece) = plain_text(&next)
                    {
                        self.offsets
                            .insert(format!("{path}/{next_index}"), joined.len());
                        joined.push_str(piece);
                    }
                }
                if let Node::Text(text) = &mut node {
                    text.value = joined.into();
                }
            }
            kept.push(index);
            retained.push(node);
        }
        if kept.len() != len {
            self.kept.insert(path.to_string(), kept);
        }
        *nodes = retained;
    }
}

impl Visit for Coalescer {
    fn attrs(&mut self, _: Option<&mut Attrs>, _: &str) {}

    fn json(&mut self, value: &mut Value, path: &str, _: &str) {
        super::super::coalesce_plain_text(value, path, &mut self.kept, &mut self.offsets);
    }

    fn list(&mut self, nodes: &mut Children, path: &str) {
        for (index, node) in nodes.iter_mut().enumerate() {
            self.node(node, &format!("{path}/{index}"));
        }
        self.coalesce_list(nodes, path);
    }

    fn node(&mut self, node: &mut Node, path: &str) {
        let saved = table_snapshot(node);
        visit_fields(node, path, self);
        if let Some((original, before)) = saved
            && before != table_is_delimited(node, None)
        {
            *node = original;
            let prefix = format!("{path}/");
            self.kept
                .retain(|at, _| at != path && !at.starts_with(&prefix));
            self.offsets
                .retain(|at, _| at != path && !at.starts_with(&prefix));
        }
    }
}

fn table_snapshot(node: &Node) -> Option<(Node, bool)> {
    if !matches!(node, Node::Table(_)) {
        return None;
    }
    let arena = crate::Arena::new();
    let arena_node = node.in_arena(&arena);
    let view = V::Node(&arena_node);
    JsonFacts::of_view(view)
        .adjacent_plain_text
        .then(|| (node.clone(), table::writes_delimited(view, None)))
}

fn table_is_delimited(node: &Node, recorded: Option<&str>) -> bool {
    let arena = crate::Arena::new();
    let arena_node = node.in_arena(&arena);
    table::writes_delimited(V::Node(&arena_node), recorded)
}

struct AttributeLines {
    losses: Vec<Entry>,
}

impl Visit for AttributeLines {
    fn attrs(&mut self, attrs: Option<&mut Attrs>, path: &str) {
        let Some(attrs) = attrs else { return };
        for (index, (_, value)) in attrs.key_values.iter_mut().enumerate() {
            if value.contains('\n') {
                *value = value.replace('\n', " ");
                self.losses.push(loss_entry(
                    "field-unspellable",
                    "Carve source cannot spell a line feed in an attribute value".into(),
                    format!("{path}/attrs/keyValues/{index}/1"),
                    None,
                ));
            }
        }
    }

    fn json(&mut self, value: &mut Value, path: &str, _: &str) {
        super::super::replace_attribute_lines(value, path, &mut self.losses);
    }

    fn list(&mut self, nodes: &mut Children, path: &str) {
        for (index, node) in nodes.iter_mut().enumerate() {
            self.node(node, &format!("{path}/{index}"));
        }
    }
}

struct Trimmer<'a> {
    layout: Option<&'a [facts::Entry]>,
    paths: PathMap,
    content: Content,
    skip: Option<String>,
    line_ends: LineEnds,
}

/// The slot of the node being visited whose content can end a source line.
#[derive(Clone, Copy, Default)]
struct Content {
    slot: &'static str,
    line_end: Behind,
}

impl Trimmer<'_> {
    fn trim_json(&mut self, value: &mut Value, path: &str, owner: &str) {
        let Some((parent, field)) = path.rsplit_once('/') else {
            return;
        };
        let mut fields = serde_json::Map::new();
        fields.insert("type".into(), owner.into());
        fields.insert(field.into(), std::mem::take(value));
        let wrapper = Value::Object(fields);
        let delimited = |table: &Value, at: &str| {
            let original = format!("{parent}{at}");
            table::writes_delimited(V::Json(table), self.recorded(&original))
        };
        let (trimmed, paths) = trim::trim_with(&wrapper, &delimited, None)
            .map_or_else(|| (wrapper, PathMap::default()), trim::Trimmed::into_parts);
        if let Value::Object(mut fields) = trimmed {
            *value = fields.remove(field).unwrap_or(Value::Null);
        }
        for (at, kept) in paths.kept {
            self.paths.kept.insert(format!("{parent}{at}"), kept);
        }
        for (at, cuts) in paths.cuts {
            self.paths.cuts.insert(format!("{parent}{at}"), cuts);
        }
    }

    fn recorded(&self, path: &str) -> Option<&str> {
        self.layout?
            .iter()
            .find(|entry| entry.path == path)
            .and_then(|entry| entry.facts.source_format.as_deref())
    }

    fn table(&mut self, node: &mut Node, path: &str) {
        let before = table_is_delimited(node, self.recorded(path));
        let original = match node {
            Node::Table(table) if !before => Some(table.children.clone()),
            _ => None,
        };
        let prior = self.skip.replace(format!("{path}/children"));
        if !before {
            self.skip = None;
        }
        visit_fields(node, path, self);
        self.skip = prior;
        if let Some(children) = original
            && !before
            && table_is_delimited(node, self.recorded(path))
        {
            if let Node::Table(table) = node {
                table.children = children;
            }
            let prefix = format!("{path}/children");
            self.paths.kept.retain(|at, _| !at.starts_with(&prefix));
        }
    }
}

impl Visit for Trimmer<'_> {
    fn attrs(&mut self, _: Option<&mut Attrs>, _: &str) {}

    fn json(&mut self, value: &mut Value, path: &str, owner: &str) {
        self.trim_json(value, path, owner);
    }

    fn list(&mut self, nodes: &mut Children, path: &str) {
        if self.skip.as_deref() == Some(path) {
            return;
        }
        let original_len = nodes.len();
        let mut removed = vec![false; original_len];
        let Content { slot, line_end } = self.content;
        let is_slot = path.rsplit('/').next() == Some(slot);
        let mut behind = if is_slot { line_end } else { Behind::Content };
        for (index, node) in nodes.iter_mut().enumerate().rev() {
            if let Some(TrimmedText { value: kept, cuts }) =
                trimmable_text(node, behind, self.line_ends)
            {
                if !cuts.is_empty() {
                    self.paths.cuts.insert(format!("{path}/{index}"), cuts);
                }
                if kept.is_empty() {
                    if let Some(gone) = removed.get_mut(index) {
                        *gone = true;
                    }
                    continue;
                } else if let Node::Text(text) = node {
                    text.value = kept.into();
                }
            } else if !matches!(node, Node::Text(_)) {
                self.content = Content {
                    slot: unwritten_wrapper(node).map_or("", |(slot, _)| slot),
                    line_end: behind,
                };
                self.node(node, &format!("{path}/{index}"));
                self.content = Content { slot, line_end };
            }
            behind = start_of(node, behind, self.line_ends).unwrap_or(behind);
        }
        if removed.contains(&true) {
            let kept = removed
                .iter()
                .enumerate()
                .filter_map(|(index, gone)| (!gone).then_some(index))
                .collect();
            self.paths.kept.insert(path.to_string(), kept);
            let mut flags = removed.into_iter();
            nodes.retain(|_| !flags.next().unwrap_or(false));
        }
    }

    fn node(&mut self, node: &mut Node, path: &str) {
        let prior = self.content;
        let above = self.line_ends;
        self.line_ends = match node {
            Node::TableCell(_) => LineEnds::Cell,
            Node::SnippetDefinition(_) => LineEnds::Snippet,
            _ => above,
        };
        if is_line_holder(node) {
            self.content = Content {
                slot: "children",
                line_end: Behind::Line,
            };
        } else if unwritten_wrapper(node).is_none() {
            self.content = Content::default();
        }
        if matches!(node, Node::Table(_)) {
            self.table(node, path);
        } else {
            visit_fields(node, path, self);
        }
        self.content = prior;
        self.line_ends = above;
    }
}

/// C2-A-175, C2-X-023: the slot whose content stands for `node`, which has no spelling of its own.
fn unwritten_wrapper(node: &Node) -> Option<(&'static str, &Children)> {
    match node {
        Node::SmallCaps(caps) => Some(("children", &caps.children)),
        Node::InlineExtension(extension)
            if extension.name.contains('.') && extension.source.is_none() =>
        {
            Some(match &extension.fallback {
                Some(fallback) => ("fallback", fallback),
                None => ("children", &extension.children),
            })
        }
        _ => None,
    }
}

/// What the start of `node` is for the text before it, or `None` where it writes nothing.
fn start_of(node: &Node, behind: Behind, at: LineEnds) -> Option<Behind> {
    if let Some((_, content)) = unwritten_wrapper(node) {
        return trim::start_of_content(content, behind, |n, b| start_of(n, b, at));
    }
    let writes_nothing = match node {
        Node::SoftBreak(_) => return Some(Behind::Line),
        Node::Text(text) => {
            return trim::start_of_text(&text.value, behind, at);
        }
        Node::CitationGroup(group) => group.raw.is_empty(),
        Node::Ruby(ruby) => ruby.pairs.is_empty(),
        _ => is_empty_pair(node),
    };
    (!writes_nothing).then_some(Behind::Content)
}

fn is_line_holder(node: &Node) -> bool {
    matches!(
        node,
        Node::Paragraph(_)
            | Node::Heading(_)
            | Node::DefinitionTerm(_)
            | Node::CellParagraph(_)
            | Node::Line(_)
            | Node::CitationDefinition(_)
            | Node::SnippetDefinition(_)
    )
}

fn trimmable_text(node: &Node, behind: Behind, at: LineEnds) -> Option<TrimmedText> {
    let Node::Text(text) = node else {
        return None;
    };
    if text.attrs.is_some()
        || text.data.is_some()
        || text.lang.is_some()
        || text.dir.is_some()
        || text.metadata.is_some()
    {
        return None;
    }
    trim::trimmed_text(&text.value, behind, at)
}
