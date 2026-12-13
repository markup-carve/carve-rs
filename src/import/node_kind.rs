//! Typed construction of the importer's serialized AST nodes.

use super::attrs::Mapped;
use super::value::{Map, Value};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum NodeKind {
    Abbreviation,
    Admonition,
    Autolink,
    BlockQuote,
    Caption,
    CellParagraph,
    Code,
    CodeBlock,
    CriticComment,
    DefinitionDescription,
    DefinitionList,
    DefinitionTerm,
    Delete,
    Directive,
    Div,
    Emphasis,
    FigureGroup,
    FootnoteRef,
    HardBreak,
    Heading,
    Highlight,
    Image,
    InlineExtension,
    InlineFootnote,
    Insert,
    LeafExtension,
    Line,
    LineBlock,
    Link,
    LinkReferenceDefinition,
    List,
    ListItem,
    Math,
    Mention,
    Paragraph,
    Ruby,
    Span,
    Strike,
    Strong,
    Subscript,
    Superscript,
    Table,
    TableBody,
    TableCell,
    TableFoot,
    TableHead,
    TableRow,
    Tag,
    ThematicBreak,
    Underline,
    Xref,
}

const NODE_NAMES: [&str; 51] = [
    "abbreviation",
    "admonition",
    "autolink",
    "block_quote",
    "caption",
    "cell_paragraph",
    "code",
    "code_block",
    "critic_comment",
    "definition_description",
    "definition_list",
    "definition_term",
    "delete",
    "directive",
    "div",
    "emphasis",
    "figure_group",
    "footnote_ref",
    "hard_break",
    "heading",
    "highlight",
    "image",
    "inline_extension",
    "inline_footnote",
    "insert",
    "leaf_extension",
    "line",
    "line_block",
    "link",
    "link_reference_definition",
    "list",
    "list_item",
    "math",
    "mention",
    "paragraph",
    "ruby",
    "span",
    "strike",
    "strong",
    "subscript",
    "superscript",
    "table",
    "table_body",
    "table_cell",
    "table_foot",
    "table_head",
    "table_row",
    "tag",
    "thematic_break",
    "underline",
    "xref",
];
const _: [(); NODE_NAMES.len()] = [(); NodeKind::Xref as usize + 1];

impl NodeKind {
    pub(super) fn as_str(self) -> &'static str {
        match NODE_NAMES.get(self as usize) {
            Some(name) => name,
            // The array length is checked against the last enum discriminant.
            None => "",
        }
    }
}

pub(super) fn node(kind: NodeKind) -> Map {
    let mut m = Map::new();
    m.insert("type".into(), kind.as_str().into());
    m
}

pub(super) fn with(kind: NodeKind, children: Vec<Value>, mapped: &Mapped) -> Value {
    let mut m = node(kind);
    m.insert("children".into(), Value::Array(children));
    mapped.apply(&mut m);
    Value::Object(m)
}

pub(super) fn parent(kind: NodeKind, children: Vec<Value>) -> Value {
    let mut m = node(kind);
    m.insert("children".into(), Value::Array(children));
    Value::Object(m)
}

pub(super) fn with_role(kind: NodeKind, role: &str, children: Vec<Value>) -> Value {
    let mut m = node(kind);
    m.insert("role".into(), role.into());
    m.insert("children".into(), Value::Array(children));
    Value::Object(m)
}
