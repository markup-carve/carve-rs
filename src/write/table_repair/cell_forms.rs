//! C2-W-067, C2-W-088, C2-W-117: the content of a pipe table cell as its source can read back: a space for a soft break
//! and for a line feed in a value, the content of a form that is not written, no blanks at the ends of a line.

use super::kept::Kept;
use super::reports::{CONTENT_FIELDS, Named};
use crate::ast::NodeKind;
use crate::hash::{AddrMap, AddrSet};
use crate::view::{Arr, V};
use crate::write::Pool;
use crate::write::inline::is_line_comment;
use crate::write::node::{id, is_inline_parent, key_values, kind, s, trees_equal};
use serde_json::json;
use std::borrow::Cow;

/// The fields that no source holds at a text or a hard break. Behind a code span they end it.
pub(super) const HOSTED: [&str; 3] = ["attrs", "lang", "dir"];

/// The fields that a node cannot be without.
const REQUIRED: [&str; 4] = ["alt", "target", "name", "ref"];

/// A node of a cell in the form its source can hold, with the nodes of the tree that it stands for.
#[derive(Clone)]
pub(super) struct Item<'t> {
    pub(super) node: V<'t>,
    pub(super) from: Vec<V<'t>>,
}

/// A loss at a node, or at one of its fields.
#[derive(Clone, Copy)]
pub(super) struct NodeLoss<'t> {
    pub(super) node: V<'t>,
    pub(super) field: Option<&'static str>,
}

pub(super) fn value_of(node: V<'_>) -> &str {
    s(node, "value").unwrap_or("")
}

pub(super) fn list_of<'t>(node: V<'t>, field: &str) -> Arr<'t> {
    node.at(field).as_array().unwrap_or_else(Arr::empty)
}

/// An extension whose source is written as it is.
pub(super) fn is_qualified(node: V<'_>) -> bool {
    match kind(node) {
        NodeKind::BlockExtension => true,
        NodeKind::InlineExtension => s(node, "name").is_some_and(|name| name.contains('.')),
        _ => false,
    }
}

/// The nodes that stand for an extension that is not written.
pub(super) fn fallback_of(node: V<'_>) -> Arr<'_> {
    let field = if node.get("fallback").is_some() {
        "fallback"
    } else {
        "children"
    };
    list_of(node, field)
}

pub(super) const fn is_blank(c: char) -> bool {
    matches!(c, ' ' | '\t')
}

/// A text that every cell gives back as it is.
fn is_plain(node: V<'_>) -> bool {
    let value = value_of(node);
    kind(node) == NodeKind::Text
        && !value.is_empty()
        && !value.starts_with(is_blank)
        && !value.ends_with(is_blank)
        && !value.contains(['\n', '\0'])
        && HOSTED.iter().all(|field| node.get(field).is_none())
}

pub(super) fn same_cell(a: &[Item<'_>], b: &[Item<'_>]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| trees_equal(a.node, b.node))
}

/// Reads the forms of cells and collects what they leave out.
pub(super) struct CellForms<'t> {
    pool: &'t Pool,
    /// The extensions of the supplied tree that are written as their fallback; `None` for a tree that a source reads as.
    lost: Option<AddrSet<usize>>,
    /// The lost fields of the supplied tree by their node.
    fields: AddrMap<usize, Vec<String>>,
    /// The nodes with a lost field as a source of their own reads.
    pub(super) kept: Kept<'t>,
    pub(super) losses: Vec<NodeLoss<'t>>,
    /// The texts whose blanks at the end of a line the form leaves out. A report of them stays.
    pub(super) trimmed: AddrSet<usize>,
}

impl<'t> CellForms<'t> {
    /// The forms of the tree whose losses `named` holds, or of a tree that a source reads as.
    pub(super) fn new(pool: &'t Pool, named: Option<&Named<'_>>) -> Self {
        Self {
            pool,
            lost: named.map(|named| named.whole.clone()),
            fields: named.map_or_else(AddrMap::default, |named| named.fields.clone()),
            kept: Kept::default(),
            losses: Vec::new(),
            trimmed: AddrSet::default(),
        }
    }

    /// The form of a cell with the content `nodes`, which its source reads as `back`.
    pub(super) fn cell(&mut self, nodes: Arr<'t>, back: Option<&[Item<'t>]>) -> Vec<Item<'t>> {
        if nodes.is_empty() {
            return Vec::new();
        }
        if let Some(node) = nodes.single()
            && is_plain(node)
        {
            return vec![Item {
                node,
                from: vec![node],
            }];
        }
        let items = self.items(nodes);
        let items = self.joined(items);
        let items = self.with_reported(items, back);
        let read = self.trimmed(&items);
        // In a source, a text beside a line comment stands on another line, and so may one with a recorded row.
        if self.lost.is_none() || back.is_some_and(|back| same_cell(&read, back)) {
            return read;
        }
        self.taken(&items)
            .map_or(read, |taken| self.trimmed(&taken))
    }

    fn with_reported(&self, mut items: Vec<Item<'t>>, back: Option<&[Item<'t>]>) -> Vec<Item<'t>> {
        if self.lost.is_none() {
            return items;
        }
        for (at, item) in items.iter_mut().enumerate() {
            let back = back.and_then(|back| back.get(at)).map(|back| back.node);
            if let [own] = item.from.as_slice()
                && kind(item.node) != NodeKind::Text
                && let Some(node) = self.reported(*own, item.node, back)
            {
                item.node = node;
            }
        }
        items
    }

    fn trimmed(&mut self, items: &[Item<'t>]) -> Vec<Item<'t>> {
        let is_line_start =
            |item: Option<&Item<'_>>| item.is_none_or(|i| kind(i.node) == NodeKind::HardBreak);
        let mut out = Vec::with_capacity(items.len());
        for (at, item) in items.iter().enumerate() {
            if kind(item.node) != NodeKind::Text {
                out.push(item.clone());
                continue;
            }
            let whole = value_of(item.node);
            let last = at.checked_sub(1).and_then(|last| items.get(last));
            let next = items.get(at + 1);
            let is_comment = |item: &Item<'_>| is_line_comment(item.node);
            let mut value = Cow::Borrowed(whole);
            if is_line_start(last) {
                value = whole.trim_start_matches(is_blank).into();
            } else if last.is_some_and(is_comment) && whole.starts_with(is_blank) {
                // The row behind a line comment starts with one blank.
                value = format!(" {}", whole.trim_start_matches(is_blank)).into();
            }
            let value = if next.is_none_or(is_comment) {
                value.trim_end_matches(is_blank)
            } else {
                &value
            };
            if value != whole {
                self.trimmed.extend(item.from.iter().map(|text| id(*text)));
            }
            if value.is_empty() {
                continue;
            }
            let node = if value == whole {
                item.node
            } else {
                self.text(value)
            };
            out.push(Item {
                node,
                from: item.from.clone(),
            });
        }
        out
    }

    /// The content of the inline parent `node` in the form its source can hold.
    pub(super) fn inside(&mut self, node: V<'t>) -> Vec<Item<'t>> {
        self.cell(list_of(node, "children"), None)
    }

    fn text(&self, value: &str) -> V<'t> {
        V::Json(self.pool.json(json!({"type": "text", "value": value})))
    }

    fn lose(&mut self, node: V<'t>, field: Option<&'static str>) {
        self.losses.push(NodeLoss { node, field });
    }

    /// C2-W-059: a line comment takes in the text behind it, and ends without blanks.
    fn taken(&mut self, items: &[Item<'t>]) -> Option<Vec<Item<'t>>> {
        let is_text = |item: &Item<'_>| kind(item.node) == NodeKind::Text;
        let behind = usize::from(items.last().is_some_and(is_text));
        let (kept, end) = items.split_at_checked(items.len().checked_sub(1 + behind)?)?;
        let comment = end.first()?;
        if !is_line_comment(comment.node) {
            return None;
        }
        let own = value_of(comment.node);
        let text = end.get(1).map(|item| value_of(item.node));
        let whole = format!("{own}{}", text.unwrap_or(""));
        let value = whole.trim_end_matches(is_blank);
        if value == own || text.is_some_and(|text| text.chars().all(is_blank)) {
            return None;
        }
        for &node in end.iter().flat_map(|item| &item.from) {
            if matches!(kind(node), NodeKind::Comment | NodeKind::Text) {
                self.lose(node, Some("value"));
            }
        }
        let item = Item {
            node: self.with_value(comment.node, value),
            from: comment.from.clone(),
        };
        Some(kept.iter().cloned().chain([item]).collect())
    }

    fn items(&mut self, nodes: Arr<'t>) -> Vec<Item<'t>> {
        let mut out = Vec::with_capacity(nodes.len());
        self.add_items(nodes, &mut out);
        out
    }

    fn add_items(&mut self, nodes: Arr<'t>, out: &mut Vec<Item<'t>>) {
        for node in nodes {
            if kind(node) == NodeKind::SoftBreak {
                self.end_line(out);
            }
            if let Some(content) = self.unwritten(node) {
                self.lose(node, None);
                self.add_items(content, out);
            } else {
                out.push(Item {
                    node: self.form(node),
                    from: vec![node],
                });
            }
        }
    }

    /// C2-W-151: takes the blanks off that end the line of `items`.
    fn end_line(&self, items: &mut Vec<Item<'t>>) {
        while let Some(last) = items.last_mut() {
            let is_text = last.from.iter().all(|node| kind(*node) == NodeKind::Text);
            let value = value_of(last.node);
            let kept = value.trim_end_matches(is_blank);
            if !is_text || kind(last.node) != NodeKind::Text || kept == value {
                return;
            }
            if !kept.is_empty() {
                last.node = self.text(kept);
                return;
            }
            items.pop();
        }
    }

    /// The content of a node that is written as its content alone.
    fn unwritten(&self, node: V<'t>) -> Option<Arr<'t>> {
        if kind(node) == NodeKind::SmallCaps {
            return Some(list_of(node, "children"));
        }
        let lost = self.lost.as_ref()?;
        (is_qualified(node) && lost.contains(&id(node))).then(|| fallback_of(node))
    }

    fn form(&mut self, node: V<'t>) -> V<'t> {
        match kind(node) {
            NodeKind::SoftBreak => {
                self.lose(node, None);
                self.text(" ")
            }
            NodeKind::HardBreak if self.loses_fields(node) => {
                V::Json(self.pool.json(json!({"type": "hard_break"})))
            }
            NodeKind::HardBreak => node,
            NodeKind::Text => {
                let own = value_of(node);
                let value = self.line(node).replace('\0', "\u{fffd}");
                if self.loses_fields(node) || value != own {
                    self.text(&value)
                } else {
                    node
                }
            }
            NodeKind::Code
            | NodeKind::Math
            | NodeKind::LiteralInline
            | NodeKind::RawInline
            | NodeKind::Comment => {
                let value = self.line(node);
                if value == value_of(node) {
                    node
                } else {
                    self.with_value(node, &value)
                }
            }
            NodeKind::Image if s(node, "alt").is_some_and(|alt| alt.contains('\n')) => {
                self.lose(node, Some("alt"));
                let alt = s(node, "alt").unwrap_or("").replace('\n', " ");
                let spaced = self.with_text(node, "alt", &alt);
                self.wrapper(spaced)
            }
            _ => self.wrapper(node),
        }
    }

    /// The form `form` of `own` with what the reports of its fields leave in the source, which reads as `back`: such a
    /// field is no second loss of the node. A live text can take a link or an image, so their targets stay wanted.
    fn reported(&self, own: V<'t>, form: V<'t>, back: Option<V<'t>>) -> Option<V<'t>> {
        let back = back.filter(|back| kind(*back) == kind(own));
        if is_qualified(own) {
            // Its source is copied as it is, and its attributes stand behind it.
            let read = back.filter(|back| self.kept.is_copy(own, *back))?;
            return Some(self.with_hosted(read, own));
        }
        let lost = self.fields.get(&id(own)).into_iter().flatten();
        let lost =
            lost.filter(|field| *field != "children" && !CONTENT_FIELDS.contains(&field.as_str()));
        let mut changed: Vec<_> = lost
            .map(|field| (field.clone(), self.held(own, field, back).map(V::to_value)))
            .collect();
        if let Some(children) = self.reported_inside(own, form, back) {
            let children: Vec<_> = children.iter().map(|node| node.to_value()).collect();
            changed.push(("children".into(), Some(children.into())));
        }
        if changed.is_empty() {
            return None;
        }
        let mut copy = form.to_value();
        let fields = copy.as_object_mut()?;
        for (field, value) in changed {
            match value {
                Some(value) => fields.insert(field, value),
                None if REQUIRED.contains(&field.as_str()) => None,
                None => fields.remove(&field),
            };
        }
        Some(V::Json(self.pool.json(copy)))
    }

    /// What a source holds of the lost `field` of `own`, whose own source reads as `back`. Text behind a tag can belong to
    /// its name there.
    fn held(&self, own: V<'_>, field: &str, back: Option<V<'t>>) -> Option<V<'t>> {
        let read = || back.and_then(|back| back.get(field));
        let kept = || self.kept.field(own, field);
        if REQUIRED.contains(&field) {
            read().or_else(kept)
        } else if self.kept.holds(own) {
            kept()
        } else {
            read()
        }
    }

    /// `read` with what a source holds of the fields of `own` behind an inline node.
    fn with_hosted(&self, read: V<'_>, own: V<'t>) -> V<'t> {
        let mut copy = read.to_value();
        let is_whole = self
            .lost
            .as_ref()
            .is_some_and(|lost| lost.contains(&id(own)));
        let lost = self.fields.get(&id(own));
        let is_lost = |name| is_whole || lost.is_some_and(|lost| lost.iter().any(|f| f == name));
        if let Some(fields) = copy.as_object_mut() {
            for name in HOSTED {
                let value = if self.kept.holds(own) && is_lost(name) {
                    self.kept.field(own, name)
                } else {
                    own.get(name)
                };
                match value {
                    Some(value) => fields.insert(name.into(), value.to_value()),
                    None => fields.remove(name),
                };
            }
        }
        V::Json(self.pool.json(copy))
    }

    /// The children of `form` with [`Self::reported`]; `None` where that changes none of them.
    fn reported_inside(&self, own: V<'t>, form: V<'t>, back: Option<V<'t>>) -> Option<Vec<V<'t>>> {
        if self.fields.is_empty() || !is_inline_parent(own) {
            return None;
        }
        let (own, form) = (list_of(own, "children"), list_of(form, "children"));
        let is_node = |node: &V<'_>| !matches!(kind(*node), NodeKind::Text | NodeKind::SoftBreak);
        let read = back.map_or_else(Arr::empty, |back| list_of(back, "children"));
        let mut read = read.iter().filter(is_node);
        let mut own_nodes = own.iter().filter(is_node);
        let mut is_changed = false;
        let nodes = form.iter().map(|node| {
            let next = is_node(&node).then(|| own_nodes.next()).flatten();
            let new = next
                .filter(|next| kind(*next) == kind(node))
                .and_then(|next| self.reported(next, node, read.next()));
            is_changed |= new.is_some();
            new.unwrap_or(node)
        });
        let nodes: Vec<_> = nodes.collect();
        is_changed.then_some(nodes)
    }

    fn with_value(&self, node: V<'_>, value: &str) -> V<'t> {
        self.with_text(node, "value", value)
    }

    fn with_text(&self, node: V<'_>, field: &str, value: &str) -> V<'t> {
        let mut copy = node.to_value();
        if let Some(fields) = copy.as_object_mut() {
            fields.insert(field.into(), value.into());
        }
        V::Json(self.pool.json(copy))
    }

    fn loses_fields(&mut self, node: V<'t>) -> bool {
        let before = self.losses.len();
        for field in HOSTED {
            if node.get(field).is_some_and(|value| !value.is_null()) {
                self.lose(node, Some(field));
            }
        }
        self.losses.len() > before
    }

    /// The value of `node` on one line.
    fn line(&mut self, node: V<'t>) -> String {
        let value = value_of(node);
        if value.contains('\n') {
            self.lose(node, Some("value"));
        }
        value.replace('\n', " ")
    }

    fn wrapper(&mut self, node: V<'t>) -> V<'t> {
        let children =
            (kind(node) != NodeKind::InlineExtension && is_inline_parent(node)).then(|| {
                let items = self.items(list_of(node, "children"));
                self.joined(items)
            });
        let is_spaced = key_values(node)
            .iter()
            .any(|(_, value)| value.contains('\n'));
        let is_same = children.as_ref().is_none_or(|items| {
            let own = list_of(node, "children");
            items.len() == own.len()
                && items
                    .iter()
                    .zip(own)
                    .all(|(item, own)| id(item.node) == id(own))
        });
        if is_same && !is_spaced {
            return node;
        }
        let mut copy = node.to_value();
        if is_spaced && let Some(pairs) = copy.pointer_mut("/attrs/keyValues") {
            // A line feed in the value of an attribute reads as a space.
            let spaced = key_values(node).into_iter();
            let spaced = spaced.map(|(name, value)| json!([name, value.replace('\n', " ")]));
            *pairs = spaced.collect::<Vec<_>>().into();
        }
        if let Some(items) = children
            && let Some(fields) = copy.as_object_mut()
        {
            let nodes: Vec<_> = items.iter().map(|item| item.node.to_value()).collect();
            fields.insert("children".into(), nodes.into());
        }
        V::Json(self.pool.json(copy))
    }

    /// C2-A-040: each run of texts as one. C2-W-112: code spans with nothing between them are one, up to one
    /// with attributes.
    fn joined(&mut self, items: Vec<Item<'t>>) -> Vec<Item<'t>> {
        let mut out: Vec<Item<'t>> = Vec::with_capacity(items.len());
        let mut items = items.into_iter().peekable();
        while let Some(mut item) = items.next() {
            let own = kind(item.node);
            let is_plain = |node: V<'_>| HOSTED.iter().all(|field| node.get(field).is_none());
            let joins = matches!(own, NodeKind::Text | NodeKind::Code);
            let mut value: Option<String> = None;
            let mut last = item.node;
            let mut end = item.node;
            while joins
                && (own == NodeKind::Text || is_plain(last))
                && let Some(next) = items.next_if(|next| kind(next.node) == own)
            {
                last = next.node;
                value
                    .get_or_insert_with(|| value_of(item.node).to_string())
                    .push_str(value_of(next.node));
                if own == NodeKind::Text {
                    item.from.extend(next.from);
                } else if let Some(&first) = next.from.first() {
                    end = first;
                    self.lose(first, None);
                }
            }
            if let Some(value) = value {
                item.node = if own == NodeKind::Text {
                    self.text(&value)
                } else {
                    let joined = self.with_value(last, &value);
                    self.with_hosted(joined, end)
                };
            }
            out.push(item);
        }
        out
    }
}
