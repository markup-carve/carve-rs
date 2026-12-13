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

impl NodeKind {
    pub(super) const fn as_str(self) -> &'static str {
        match self {
            Self::Abbreviation => "abbreviation",
            Self::Admonition => "admonition",
            Self::Autolink => "autolink",
            Self::BlockQuote => "block_quote",
            Self::Caption => "caption",
            Self::CellParagraph => "cell_paragraph",
            Self::Code => "code",
            Self::CodeBlock => "code_block",
            Self::CriticComment => "critic_comment",
            Self::DefinitionDescription => "definition_description",
            Self::DefinitionList => "definition_list",
            Self::DefinitionTerm => "definition_term",
            Self::Delete => "delete",
            Self::Directive => "directive",
            Self::Div => "div",
            Self::Emphasis => "emphasis",
            Self::FigureGroup => "figure_group",
            Self::FootnoteRef => "footnote_ref",
            Self::HardBreak => "hard_break",
            Self::Heading => "heading",
            Self::Highlight => "highlight",
            Self::Image => "image",
            Self::InlineExtension => "inline_extension",
            Self::InlineFootnote => "inline_footnote",
            Self::Insert => "insert",
            Self::LeafExtension => "leaf_extension",
            Self::Line => "line",
            Self::LineBlock => "line_block",
            Self::Link => "link",
            Self::LinkReferenceDefinition => "link_reference_definition",
            Self::List => "list",
            Self::ListItem => "list_item",
            Self::Math => "math",
            Self::Mention => "mention",
            Self::Paragraph => "paragraph",
            Self::Ruby => "ruby",
            Self::Span => "span",
            Self::Strike => "strike",
            Self::Strong => "strong",
            Self::Subscript => "subscript",
            Self::Superscript => "superscript",
            Self::Table => "table",
            Self::TableBody => "table_body",
            Self::TableCell => "table_cell",
            Self::TableFoot => "table_foot",
            Self::TableHead => "table_head",
            Self::TableRow => "table_row",
            Self::Tag => "tag",
            Self::ThematicBreak => "thematic_break",
            Self::Underline => "underline",
            Self::Xref => "xref",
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
