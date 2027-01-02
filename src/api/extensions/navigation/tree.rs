//! `heading_numbers` and `toc_placement` on the owned render view (carve-rs#4700).
//! The walks visit what the JSON `visit` and `rewrite` of the parent module
//! visit, extension slots included.

use super::references::marked_data;
use super::{CrossrefStyle, HeadingNumbersOptions, count_heading, nest};
use crate::api::extensions::{core_fallback, declarations::declare};
use crate::api::standard::owned_plain_text as plain_text;
use crate::ast::owned::{self, Attrs, Node};
use crate::ast::preorder::{View, Walk, WalkMut, visit_mut};
use crate::ast::{DirectiveKind, XrefDisplay, XrefNamespace};
use crate::html::frozen_use::{FrozenUse, HEADING_NUMBERS};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};

pub(super) fn heading_id(h: &owned::Heading) -> Option<String> {
    h.attrs
        .as_ref()
        .and_then(|a| a.id.clone())
        .or_else(|| h.generated_id.as_deref().map(str::to_string))
}

/// Whether the copy of a heading's title leaves the node out: inserted chrome or a note.
fn left_out(node: &Node) -> bool {
    matches!(node, Node::FootnoteRef(_) | Node::InlineFootnote(_))
        || node
            .data()
            .and_then(Value::as_object)
            .is_some_and(|data| data.values().any(|v| v.as_str() == Some("chrome")))
}

/// The copy of a heading's title: no chrome, no notes and no ids at any depth, no blanks at its ends.
pub(super) fn derived(nodes: &[Node]) -> Vec<Node> {
    let mut copy: Vec<Node> = nodes
        .iter()
        .filter(|node| !left_out(node))
        .cloned()
        .collect();
    clean(&mut copy);
    if let Some(Node::Text(first)) = copy.first_mut() {
        first.value = first.value.trim_start().to_string().into();
    }
    if let Some(Node::Text(last)) = copy.last_mut() {
        last.value = last.value.trim_end().to_string().into();
    }
    copy.retain(|node| !matches!(node, Node::Text(text) if text.value.is_empty()));
    copy
}

fn clean(nodes: &mut [Node]) {
    visit_mut(nodes, View::All, |node| {
        if let Some(slot) = node.attrs_slot() {
            let had_id = slot.as_mut().and_then(|attrs| attrs.id.take()).is_some();
            if had_id && slot.as_ref().is_some_and(|attrs| attrs.is_empty()) {
                *slot = None;
            }
        }
        node.for_each_slot_mut(&mut |slot| {
            if let owned::SlotMut::List(list) = slot {
                list.retain(|child| !left_out(child));
            }
        });
        true
    });
}

fn text(value: String, data: Option<Value>) -> Node {
    Node::Text(Box::new(owned::Text {
        value: value.into(),
        data: data.map(Box::new),
        ..Default::default()
    }))
}

pub(super) fn number_headings(
    doc: &mut owned::Document,
    min_level: u8,
) -> BTreeMap<String, (String, Vec<Node>)> {
    let mut levels: Vec<usize> = Vec::new();
    let mut counts: Vec<usize> = Vec::new();
    let mut labels = BTreeMap::new();
    // carve#6531: only top-level headings, the ones a section wraps (C2-H-026), and a number counts depth, not level.
    for node in &mut doc.children {
        let Node::Heading(h) = node else {
            continue;
        };
        let level = usize::try_from(h.level).unwrap_or(0);
        if level < usize::from(min_level.max(1)) || level > 6 {
            continue;
        }
        if h.attrs
            .as_ref()
            .is_some_and(|a| a.classes.iter().any(|c| c == "unnumbered"))
        {
            continue;
        }
        let number = count_heading(&mut levels, &mut counts, level);
        if let Some(id) = heading_id(h) {
            // C2-H-024: a duplicate id names its first heading.
            labels
                .entry(id.clone())
                .or_insert_with(|| (number.clone(), derived(&h.children)));
            if h.attrs.as_ref().and_then(|a| a.id.as_ref()).is_none() {
                h.attrs.get_or_insert_with(Box::default).id = Some(id);
            }
        }
        let chrome = || Some(json!({HEADING_NUMBERS:"chrome"}));
        h.children.insert(0, text(" ".into(), chrome()));
        h.children.insert(
            0,
            Node::Span(Box::new(owned::Span {
                data: chrome().map(Box::new),
                attrs: Some(Box::new(Attrs {
                    classes: vec!["section-number".into()],
                    ..Attrs::default()
                })),
                children: std::iter::once(text(number, None)).collect(),
                ..Default::default()
            })),
        );
    }
    labels
}

fn is_title_xref(x: &owned::Xref) -> bool {
    x.namespace == XrefNamespace::Heading && x.display.is_none_or(|d| d == XrefDisplay::Title)
}

pub(super) fn number_xrefs(
    doc: &mut owned::Document,
    labels: &BTreeMap<String, (String, Vec<Node>)>,
    titles: &mut Titles,
    options: &HeadingNumbersOptions,
) {
    if matches!(options.crossref, CrossrefStyle::Title) || labels.is_empty() {
        return;
    }
    let mut cx = Numbering {
        labels,
        copies: HashMap::new(),
        titles,
        options,
    };
    visit_mut(&mut doc.children, View::Shown, |node| cx.node(node));
}

/// The numbering walk, without fallbacks. It does not enter the
/// link a reference becomes, and the title it copies holds no reference
/// (carve#6540), so the output stays linear in the input.
struct Numbering<'x> {
    labels: &'x BTreeMap<String, (String, Vec<Node>)>,
    copies: HashMap<String, Vec<Node>>,
    titles: &'x mut Titles,
    options: &'x HeadingNumbersOptions,
}

impl Numbering<'_> {
    /// Whether the walk enters `node`.
    fn node(&mut self, node: &mut Node) -> bool {
        if let Node::Xref(x) = &mut *node
            && is_title_xref(x)
            && let Some((number, title)) = self.labels.get(x.key.as_str())
        {
            let title = match self.options.crossref {
                CrossrefStyle::NumberTitle => {
                    let titles = &mut *self.titles;
                    self.copies
                        .entry(x.key.to_string())
                        .or_insert_with(|| titles.copy(title, HEADING_NUMBERS))
                        .as_slice()
                }
                _ => &[],
            };
            if let Some(link) = numbered(x, number, title, self.options) {
                *node = link;
            }
            return false;
        }
        true
    }
}

/// The link a numbered cross-reference becomes; it keeps the xref's other fields.
pub(super) fn numbered(
    x: &mut owned::Xref,
    number: &str,
    title: &[Node],
    options: &HeadingNumbersOptions,
) -> Option<Node> {
    let children = match options.crossref {
        CrossrefStyle::Number => vec![text(format!("{} {number}", options.label), None)],
        CrossrefStyle::NumberTitle => {
            std::iter::once(text(format!("{} {number} - ", options.label), None))
                .chain(title.iter().cloned())
                .collect()
        }
        CrossrefStyle::Title => return None,
    };
    Some(Node::Link(Box::new(owned::Link {
        attrs: x.attrs.take(),
        data: Some(Box::new(marked_data(
            x.data.take(),
            HEADING_NUMBERS,
            FrozenUse::Xref {
                key: x.key.as_str(),
            },
        ))),
        dir: x.dir.take(),
        href: x.href.take(),
        lang: x.lang.take(),
        metadata: x.metadata.take(),
        pos: x.pos.take(),
        segments: x.segments.take(),
        children: children.into(),
        ..Default::default()
    })))
}

/// The derived title of the first heading with each id, read before any
/// transform edits a title (C2-I-096), slots included.
pub(super) fn heading_texts(doc: &mut owned::Document) -> Titles {
    let mut by_id: BTreeMap<String, Vec<Node>> = BTreeMap::new();
    visit_mut(&mut doc.children, View::Shown, |node| {
        if let Node::Heading(h) = node
            && let Some(id) = heading_id(h)
        {
            by_id.entry(id).or_insert_with(|| derived(&h.children));
        }
        true
    });
    Titles::new(by_id)
}

/// Where a copy of a title goes. A fallback takes core content only (C2-X-022).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Place {
    Shown,
    Fallback,
}

/// Heading titles by id and the copies a cross-reference writes of them.
pub(super) struct Titles {
    texts: BTreeMap<String, Vec<Node>>,
    plain: HashMap<String, String>,
    frozen: BTreeMap<Place, HashMap<String, Vec<Node>>>,
    frozen_json: BTreeMap<Place, HashMap<String, Vec<Value>>>,
}

impl Titles {
    pub(super) fn new(texts: BTreeMap<String, Vec<Node>>) -> Self {
        Self {
            texts,
            plain: HashMap::new(),
            frozen: BTreeMap::new(),
            frozen_json: BTreeMap::new(),
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.texts.is_empty()
    }

    fn plain(&mut self, key: &str) -> Option<String> {
        if let Some(text) = self.plain.get(key) {
            return Some(text.clone());
        }
        let mut text = String::new();
        plain_text(self.texts.get(key)?, &mut text, 0);
        self.plain.insert(key.to_string(), text.clone());
        Some(text)
    }

    /// carve#6540: a copy of `title` in which a cross-reference to a heading
    /// is a link holding that heading's plain title, so nothing is copied again.
    pub(super) fn copy(&mut self, title: &[Node], owner: &str) -> Vec<Node> {
        let mut nodes = title.to_vec();
        visit_mut(&mut nodes, View::All, |node| {
            let Node::Xref(x) = &*node else {
                return true;
            };
            if !is_title_xref(x) {
                return true;
            }
            let Some(plain) = self.plain(x.key.as_str()) else {
                return true;
            };
            *node = Node::Link(Box::new(owned::Link {
                href: Some(format!("#{}", x.key.as_str()).into()),
                attrs: x.attrs.clone(),
                data: Some(Box::new(marked_data(
                    x.data.clone(),
                    owner,
                    FrozenUse::Xref {
                        key: x.key.as_str(),
                    },
                ))),
                children: std::iter::once(text(plain, None)).collect(),
                ..Default::default()
            }));
            false
        });
        nodes
    }

    /// The children of the link a title cross-reference to `key` becomes.
    fn frozen(&mut self, key: &str, place: Place, owner: &str) -> Option<&[Node]> {
        if !self.frozen.entry(place).or_default().contains_key(key) {
            let title = self.texts.get(key)?.clone();
            let mut copy = self.copy(&title, owner);
            if place == Place::Fallback {
                let mut core = owned::Children::from(copy);
                core_fallback::lower(&mut core);
                copy = core.into_iter().collect();
            }
            self.frozen
                .entry(place)
                .or_default()
                .insert(key.to_string(), copy);
        }
        self.frozen.get(&place)?.get(key).map(Vec::as_slice)
    }

    pub(super) fn frozen_json(&mut self, key: &str, place: Place, owner: &str) -> Option<&[Value]> {
        if !self.frozen_json.entry(place).or_default().contains_key(key) {
            let json = self
                .frozen(key, place, owner)?
                .iter()
                .filter_map(|n| crate::ast::owned::to_value(n).ok())
                .collect();
            self.frozen_json
                .entry(place)
                .or_default()
                .insert(key.to_string(), json);
        }
        self.frozen_json.get(&place)?.get(key).map(Vec::as_slice)
    }
}

pub(super) fn freeze_xrefs(doc: &mut owned::Document, titles: &mut Titles, owner: &str) {
    if titles.is_empty() {
        return;
    }
    visit_mut(&mut doc.children, View::Shown, |node| {
        let fallback = match node {
            Node::BlockExtension(ext) => Some(&mut ext.fallback),
            Node::InlineExtension(ext) => ext.fallback.as_mut(),
            _ => None,
        };
        if let Some(fallback) = fallback {
            visit_mut(fallback, View::All, |node| {
                !freeze_xref(node, titles, Place::Fallback, owner)
            });
        }
        !freeze_xref(node, titles, Place::Shown, owner)
    });
}

/// Whether `node` was a cross-reference to a title and is now a link.
fn freeze_xref(node: &mut Node, titles: &mut Titles, place: Place, owner: &str) -> bool {
    let Node::Xref(x) = &*node else {
        return false;
    };
    if !is_title_xref(x) {
        return false;
    }
    let key = x.key.to_string();
    let Some(children) = titles.frozen(&key, place, owner) else {
        return false;
    };
    *node = Node::Link(Box::new(owned::Link {
        href: Some(format!("#{key}").into()),
        attrs: x.attrs.clone(),
        data: Some(Box::new(marked_data(
            x.data.clone(),
            owner,
            FrozenUse::Xref { key: &key },
        ))),
        children: children.iter().cloned().collect(),
        ..Default::default()
    }));
    true
}

type Entry = (u8, String, Vec<Node>);

pub(super) const PLACEMENT: &str = "carve.tocPlacement";
/// C2-X-053: a placed table also has the title and the body of the directive.
pub(super) const PLACEMENT_SLOTS: &[&str] = &["title", "body", "list"];
const PLACEMENT_BUDGET_BYTES: usize = 1_000_000;
const PLACEMENT_BUDGET_FACTOR: usize = 8;
/// What its declaration adds to the carve-js view before it measures it.
const PLACEMENT_DECLARATION: &str = r#"{"name":"carve.tocPlacement","version":"1","required":false,"slots":["title","body","list"]}"#;

/// One window's list, shared by every placement of that window, and what
/// writing it once costs (carve#7241).
struct Plan {
    list: Option<Node>,
    cost: usize,
    entries: usize,
}

/// The placements of one document: every placement draws on one output budget.
struct Placer<'e> {
    entries: &'e [Entry],
    repeated: bool,
    plans: HashMap<(u8, u8), Plan>,
    left: usize,
    open_levels: Vec<u8>,
}

pub(super) fn place_tocs(doc: &mut owned::Document) {
    let entries: Vec<Entry> = doc
        .children
        .iter()
        .filter_map(|node| {
            let Node::Heading(h) = node else {
                return None;
            };
            let level = u8::try_from(h.level).unwrap_or(0);
            Some((level, heading_id(h)?, derived(&h.children)))
        })
        .collect();
    let directives = count_tocs(&doc.children);
    if directives == 0 {
        return;
    }
    let mut placer = Placer {
        entries: &entries,
        repeated: directives > 1,
        plans: HashMap::new(),
        left: placement_budget(doc, directives),
        open_levels: Vec::new(),
    };
    placer.place(&mut doc.children, 1);
    declare(doc, PLACEMENT, PLACEMENT_SLOTS);
}

/// carve-js bounds repeated placements by the smaller of the claimed source
/// length and the view's JSON, since a supplied tree may claim any length.
fn placement_budget(doc: &owned::Document, directives: usize) -> usize {
    let source = usize::try_from(doc.src_byte_length.unwrap_or(0)).unwrap_or(0);
    // Below this the floor wins whatever the view measures.
    let bytes = if directives == 1
        || source.saturating_mul(PLACEMENT_BUDGET_FACTOR) <= PLACEMENT_BUDGET_BYTES
    {
        source
    } else {
        source.min(declared_view_length(doc))
    };
    PLACEMENT_BUDGET_BYTES.max(PLACEMENT_BUDGET_FACTOR.saturating_mul(bytes))
}

fn declared_view_length(doc: &owned::Document) -> usize {
    let length =
        serde_json::to_vec(&crate::ast::owned::Ser(doc)).map_or(usize::MAX, |json| json.len());
    match &doc.extensions {
        None => length + r#","extensions":[]"#.len() + PLACEMENT_DECLARATION.len(),
        Some(list) if list.is_empty() => length + PLACEMENT_DECLARATION.len(),
        Some(list) if !list.iter().any(|e| e.name == "carve.tocPlacement") => {
            length + 1 + PLACEMENT_DECLARATION.len()
        }
        Some(_) => length,
    }
}

fn is_toc(node: &Node) -> bool {
    matches!(node, Node::Directive(d) if d.kind == DirectiveKind::Toc)
}

/// The toc directives in `nodes` and below, slots included, fallbacks not.
fn count_tocs(nodes: &[Node]) -> usize {
    let mut count = 0;
    let mut walk = Walk::new(nodes, ());
    while let Some((node, ())) = walk.next() {
        count += usize::from(is_toc(node));
        walk.enter(node, View::Shown, &());
    }
    count
}

impl Placer<'_> {
    /// Places the toc directives in `nodes` and below; `ancestors` counts the
    /// nodes above them, the document included.
    fn place(&mut self, nodes: &mut [Node], ancestors: usize) {
        let mut walk = WalkMut::new(nodes, ancestors);
        while let Some((node, ancestors)) = walk.next() {
            if ancestors == 1
                && let Node::Heading(h) = &*node
            {
                let level = u8::try_from(h.level).unwrap_or(0);
                while self.open_levels.last().is_some_and(|open| *open >= level) {
                    self.open_levels.pop();
                }
                self.open_levels.push(level);
            }
            if let Node::Directive(d) = node
                && d.kind == DirectiveKind::Toc
            {
                // The authored body renders before this nav: nested placements first, then this one.
                let fallback_body = d.children.clone();
                self.place(&mut d.children, ancestors + 1);
                let depth = self.open_levels.len() + ancestors - 1;
                *node = self.placed(d, depth, fallback_body);
                continue;
            }
            walk.enter(node, View::Shown, &(ancestors + 1));
        }
    }

    fn plan(&mut self, low: u8, high: u8) -> &Plan {
        let (entries, repeated) = (self.entries, self.repeated);
        self.plans.entry((low, high)).or_insert_with(|| {
            let selected: Vec<_> = entries
                .iter()
                .filter(|(level, _, _)| *level >= low && *level <= high)
                .collect();
            let list = list(&selected);
            let list_json = list
                .as_ref()
                .filter(|_| repeated)
                .and_then(|l| crate::ast::owned::to_value(l).ok());
            let cost = match (&list_json, repeated) {
                (Some(json), true) => simple_list_cost(&selected, low).unwrap_or_else(|| {
                    json_length(&strip_positions(json.clone())).saturating_mul(6) + 512
                }),
                _ => 0,
            };
            Plan {
                list,
                cost,
                entries: selected.len(),
            }
        })
    }

    /// A `toc` directive as the placed table of contents, charging its list to the budget.
    fn placed(
        &mut self,
        d: &mut owned::Directive,
        depth: usize,
        fallback_body: owned::Children,
    ) -> Node {
        let authored = if d.attrs.is_none() && d.title.is_none() && d.group_label.is_none() {
            0
        } else {
            json_length(&json!([
                crate::ast::owned::Ser(&d.attrs),
                crate::ast::owned::Ser(&d.title),
                d.group_label
            ]))
            .saturating_mul(6)
        };
        let mut attrs = d.attrs.take().map(|a| *a).unwrap_or_default();
        let (low, high) = window(&attrs);
        let left = self.left;
        let plan = self.plan(low, high);
        let cost = plan.cost + 2 * depth * plan.entries + authored;
        let included = plan.list.is_some() && cost <= left;
        let list = if included { plan.list.clone() } else { None };
        if included {
            self.left -= cost;
        }
        attrs.classes.retain(|c| c != "toc");
        attrs.classes.insert(0, "toc".into());
        attrs
            .key_values
            .retain(|(k, _)| !matches!(k.as_str(), "from" | "to" | "depth"));
        let title = d.title.take().unwrap_or_default();
        let body = std::mem::take(&mut d.children);
        let slots: owned::ExtensionSlots = [
            ("title", title.clone()),
            ("body", body),
            ("list", list.iter().cloned().collect()),
        ]
        .into_iter()
        .collect();
        let mut fallback = Vec::new();
        if !title.is_empty() {
            fallback.push(Node::Paragraph(Box::new(owned::Paragraph {
                children: std::iter::once(Node::Strong(Box::new(owned::Strong {
                    children: title,
                    ..Default::default()
                })))
                .collect(),
                ..Default::default()
            })));
        }
        fallback.extend(fallback_body);
        fallback.extend(list);
        let mut fallback = owned::Children::from(fallback);
        core_fallback::lower(&mut fallback);
        Node::BlockExtension(Box::new(owned::BlockExtension {
            name: "carve.tocPlacement".into(),
            version: "1".into(),
            attrs: Some(Box::new(attrs)),
            slots: Some(slots),
            fallback,
            lang: d.lang.take(),
            dir: d.dir.take(),
            pos: d.pos.take(),
            props: d
                .group_label
                .take()
                .map(|label| std::iter::once(("label".to_string(), Value::from(label))).collect()),
            ..Default::default()
        }))
    }
}

/// The headings window of `{depth=N}` or `{from=X to=Y}`.
fn window(attrs: &Attrs) -> (u8, u8) {
    let value = |key: &str| {
        attrs
            .key_values
            .iter()
            .find(|(k, _)| k == key)
            .and_then(|(_, v)| v.parse::<u8>().ok())
            .map(|n| n.clamp(1, 6))
    };
    if value("from").is_some() || value("to").is_some() {
        let a = value("from").unwrap_or(1);
        let b = value("to").unwrap_or(6);
        (a.min(b), a.max(b))
    } else {
        (1, value("depth").unwrap_or(6))
    }
}

/// The written bytes of a list of safe ids and plain safe text: link and item
/// tags, a line break and indentation per entry, a nested list's open and close.
fn simple_list_cost(selected: &[&Entry], low: u8) -> Option<usize> {
    let mut cost = 64;
    let mut previous = 0;
    for (level, id, title) in selected {
        if !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return None;
        }
        let mut text = 0;
        for inline in title {
            text += safe_text_len(inline)?;
        }
        cost += id.len() + text + 42 + 2 * usize::from(level.saturating_sub(low));
        if previous != 0 && *level > previous {
            cost += 30;
        }
        previous = *level;
    }
    Some(cost)
}

/// The length of a plain text node of letters, digits, spaces and `_`.
fn safe_text_len(inline: &Node) -> Option<usize> {
    let Node::Text(t) = inline else {
        return None;
    };
    let plain = t.attrs.is_none()
        && t.data.is_none()
        && t.dir.is_none()
        && t.lang.is_none()
        && t.metadata.is_none();
    let safe = t
        .value
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b' ' || b == b'_');
    (plain && safe).then(|| t.value.len())
}

/// The JSON without positions: they do not render in the list.
fn strip_positions(mut value: Value) -> Value {
    fn strip(value: &mut Value) {
        match value {
            Value::Array(items) => items.iter_mut().for_each(strip),
            Value::Object(map) => {
                map.remove("pos");
                map.remove("segments");
                map.values_mut().for_each(strip);
            }
            _ => {}
        }
    }
    strip(&mut value);
    value
}

fn json_length(value: &Value) -> usize {
    serde_json::to_vec(value).map_or(usize::MAX, |json| json.len())
}

/// [`super::list_node`] of owned entries, unordered.
fn list(entries: &[&(u8, String, Vec<Node>)]) -> Option<Node> {
    nest(
        entries.iter().map(|(level, id, title)| {
            let link = Node::Link(Box::new(owned::Link {
                href: Some(format!("#{id}").into()),
                children: title.clone().into(),
                ..Default::default()
            }));
            let paragraph = Node::Paragraph(Box::new(owned::Paragraph {
                children: std::iter::once(link).collect(),
                ..Default::default()
            }));
            let item = Node::ListItem(Box::new(owned::ListItem {
                children: std::iter::once(paragraph).collect(),
                ..Default::default()
            }));
            (*level, item)
        }),
        &|items| {
            Node::List(Box::new(owned::List {
                marker: owned::Marker {
                    kind: "bullet".into(),
                    bullet: Some("-".into()),
                    ..Default::default()
                },
                spacing: crate::ast::ListSpacing::Tight,
                children: items.into(),
                ..Default::default()
            }))
        },
        &|item, list| {
            if let Some(children) = item.children_mut() {
                children.push(list);
            }
        },
    )
}
