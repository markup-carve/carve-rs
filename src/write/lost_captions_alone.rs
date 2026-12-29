//! The small document that holds a caption below a lost block without that block.

use super::{HardBreaks, Holder, LostCaption};
use crate::ast::owned::{
    Attrs, BlockQuote, CellParagraph, Children, CodeBlock, Div, Document, FigureGroup, Footnote,
    Image, List, ListItem, Marker, Node, Paragraph, Table, TableBody, TableCell, TableColumn,
    TableRow, Text,
};
use crate::ast::{NodeKind, ParagraphRole};
use crate::write::hard_break_div::HARD_BREAKS_CLASS;
use crate::write::inline::{empty_wrapper, writes_nothing};
use crate::write::node::{children, descendants, kind, s, text};
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

/// A document that holds one caption, whose host stands at the path `host`.
pub(super) struct Small {
    pub(super) document: Document,
    pub(super) host: String,
}

/// The definitions of a document that its captions can name.
pub(super) struct Definitions<'d> {
    by_key: HashMap<(NodeKind, &'d str), &'d Node>,
    /// The keys of the abbreviations by their first word, as the text of a caption has no node for them.
    terms: HashMap<&'d str, Vec<&'d str>>,
}

impl<'d> Definitions<'d> {
    pub(super) fn of(document: &'d Document) -> Self {
        let mut found = Self {
            by_key: HashMap::new(),
            terms: HashMap::new(),
        };
        for node in &document.children {
            let key = match node {
                Node::LinkReferenceDefinition(link) => {
                    (NodeKind::LinkReferenceDefinition, &*link.key)
                }
                Node::Footnote(note) => (NodeKind::Footnote, &*note.key),
                Node::AbbreviationDef(term) => (NodeKind::AbbreviationDef, &*term.key),
                _ => continue,
            };
            if let Entry::Vacant(place) = found.by_key.entry(key) {
                place.insert(node);
                if let (NodeKind::AbbreviationDef, term) = key {
                    let first = words(term).next().unwrap_or_default();
                    found.terms.entry(first).or_default().push(term);
                }
            }
        }
        found
    }

    /// The keys of the abbreviations that `text` can hold.
    pub(super) fn terms_in(&self, text: &str) -> Vec<&'d str> {
        if self.terms.is_empty() {
            return Vec::new();
        }
        let mut seen = HashSet::new();
        let distinct = words(text).filter(|word| seen.insert(*word));
        let known = distinct.filter_map(|word| self.terms.get(word));
        let terms = known.flatten().copied();
        terms.filter(|term| text.contains(term)).collect()
    }

    /// The definitions that `lost` names. A footnote has other content, as its own can be long.
    fn named_in(&self, lost: &LostCaption<'_>) -> Vec<Node> {
        if self.by_key.is_empty() {
            return Vec::new();
        }
        let mut nodes = Vec::new();
        descendants(lost.caption, &mut nodes);
        let mut known = HashSet::new();
        let mut found = Vec::new();
        let mut add = |kind, key| {
            if let Some(node) = self.by_key.get(&(kind, key))
                && known.insert((kind, key))
            {
                found.push(with_short_content(node));
            }
        };
        // A term can stand across texts, with a node between them that writes nothing.
        let mut joined = String::new();
        for node in nodes {
            let key = s(node, "key").unwrap_or_default();
            // A break or a code ends the word in front of it.
            if kind(node) != NodeKind::Text
                && children(node).is_empty()
                && !writes_nothing(node)
                && !empty_wrapper(node)
            {
                joined.push(' ');
            }
            match kind(node) {
                NodeKind::Link | NodeKind::Image => add(NodeKind::LinkReferenceDefinition, key),
                NodeKind::FootnoteRef => add(NodeKind::Footnote, key),
                NodeKind::Abbreviation => add(NodeKind::AbbreviationDef, key),
                NodeKind::Text => {
                    let terms = self.terms_in(text(node)).into_iter();
                    terms.for_each(|term| add(NodeKind::AbbreviationDef, term));
                    joined.push_str(text(node));
                }
                _ => {}
            }
        }
        for term in self.terms_in(&joined) {
            add(NodeKind::AbbreviationDef, term);
        }
        found
    }

    /// The small document of `lost`, whose caption is `caption`, with the declarations of `document`.
    pub(super) fn document_of(
        &self,
        document: &Document,
        lost: &LostCaption<'_>,
        caption: Node,
    ) -> Small {
        let mut children = self.named_in(lost);
        let mut host = format!("/children/{}", children.len());
        let block = host_of(lost.host, caption);
        let place = lost.place;
        let held = match place.holder {
            // The hardbreaks div is such a block itself.
            Some(Holder::Fenced) if place.hard_breaks.is_none() => {
                host.push_str("/children/0");
                div(Vec::new(), vec![block])
            }
            None | Some(Holder::Fenced) => block,
            Some(Holder::Quote) => {
                host.push_str("/children/0");
                Node::BlockQuote(Box::new(BlockQuote {
                    children: vec![block].into(),
                    ..BlockQuote::default()
                }))
            }
            Some(Holder::Item) => {
                host.push_str("/children/0/children/0");
                list_of(block)
            }
        };
        let held = match place.hard_breaks {
            None => held,
            Some(form) => {
                // A soft break in the div gives it the class form.
                let mut content = Vec::new();
                if form == HardBreaks::Class {
                    content.push(paragraph(vec![word(), soft_break(), word()]));
                }
                host = host.replacen(
                    &format!("/children/{}", children.len()),
                    &format!("/children/{}/children/{}", children.len(), content.len()),
                    1,
                );
                content.push(held);
                div(vec![HARD_BREAKS_CLASS.into()], content)
            }
        };
        children.push(held);
        Small {
            document: Document {
                ast_version: document.ast_version.clone(),
                extensions: document.extensions.clone(),
                children: children.into(),
                ..Document::default()
            },
            host,
        }
    }
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    let words = text.split(|c: char| !c.is_alphanumeric());
    words.filter(|word| !word.is_empty())
}

fn with_short_content(definition: &Node) -> Node {
    match definition {
        Node::Footnote(note) => Node::Footnote(Box::new(Footnote {
            key: note.key.clone(),
            namespace: note.namespace.clone(),
            children: vec![paragraph(vec![word()])].into(),
            ..Footnote::default()
        })),
        node => node.clone(),
    }
}

fn word() -> Node {
    Node::Text(Box::new(Text {
        value: "a".into(),
        ..Text::default()
    }))
}

fn soft_break() -> Node {
    Node::SoftBreak(Box::default())
}

fn paragraph(children: Vec<Node>) -> Node {
    Node::Paragraph(Box::new(Paragraph {
        children: children.into(),
        ..Paragraph::default()
    }))
}

fn div(classes: Vec<String>, children: Vec<Node>) -> Node {
    let attrs = (!classes.is_empty()).then(|| {
        Box::new(Attrs {
            classes,
            ..Attrs::default()
        })
    });
    Node::Div(Box::new(Div {
        attrs,
        children: children.into(),
        ..Div::default()
    }))
}

fn list_of(block: Node) -> Node {
    let item = Node::ListItem(Box::new(ListItem {
        children: vec![block].into(),
        ..ListItem::default()
    }));
    Node::List(Box::new(List {
        marker: Marker {
            kind: "bullet".into(),
            bullet: Some("-".into()),
            ..Marker::default()
        },
        children: vec![item].into(),
        ..List::default()
    }))
}

/// A paragraph of one image, with `caption` below it.
fn image(caption: Option<Box<Node>>) -> Node {
    let image = Node::Image(Box::new(Image {
        src: Some("a".into()),
        alt: Some("a".into()),
        ..Image::default()
    }));
    Node::Paragraph(Box::new(Paragraph {
        role: Some(ParagraphRole::Image),
        caption,
        children: vec![image].into(),
        ..Paragraph::default()
    }))
}

/// A block of the kind `host` with little content and `caption` below it.
fn host_of(host: NodeKind, caption: Node) -> Node {
    let caption = Some(Box::new(caption));
    match host {
        NodeKind::BlockQuote => Node::BlockQuote(Box::new(BlockQuote {
            caption,
            children: vec![paragraph(vec![word()])].into(),
            ..BlockQuote::default()
        })),
        NodeKind::CodeBlock | NodeKind::BlockExtension => Node::CodeBlock(Box::new(CodeBlock {
            caption,
            value: "a\n".into(),
            ..CodeBlock::default()
        })),
        NodeKind::FigureGroup => Node::FigureGroup(Box::new(FigureGroup {
            caption,
            children: vec![image(None)].into(),
            ..FigureGroup::default()
        })),
        NodeKind::Paragraph => image(caption),
        _ => table(caption),
    }
}

/// A table of one cell with `caption` below it.
fn table(caption: Option<Box<Node>>) -> Node {
    let one = |node: Node| -> Children { vec![node].into() };
    let content = Node::CellParagraph(Box::new(CellParagraph {
        children: one(word()),
        ..CellParagraph::default()
    }));
    let cell = Node::TableCell(Box::new(TableCell {
        children: one(content),
        ..TableCell::default()
    }));
    let row = Node::TableRow(Box::new(TableRow {
        children: one(cell),
        ..TableRow::default()
    }));
    let body = Node::TableBody(Box::new(TableBody {
        children: one(row),
        ..TableBody::default()
    }));
    Node::Table(Box::new(Table {
        caption,
        columns: one(Node::TableColumn(Box::<TableColumn>::default())),
        children: one(body),
        ..Table::default()
    }))
}
