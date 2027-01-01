//! `heading_numbers` and `toc_placement` on the owned render view (carve-rs#4700).
//! The walks visit what the JSON `visit` and `rewrite` of the parent module
//! visit, extension slots included.

use super::references::{frozen_xref, marked_data};
use super::titles::{self, Heading, Title, Titles, each_top};
use super::{CrossrefStyle, HeadingNumbersOptions, count_heading, nest};
use crate::api::extensions::core_fallback;
use crate::ast::owned::{self, Attrs, Node};
use crate::ast::{DirectiveKind, XrefDisplay, XrefNamespace};
use crate::resolve::files::COPY_FILE;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};

/// Each node before what it holds, then its extension slots. `f` returns
/// false to leave what a node holds unvisited; `fallback` enters fallbacks.
pub(super) fn walk(nodes: &mut [Node], fallback: bool, f: &mut dyn FnMut(&mut Node) -> bool) {
    for node in nodes {
        walk_node(node, fallback, f);
    }
}

fn walk_node(node: &mut Node, fallback: bool, f: &mut dyn FnMut(&mut Node) -> bool) {
    if !f(node) {
        return;
    }
    each_child(node, fallback, &mut |child| walk_node(child, fallback, f));
    each_slot_node(node, &mut |child| walk_node(child, fallback, f));
}

/// Calls `f` with every node of the extension slots of `node`.
pub(super) fn each_slot_node(node: &mut Node, f: &mut dyn FnMut(&mut Node)) {
    for slot in slots(node)
        .into_iter()
        .flat_map(owned::ExtensionSlots::iter_mut)
    {
        slot.nodes.iter_mut().for_each(&mut *f);
    }
}

pub(super) fn each_child(node: &mut Node, fallback: bool, f: &mut dyn FnMut(&mut Node)) {
    match node {
        Node::BlockExtension(e) if !fallback => e.children.iter_mut().for_each(f),
        Node::InlineExtension(e) if !fallback => e.children.iter_mut().for_each(f),
        _ => node.for_each_child_mut(f),
    }
}

pub(super) fn slots(node: &mut Node) -> Option<&mut owned::ExtensionSlots> {
    match node {
        Node::BlockExtension(e) => e.slots.as_mut(),
        Node::InlineExtension(e) => e.slots.as_mut(),
        _ => None,
    }
}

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
    copy.iter_mut().for_each(clean);
    if let Some(Node::Text(first)) = copy.first_mut() {
        first.value = first.value.trim_start().to_string().into();
    }
    if let Some(Node::Text(last)) = copy.last_mut() {
        last.value = last.value.trim_end().to_string().into();
    }
    copy.retain(|node| !matches!(node, Node::Text(text) if text.value.is_empty()));
    copy
}

fn clean(node: &mut Node) {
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
    node.for_each_child_mut(&mut clean);
    each_slot_node(node, &mut clean);
}

pub(super) fn text(value: String, data: Option<Value>) -> Node {
    Node::Text(Box::new(owned::Text {
        value: value.into(),
        data: data.map(Box::new),
        ..Default::default()
    }))
}

pub(super) fn number_headings(
    doc: &mut owned::Document,
    min_level: u8,
    headings: &[Heading],
) -> BTreeMap<String, (String, Title)> {
    let mut levels: Vec<usize> = Vec::new();
    let mut counts: Vec<usize> = Vec::new();
    let mut labels = BTreeMap::new();
    let mut titles = headings.iter().filter(|heading| heading.top);
    // carve#6531: only top-level headings, the ones a section wraps (C2-H-026), and a number counts depth, not level.
    each_top(&mut doc.children, &mut |h| {
        let title = titles.next();
        let level = usize::try_from(h.level).unwrap_or(0);
        if level < usize::from(min_level.max(1)) || level > 6 {
            return;
        }
        if h.attrs
            .as_ref()
            .is_some_and(|a| a.classes.iter().any(|c| c == "unnumbered"))
        {
            return;
        }
        let number = count_heading(&mut levels, &mut counts, level);
        if let Some(id) = heading_id(h) {
            // C2-H-024: a duplicate id names its first heading.
            labels.entry(id.clone()).or_insert_with(|| {
                let title = title.map(|heading| heading.title.clone());
                (number.clone(), title.unwrap_or_default())
            });
            if h.attrs.as_ref().and_then(|a| a.id.as_ref()).is_none() {
                h.attrs.get_or_insert_with(Box::default).id = Some(id);
            }
        }
        let chrome = || Some(json!({"carve.headingNumbers":"chrome"}));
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
    });
    labels
}

pub(super) fn is_title_xref(x: &owned::Xref) -> bool {
    x.namespace == XrefNamespace::Heading && x.display.is_none_or(|d| d == XrefDisplay::Title)
}

pub(super) fn number_xrefs(
    doc: &mut owned::Document,
    labels: &BTreeMap<String, (String, Title)>,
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
    for node in &mut doc.children {
        cx.node(node);
    }
}

/// The numbering walk: [`walk`] without fallbacks. It does not enter the
/// link a reference becomes, and the title it copies holds no reference
/// (carve#6540), so the output stays linear in the input.
struct Numbering<'x> {
    labels: &'x BTreeMap<String, (String, Title)>,
    copies: HashMap<String, Vec<Node>>,
    titles: &'x mut Titles,
    options: &'x HeadingNumbersOptions,
}

impl Numbering<'_> {
    fn node(&mut self, node: &mut Node) {
        if let Node::Xref(x) = &mut *node
            && is_title_xref(x)
            && let Some((number, title)) = self.labels.get(x.key.as_str())
        {
            let copy = match self.options.crossref {
                CrossrefStyle::NumberTitle => {
                    let titles = &mut *self.titles;
                    self.copies
                        .entry(x.key.to_string())
                        .or_insert_with(|| titles.copy(&title.nodes, "carve.headingNumbers"))
                        .as_slice()
                }
                _ => &[],
            };
            if let Some(mut link) = numbered(x, number, copy, self.options) {
                if let Node::Link(link) = &mut link
                    && !copy.is_empty()
                {
                    title.mark(&mut link.data);
                }
                *node = link;
            }
            return;
        }
        match node {
            Node::BlockExtension(e) => e.children.iter_mut().for_each(|c| self.node(c)),
            Node::InlineExtension(e) => e.children.iter_mut().for_each(|c| self.node(c)),
            _ => node.for_each_child_mut(&mut |c| self.node(c)),
        }
        each_slot_node(node, &mut |c| self.node(c));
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
            "carve.headingNumbers",
            frozen_xref(x.key.as_str()),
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

pub(super) fn freeze_xrefs(doc: &mut owned::Document, titles: &mut Titles, owner: &str) {
    if titles.is_empty() {
        return;
    }
    walk(&mut doc.children, true, &mut |node| {
        let Node::Xref(x) = &*node else {
            return true;
        };
        if !is_title_xref(x) {
            return true;
        }
        let key = x.key.to_string();
        let Some(children) = titles.frozen(&key, owner) else {
            return true;
        };
        let children = children.iter().cloned().collect();
        let mut data = Some(Box::new(marked_data(
            x.data.clone(),
            owner,
            frozen_xref(&key),
        )));
        if let Some(title) = titles.title(&key) {
            title.mark(&mut data);
        }
        *node = Node::Link(Box::new(owned::Link {
            href: Some(format!("#{key}").into()),
            attrs: x.attrs.clone(),
            data,
            children,
            ..Default::default()
        }));
        false
    });
}

/// A heading that a table of contents lists.
pub(super) struct Entry {
    pub(super) level: u8,
    id: String,
    title: Title,
}

/// The top-level headings with an id, those of an expanded include in its place (C2-X-077).
pub(super) fn entries(doc: &mut owned::Document) -> Vec<Entry> {
    let headings = titles::headings(doc, true);
    titles::declare(doc, &headings);
    headings
        .into_iter()
        .filter_map(|heading| {
            Some(Entry {
                level: heading.level,
                id: heading.id?,
                title: heading.title,
            })
        })
        .collect()
}

pub(super) const PLACEMENT: &str = "carve.tocPlacement";
/// C2-X-053: a placed table also has the title and the body of the directive.
pub(super) const PLACEMENT_SLOTS: &[&str] = &["title", "body", "list"];
const PLACEMENT_BUDGET_BYTES: usize = 1_000_000;
const PLACEMENT_BUDGET_FACTOR: usize = 8;
/// What `declare` adds to the carve-js view before it measures it.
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
    let directives: usize = doc.children.iter().map(count_tocs).sum();
    if directives == 0 {
        return;
    }
    let entries = entries(doc);
    let mut placer = Placer {
        entries: &entries,
        repeated: directives > 1,
        plans: HashMap::new(),
        left: placement_budget(doc, directives),
        open_levels: Vec::new(),
    };
    for node in &mut doc.children {
        placer.node(node, 1, true);
    }
    declare(doc, PLACEMENT, PLACEMENT_SLOTS);
}

/// C2-X-054: declares an extension whose nodes a transform inserted. C2-A-017: a later one reads its slot order there.
pub(super) fn declare(doc: &mut owned::Document, name: &str, slots: &[&str]) {
    let list = doc.extensions.get_or_insert_default();
    if !list.iter().any(|e| e.name == name) {
        list.push(super::super::declaration(name, slots));
        list.sort_by(|a, b| a.name.cmp(&b.name));
    }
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

/// The toc directives below `node`, slots included, fallbacks not.
fn count_tocs(node: &Node) -> usize {
    let mut count = usize::from(is_toc(node));
    match node {
        Node::BlockExtension(e) => {
            count += e.children.iter().map(count_tocs).sum::<usize>();
            count += slot_tocs(e.slots.as_ref());
        }
        Node::InlineExtension(e) => {
            count += e.children.iter().map(count_tocs).sum::<usize>();
            count += slot_tocs(e.slots.as_ref());
        }
        _ => node.for_each_child(&mut |child| count += count_tocs(child)),
    }
    count
}

fn slot_tocs(slots: Option<&owned::ExtensionSlots>) -> usize {
    slots
        .into_iter()
        .flatten()
        .flat_map(|slot| &slot.nodes)
        .map(count_tocs)
        .sum()
}

impl Placer<'_> {
    /// Places the toc directives at and below `node`; `ancestors` counts the
    /// nodes above it, the document included, and `top` says whether all of them are expanded includes.
    fn node(&mut self, node: &mut Node, ancestors: usize, top: bool) {
        if top && let Node::Heading(h) = &*node {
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
            for child in &mut d.children {
                self.node(child, ancestors + 1, false);
            }
            let depth = self.open_levels.len() + ancestors - 1;
            *node = self.placed(d, depth, fallback_body);
            return;
        }
        match node {
            Node::BlockExtension(e) => {
                for child in &mut e.children {
                    self.node(child, ancestors + 1, false);
                }
            }
            Node::InlineExtension(e) => {
                for child in &mut e.children {
                    self.node(child, ancestors + 1, false);
                }
            }
            _ => {
                let top =
                    top && matches!(node, Node::Include(include) if include.children.is_some());
                node.for_each_child_mut(&mut |child| self.node(child, ancestors + 1, top));
            }
        }
        each_slot_node(node, &mut |child| self.node(child, ancestors + 1, false));
    }

    fn plan(&mut self, low: u8, high: u8) -> &Plan {
        let (entries, repeated) = (self.entries, self.repeated);
        self.plans.entry((low, high)).or_insert_with(|| {
            let selected: Vec<_> = entries
                .iter()
                .filter(|entry| entry.level >= low && entry.level <= high)
                .collect();
            let list = list(selected.iter().copied(), false);
            let list_json = list
                .as_ref()
                .filter(|_| repeated)
                .and_then(|l| crate::ast::owned::to_value(l).ok());
            let cost = match (&list_json, repeated) {
                (Some(json), true) => simple_list_cost(&selected, low).unwrap_or_else(|| {
                    json_length(&strip_unwritten(json.clone())).saturating_mul(6) + 512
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
    for Entry { level, id, title } in selected {
        if !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return None;
        }
        let mut text = 0;
        for inline in &title.nodes {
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

/// The JSON without what the list does not write: positions and the files of the titles.
fn strip_unwritten(mut value: Value) -> Value {
    fn strip(value: &mut Value) {
        match value {
            Value::Array(items) => items.iter_mut().for_each(strip),
            Value::Object(map) => {
                map.remove("pos");
                map.remove("segments");
                if let Some(Value::Object(data)) = map.get_mut("data")
                    && data.remove(COPY_FILE).is_some()
                    && data.is_empty()
                {
                    map.remove("data");
                }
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

/// The list of links to the headings, nested by depth.
pub(super) fn list<'e>(entries: impl Iterator<Item = &'e Entry>, ordered: bool) -> Option<Node> {
    nest(
        entries.map(|Entry { level, id, title }| {
            let mut link = owned::Link {
                href: Some(format!("#{id}").into()),
                children: title.nodes.clone().into(),
                ..Default::default()
            };
            title.mark(&mut link.data);
            let paragraph = Node::Paragraph(Box::new(owned::Paragraph {
                children: std::iter::once(Node::Link(Box::new(link))).collect(),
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
                marker: marker(ordered),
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

fn marker(ordered: bool) -> owned::Marker {
    if ordered {
        owned::Marker {
            kind: "ordered".into(),
            style: Some("1".into()),
            delimiter: Some(".".into()),
            ..Default::default()
        }
    } else {
        owned::Marker {
            kind: "bullet".into(),
            bullet: Some("-".into()),
            ..Default::default()
        }
    }
}
