//! Convert the HTML tree builder arena into the importer DOM.

use super::{Built, DOCUMENT, Node};
use crate::import::dom::{Dom, Id, Kind, NodeData};
use html5ever::ns;

fn kind_of(data: Built) -> Kind {
    match data {
        Built::Document => Kind::Fragment,
        Built::Doctype => Kind::Doctype,
        Built::Text(text) => Kind::Text(text),
        Built::Comment(text) => Kind::Comment(text),
        Built::Element { name, attrs, .. } => Kind::Element {
            html: name.ns == ns!(html),
            name: name.local,
            attrs: attrs
                .into_iter()
                .map(|a| {
                    let local = String::from(&*a.name.local);
                    let name = match &a.name.prefix {
                        Some(p) => format!("{p}:{local}"),
                        None => local,
                    };
                    (name, String::from(&*a.value))
                })
                .collect(),
        },
    }
}

/// The nodes reachable from the document in preorder, a template's content after its children, without
/// recursion. `root` names the node whose children are the top: the document's own children when `None`,
/// none when `Some(None)`.
pub(super) fn arena(mut built: Vec<Node>, root: Option<Option<Id>>) -> Dom {
    let mut dom = Dom::default();
    dom.nodes.reserve(built.len());
    let mut take = |id: Id| {
        built.get_mut(id).map(|n| {
            (
                std::mem::replace(&mut n.data, Built::Document),
                std::mem::take(&mut n.children),
                n.span,
                n.close_tag,
                n.merged_tag_end,
            )
        })
    };
    let (_, document_children, _, _, _) =
        take(DOCUMENT).unwrap_or((Built::Document, Vec::new(), None, None, None));
    let children = match root {
        None => document_children,
        Some(Some(r)) => take(r).map(|(_, c, _, _, _)| c).unwrap_or_default(),
        Some(None) => Vec::new(),
    };
    let top = dom.push(NodeData {
        kind: Kind::Fragment,
        children: Vec::new(),
        parent: None,
        content: None,
        span: None,
        close_tag: None,
        merged_tag_end: None,
    });
    let mut pending: Vec<(Id, Id, bool)> =
        children.iter().rev().map(|&c| (c, top, false)).collect();
    while let Some((h, parent, is_content)) = pending.pop() {
        let Some((data, children, span, close_tag, merged_tag_end)) = take(h) else {
            continue;
        };
        let template = match &data {
            Built::Element { template, .. } => *template,
            _ => None,
        };
        let id = dom.push(NodeData {
            kind: kind_of(data),
            children: Vec::with_capacity(children.len()),
            parent: Some(parent),
            content: None,
            span,
            close_tag,
            merged_tag_end,
        });
        if let Some(p) = dom.nodes.get_mut(parent) {
            if is_content {
                p.content = Some(id);
            } else {
                p.children.push(id);
            }
        }
        if let Some(c) = template {
            pending.push((c, id, true));
        }
        pending.extend(children.iter().rev().map(|&c| (c, id, false)));
    }
    dom.root = top;
    dom
}
