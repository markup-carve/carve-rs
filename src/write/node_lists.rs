//! Lists of AST nodes whose field is fixed by the node variant.

use crate::ast::Node;
use crate::view::Arr;

pub(super) fn get<'a>(node: &'a Node<'a>, field: &str) -> Option<Arr<'a>> {
    match field {
        "children" => node.children().map(Arr::Nodes),
        "title" => title(node),
        "fallback" => fallback(node),
        _ => ruby_list(node, field).or_else(|| other_list(node, field)),
    }
}

fn ruby_list<'a>(node: &'a Node<'a>, field: &str) -> Option<Arr<'a>> {
    match field {
        "pairs" => match node {
            Node::Ruby(n) => Some(Arr::Nodes(n.pairs)),
            _ => None,
        },
        "base" => match node {
            Node::RubyPair(n) => Some(Arr::Nodes(n.base)),
            _ => None,
        },
        "annotation" => match node {
            Node::RubyPair(n) => Some(Arr::Nodes(n.annotation)),
            _ => None,
        },
        _ => None,
    }
}

fn other_list<'a>(node: &'a Node<'a>, field: &str) -> Option<Arr<'a>> {
    match field {
        "columns" => match node {
            Node::Table(n) => Some(Arr::Nodes(n.columns)),
            _ => None,
        },
        "prefix" => match node {
            Node::Citation(n) => n.prefix.as_deref().map(Arr::Nodes),
            _ => None,
        },
        "suffix" => match node {
            Node::Citation(n) => n.suffix.as_deref().map(Arr::Nodes),
            _ => None,
        },
        "short" => match node {
            Node::Caption(n) => n.short.as_deref().map(Arr::Nodes),
            _ => None,
        },
        "longDescription" => match node {
            Node::Image(n) => n.long_description.as_deref().map(Arr::Nodes),
            _ => None,
        },
        _ => None,
    }
}

fn title<'a>(node: &'a Node<'a>) -> Option<Arr<'a>> {
    match node {
        Node::Admonition(n) => n.title.as_deref().map(Arr::Nodes),
        Node::Directive(n) => n.title.as_deref().map(Arr::Nodes),
        Node::Div(n) => n.title.as_deref().map(Arr::Nodes),
        Node::CodeBlock(n) => n.title.as_deref().map(Arr::Nodes),
        _ => None,
    }
}

fn fallback<'a>(node: &'a Node<'a>) -> Option<Arr<'a>> {
    match node {
        Node::BlockExtension(n) => Some(Arr::Nodes(n.fallback)),
        Node::InlineExtension(n) => n.fallback.as_deref().map(Arr::Nodes),
        _ => None,
    }
}
