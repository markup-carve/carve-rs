//! Scalar AST fields read directly from their owning node variants.

use crate::ast::Node;

pub(super) fn boolean(node: &Node<'_>, field: &str) -> Option<bool> {
    match (field, node) {
        ("header", Node::TableCell(n)) => Some(n.header),
        ("display", Node::Math(n)) => Some(n.display),
        ("decorative", Node::Image(n)) => n.decorative,
        _ => None,
    }
}

pub(super) fn integer(node: &Node<'_>, field: &str) -> Option<i64> {
    match (field, node) {
        ("level", Node::Heading(n)) => Some(n.level),
        ("level", Node::Section(n)) => n.level,
        ("rowHeadColumns", Node::TableBody(n)) => n.row_head_columns,
        ("colspan", Node::TableCell(n)) => n.colspan,
        ("rowspan", Node::TableCell(n)) => n.rowspan,
        _ => None,
    }
}

pub(super) fn text<'a>(node: &'a Node<'a>, field: &str) -> Option<&'a str> {
    match field {
        "key" => key(node),
        "name" => name(node),
        "href" => href(node),
        "value" => value(node),
        "kind" => kind(node),
        "format" => format(node),
        "refForm" => ref_form(node),
        "groupLabel" => group_label(node),
        "alt" => match node {
            Node::Image(n) => n.alt,
            _ => None,
        },
        "src" => match node {
            Node::Image(n) => n.src,
            _ => None,
        },
        "role" => match node {
            Node::Paragraph(n) => n.role.map(crate::ast::ParagraphRole::as_str),
            _ => None,
        },
        _ => other_text(node, field),
    }
}

fn other_text<'a>(node: &'a Node<'a>, field: &str) -> Option<&'a str> {
    other_text_a(node, field)
        .or_else(|| other_text_b(node, field))
        .or_else(|| other_text_c(node, field))
        .or_else(|| other_text_d(node, field))
        .or_else(|| table_or_form(node, field))
}

fn table_or_form<'a>(node: &'a Node<'a>, field: &str) -> Option<&'a str> {
    match field {
        "form" => match node {
            Node::Comment(n) => Some(n.form.as_str()),
            _ => None,
        },
        "align" => match node {
            Node::TableCell(n) => n.align.map(crate::ast::TableCellAlign::as_str),
            Node::TableColumn(n) => n.align.map(crate::ast::TableColumnAlign::as_str),
            _ => None,
        },
        "valign" => match node {
            Node::TableCell(n) => n.valign.map(crate::ast::TableCellValign::as_str),
            Node::TableColumn(n) => n.valign.map(crate::ast::TableColumnValign::as_str),
            _ => None,
        },
        "span" => match node {
            Node::TableCell(n) => n.span.map(crate::ast::TableCellSpan::as_str),
            _ => None,
        },
        _ => None,
    }
}

fn other_text_a<'a>(node: &'a Node<'a>, field: &str) -> Option<&'a str> {
    match field {
        "expansion" => match node {
            Node::Abbreviation(n) => n.expansion,
            Node::AbbreviationDef(n) => Some(n.expansion),
            _ => None,
        },
        "tooltip" => match node {
            Node::Image(n) => n.tooltip,
            Node::Link(n) => n.tooltip,
            Node::LinkReferenceDefinition(n) => n.tooltip,
            _ => None,
        },
        _ => None,
    }
}

fn other_text_b<'a>(node: &'a Node<'a>, field: &str) -> Option<&'a str> {
    match field {
        "path" => match node {
            Node::Include(n) => Some(n.path),
            _ => None,
        },
        "section" => match node {
            Node::Include(n) => n.section,
            _ => None,
        },
        "syntax" => match node {
            Node::CodeBlock(n) => n.syntax,
            _ => None,
        },
        "text" => match node {
            Node::Autolink(n) => n.text,
            _ => None,
        },
        _ => None,
    }
}

fn other_text_c<'a>(node: &'a Node<'a>, field: &str) -> Option<&'a str> {
    match field {
        "raw" => match node {
            Node::CitationGroup(n) => Some(n.raw),
            _ => None,
        },
        "target" => match node {
            Node::Mention(n) => Some(n.target),
            _ => None,
        },
        "label" => match node {
            Node::Mention(n) => n.label,
            _ => None,
        },
        "generatedId" => match node {
            Node::Heading(n) => n.generated_id,
            _ => None,
        },
        _ => None,
    }
}

fn other_text_d<'a>(node: &'a Node<'a>, field: &str) -> Option<&'a str> {
    match field {
        "spacing" => match node {
            Node::List(n) => Some(n.spacing.as_str()),
            _ => None,
        },
        "source" => match node {
            Node::SmartPunctuation(n) => Some(n.source),
            _ => None,
        },
        "display" => match node {
            Node::Xref(n) => n.display.map(crate::ast::XrefDisplay::as_str),
            _ => None,
        },
        "tocTarget" => match node {
            Node::Directive(n) => n.toc_target.map(crate::ast::DirectiveTocTarget::as_str),
            _ => None,
        },
        _ => None,
    }
}

fn key<'a>(node: &'a Node<'a>) -> Option<&'a str> {
    match node {
        Node::Abbreviation(n) => Some(n.key),
        Node::AbbreviationDef(n) => Some(n.key),
        Node::Citation(n) => Some(n.key),
        Node::CitationDefinition(n) => Some(n.key),
        Node::Footnote(n) => Some(n.key),
        Node::FootnoteRef(n) => Some(n.key),
        Node::Image(n) => n.key,
        Node::Link(n) => n.key,
        Node::LinkReferenceDefinition(n) => Some(n.key),
        Node::Xref(n) => Some(n.key),
        _ => None,
    }
}

fn name<'a>(node: &'a Node<'a>) -> Option<&'a str> {
    match node {
        Node::BlockExtension(n) => Some(n.name),
        Node::InlineExtension(n) => Some(n.name),
        Node::LeafExtension(n) => Some(n.name),
        Node::SnippetDefinition(n) => Some(n.name),
        Node::SnippetUse(n) => Some(n.name),
        Node::Symbol(n) => Some(n.name),
        Node::Tag(n) => Some(n.name),
        _ => None,
    }
}

fn href<'a>(node: &'a Node<'a>) -> Option<&'a str> {
    match node {
        Node::Autolink(n) => Some(n.href),
        Node::Link(n) => n.href,
        Node::LinkReferenceDefinition(n) => Some(n.href),
        Node::Xref(n) => n.href,
        _ => None,
    }
}

fn value<'a>(node: &'a Node<'a>) -> Option<&'a str> {
    match node {
        Node::Code(n) => Some(n.value),
        Node::CodeBlock(n) => Some(n.value),
        Node::Comment(n) => Some(n.value),
        Node::CriticComment(n) => Some(n.value),
        Node::Frontmatter(n) => Some(n.value),
        Node::LiteralInline(n) => Some(n.value),
        Node::Math(n) => Some(n.value),
        Node::RawBlock(n) => Some(n.value),
        Node::RawInline(n) => Some(n.value),
        Node::Text(n) => Some(n.value),
        _ => None,
    }
}

fn kind<'a>(node: &'a Node<'a>) -> Option<&'a str> {
    match node {
        Node::Admonition(n) => Some(n.kind.as_str()),
        Node::Directive(n) => Some(n.kind.as_str()),
        Node::Mention(n) => Some(n.kind),
        Node::SmartPunctuation(n) => Some(n.kind.as_str()),
        _ => None,
    }
}

fn format<'a>(node: &'a Node<'a>) -> Option<&'a str> {
    match node {
        Node::Frontmatter(n) => Some(n.format),
        Node::RawBlock(n) => Some(n.format),
        Node::RawInline(n) => Some(n.format),
        _ => None,
    }
}

fn ref_form<'a>(node: &'a Node<'a>) -> Option<&'a str> {
    match node {
        Node::Image(n) => n.ref_form.map(crate::ast::ImageRefForm::as_str),
        Node::Link(n) => n.ref_form.map(crate::ast::LinkRefForm::as_str),
        _ => None,
    }
}

fn group_label<'a>(node: &'a Node<'a>) -> Option<&'a str> {
    match node {
        Node::Admonition(n) => n.group_label,
        Node::CodeBlock(n) => n.group_label,
        Node::Directive(n) => n.group_label,
        Node::Div(n) => n.group_label,
        _ => None,
    }
}
