//! The spelling of a node with delimiters of its own, without the reports and repairs of the actual write. It must agree
//! with `own_into` in the characters that open or close a form.
use super::super::{
    AltForm, alt_source, code_span, has, label_text, plain_block, source_form, target,
};
use super::super::{NodeKind, V, grammar, kind, s, text};
use std::borrow::Cow;

pub(super) enum Spelling {
    Whole(Cow<'static, str>),
    /// What stands before and behind the children.
    Around(Cow<'static, str>, Cow<'static, str>),
}

pub(super) fn spelling(node: V<'_>) -> Spelling {
    match around(node) {
        Some((open, close)) => {
            Spelling::Around(open, format!("{close}{}", plain_block(node)).into())
        }
        None => Spelling::Whole(whole(node)),
    }
}

/// What stands before and behind the children of `node`, without its attributes. `None` for a node without children.
fn around(node: V<'_>) -> Option<(Cow<'static, str>, String)> {
    if let Some(mark) = grammar::delimiter(kind(node)).map(char::from) {
        return Some((format!("{{{mark}").into(), format!("{mark}}}")));
    }
    Some(match kind(node) {
        NodeKind::Link => ("[".into(), format!("]{}", tail(node, field(node, "href")))),
        NodeKind::Span if plain_block(node).is_empty() => ("[".into(), "]{}".into()),
        NodeKind::Span => ("[".into(), "]".into()),
        NodeKind::InlineFootnote => (grammar::INLINE_NOTE.into(), "]".into()),
        NodeKind::InlineExtension if source_form(node).is_none() => {
            (format!(":{}[", field(node, "name")).into(), "]".into())
        }
        _ => return None,
    })
}

fn whole(node: V<'_>) -> Cow<'static, str> {
    let spelled = match kind(node) {
        NodeKind::SoftBreak => return "\n".into(),
        NodeKind::HardBreak => return "\\\n".into(),
        NodeKind::NonBreakingSpace => return "\\ ".into(),
        NodeKind::Code | NodeKind::LiteralInline | NodeKind::Math | NodeKind::RawInline => {
            code_spelling(node)
        }
        NodeKind::Image => image_spelling(node),
        NodeKind::CriticComment => format!("{{#{}#}}", field(node, "value")),
        NodeKind::InlineExtension => source_form(node).unwrap_or_default(),
        _ => name_spelling(node),
    };
    (spelled + &plain_block(node)).into()
}

fn code_spelling(node: V<'_>) -> String {
    let code = code_span(text(node));
    match kind(node) {
        NodeKind::LiteralInline => format!("!{code}"),
        NodeKind::Math => format!("${code}"),
        NodeKind::RawInline => format!("{code}{{={}}}", field(node, "format")),
        _ => code,
    }
}

/// A node that one field names.
fn name_spelling(node: V<'_>) -> String {
    match kind(node) {
        NodeKind::FootnoteRef => format!("[^{}]", label_text(field(node, "key"))),
        NodeKind::Autolink => format!("<{}>", field(node, "href")),
        NodeKind::Xref => format!("</#{}>", field(node, "key")),
        NodeKind::SmartPunctuation => crate::write::smart::source(node).to_string(),
        NodeKind::Abbreviation => field(node, "key").to_string(),
        NodeKind::Mention => format!("@{}", field(node, "target")),
        NodeKind::Tag => format!("#{}", field(node, "name")),
        NodeKind::Symbol => format!(":{}:", field(node, "name")),
        _ => ".".to_string(),
    }
}

fn field<'t>(node: V<'t>, name: &str) -> &'t str {
    s(node, name).unwrap_or_default()
}

/// The tail of a link or an image. The sketch has no definitions, so the label of a reference stands as a destination.
fn tail(node: V<'_>, href: &str) -> String {
    if !has(node, "key") {
        return target(node, href, 0);
    }
    let label = s(node, "key").filter(|_| !grammar::content_label(node));
    let is_plain = |c: char| !c.is_whitespace() && !"()<>\\\"'".contains(c);
    let label = label.unwrap_or("u").chars();
    let label: String = label.map(|c| if is_plain(c) { c } else { '.' }).collect();
    format!("({label})")
}

fn image_spelling(node: V<'_>) -> String {
    let alt = alt_source(s(node, "alt").unwrap_or(""), AltForm::Clause, false);
    format!("![{alt}]{}", tail(node, s(node, "src").unwrap_or("")))
}
