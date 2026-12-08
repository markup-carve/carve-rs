//! Opt-in navigation and link transforms carried forward from the 0.1 host.

use super::{Bundle, declaration};
use crate::api::extension::EngineTransform;
use crate::api::extension::JsonRenderer;
use crate::api::extension::engine_transform;
use crate::api::{Channel, DocumentTransform, Error, Extension, RenderContext, Tree};
use references::{Reference, frozen_xref, marked_data};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::fmt::Write as _;

mod references;
mod tree;

fn bundle(name: &str, transform: impl EngineTransform + 'static) -> Bundle {
    Bundle {
        extensions: vec![Extension {
            trusted_raw: true,
            declaration: declaration(name, &[]),
            renderers: Vec::new(),
            transform: Some(engine_transform(Box::new(transform))),
        }],
        ..Bundle::default()
    }
}

fn edit(view: &Tree, f: impl FnOnce(&mut Value)) -> Result<Tree, Error> {
    let mut doc = view.value()?;
    f(&mut doc);
    Tree::trusted_view(doc, view.top.clone())
}

fn visit(value: &mut Value, f: &mut impl FnMut(&mut Map<String, Value>)) {
    match value {
        Value::Array(items) => {
            for item in items {
                visit(item, f);
            }
        }
        Value::Object(map) => {
            if map.contains_key("type") {
                f(map);
            }
            for (key, child) in map.iter_mut() {
                if !matches!(
                    key.as_str(),
                    "fallback" | "source" | "payload" | "props" | "pos" | "attrs"
                ) {
                    visit(child, f);
                }
            }
        }
        _ => {}
    }
}

fn rewrite(
    value: &mut Value,
    parents: &mut Vec<String>,
    f: &mut impl FnMut(&Value, &[String]) -> Option<Vec<Value>>,
) {
    match value {
        Value::Array(items) => {
            let mut at = 0;
            while at < items.len() {
                let Some(current) = items.get(at) else {
                    break;
                };
                if let Some(replacement) = f(current, parents) {
                    let count = replacement.len();
                    items.splice(at..=at, replacement);
                    at += count;
                } else {
                    if let Some(current) = items.get_mut(at) {
                        rewrite(current, parents, f);
                    }
                    at += 1;
                }
            }
        }
        Value::Object(map) => {
            let name = map
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            parents.push(name);
            for (key, child) in map.iter_mut() {
                if !matches!(
                    key.as_str(),
                    "source" | "payload" | "props" | "pos" | "attrs"
                ) {
                    rewrite(child, parents, f);
                }
            }
            parents.pop();
        }
        _ => {}
    }
}

fn attrs(map: &mut Map<String, Value>) -> Option<&mut Map<String, Value>> {
    map.entry("attrs")
        .or_insert_with(|| json!({}))
        .as_object_mut()
}

fn key(attrs: &mut Map<String, Value>, name: &str, value: &str) {
    let Some(keys) = attrs
        .entry("keyValues")
        .or_insert_with(|| json!([]))
        .as_array_mut()
    else {
        return;
    };
    keys.retain(|v| {
        !v.get(0)
            .and_then(Value::as_str)
            .is_some_and(|k| k.eq_ignore_ascii_case(name))
    });
    keys.push(json!([name, value]));
}

fn derived(nodes: &[Value]) -> Vec<Value> {
    nodes
        .iter()
        .filter(|node| {
            !node
                .get("data")
                .and_then(Value::as_object)
                .is_some_and(|data| data.values().any(|v| v.as_str() == Some("chrome")))
                && !matches!(
                    node.get("type").and_then(Value::as_str),
                    Some("footnote_ref" | "inline_footnote")
                )
        })
        .cloned()
        .collect()
}

fn freeze_xrefs(doc: &mut Value, owner: &str) {
    let mut by_id = BTreeMap::new();
    visit_read(doc, &mut |node| heading_title(node, &mut by_id));
    if by_id.is_empty() {
        return;
    }
    let mut titles = tree::Titles::new(
        by_id
            .into_iter()
            .map(|(id, title)| {
                let title = crate::ast::owned::from_value(Value::Array(title)).unwrap_or_default();
                (id, title)
            })
            .collect(),
    );
    rewrite(doc, &mut Vec::new(), &mut |node, _| {
        let key = title_xref_key(node)?;
        let children = titles.frozen_json(key, owner)?.to_vec();
        Some(vec![frozen_xref_link(node, key, children, owner)])
    });
}

fn frozen_xref_link(node: &Value, key: &str, children: Vec<Value>, owner: &str) -> Value {
    let mut link = Map::new();
    link.insert("type".into(), "link".into());
    link.insert("href".into(), format!("#{key}").into());
    link.insert("children".into(), Value::Array(children));
    if let Some(attrs) = node.get("attrs") {
        link.insert("attrs".into(), attrs.clone());
    }
    link.insert(
        "data".into(),
        marked_data(
            node.get("data").cloned().map(Box::new),
            owner,
            frozen_xref(key),
        ),
    );
    Value::Object(link)
}

/// Records the title of the first heading with an id.
fn heading_title(node: &Map<String, Value>, by_id: &mut BTreeMap<String, Vec<Value>>) {
    if node.get("type").and_then(Value::as_str) == Some("heading")
        && let Some(id) = heading_id(node)
    {
        by_id.entry(id).or_insert_with(|| {
            node.get("children")
                .and_then(Value::as_array)
                .map_or_else(Vec::new, |nodes| derived(nodes))
        });
    }
}

/// The key of a title cross-reference to a heading.
fn title_xref_key(node: &Value) -> Option<&str> {
    if node.get("type").and_then(Value::as_str) != Some("xref")
        || node.get("namespace").and_then(Value::as_str) != Some("heading")
        || node
            .get("display")
            .and_then(Value::as_str)
            .is_some_and(|v| v != "title")
    {
        return None;
    }
    node.get("key").and_then(Value::as_str)
}

fn heading_id(map: &Map<String, Value>) -> Option<String> {
    map.get("attrs")
        .and_then(|v| v.get("id"))
        .and_then(Value::as_str)
        .or_else(|| map.get("generatedId").and_then(Value::as_str))
        .map(str::to_string)
}

/// The default target and relation of external HTTP links.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct ExternalLinksOptions {
    /// The target of generated links.
    pub target: String,
    /// The `rel` tokens of each external link; default `noopener` and `noreferrer`.
    pub rel: Vec<String>,
    /// Whether generated links carry `nofollow`.
    pub nofollow: bool,
}
impl Default for ExternalLinksOptions {
    fn default() -> Self {
        Self {
            target: "_blank".into(),
            rel: vec!["noopener".into(), "noreferrer".into()],
            nofollow: false,
        }
    }
}
struct ExternalLinks(ExternalLinksOptions);
impl DocumentTransform for ExternalLinks {
    fn transform(&self, view: Tree) -> Result<Tree, Error> {
        edit(&view, |doc| {
            rewrite(doc, &mut Vec::new(), &mut |node, _| {
                if !matches!(
                    node.get("type").and_then(Value::as_str),
                    Some("link" | "autolink")
                ) {
                    return None;
                }
                let href = node.get("href").and_then(Value::as_str)?;
                if !href.to_ascii_lowercase().starts_with("http://")
                    && !href.to_ascii_lowercase().starts_with("https://")
                {
                    return None;
                }
                let target = self.0.target.clone();
                let mut rel = self.0.rel.join(" ");
                if self.0.nofollow && !rel.split_whitespace().any(|s| s == "nofollow") {
                    if !rel.is_empty() {
                        rel.push(' ');
                    }
                    rel.push_str("nofollow");
                }
                let mut link = node.as_object().cloned().unwrap_or_default();
                if node.get("type").and_then(Value::as_str) == Some("autolink") {
                    link.insert("type".into(), "link".into());
                    link.insert("children".into(), json!([{"type":"text","value":node.get("text").and_then(Value::as_str).unwrap_or(href)}]));
                    link.remove("text");
                }
                let a = attrs(&mut link)?;
                if target.is_empty() {
                    if let Some(keys) = a.get_mut("keyValues").and_then(Value::as_array_mut) {
                        keys.retain(|v| {
                            !v.get(0)
                                .and_then(Value::as_str)
                                .is_some_and(|k| k.eq_ignore_ascii_case("target"))
                        });
                    }
                } else {
                    key(a, "target", &target);
                }
                key(a, "rel", &rel);
                Some(vec![Value::Object(link)])
            });
        })
    }
}

impl EngineTransform for ExternalLinks {}
/// Creates the `external_links` extension bundle.
#[must_use]
pub fn external_links(options: ExternalLinksOptions) -> Bundle {
    bundle("carve.externalLinks", ExternalLinks(options))
}

/// Options for heading permalinks.
#[derive(Debug, Clone)]
#[allow(clippy::struct_excessive_bools)] // independent public extension options
#[non_exhaustive]
pub struct HeadingPermalinksOptions {
    /// The symbol used by the permalink.
    pub symbol: String,
    /// The CSS class added to the output element.
    pub css_class: String,
    /// The accessible label on the generated link.
    pub aria_label: String,
    /// The heading levels that receive this feature.
    pub levels: Vec<u8>,
    /// Whether to put the feature before heading content.
    pub prepend: bool,
    /// Whether the feature appears only on hover.
    pub show_on_hover: bool,
    /// Whether clicking copies the heading URL.
    pub copy_to_clipboard: bool,
    /// Whether generated IDs are lowercased.
    pub lowercase_ids: bool,
}
impl Default for HeadingPermalinksOptions {
    fn default() -> Self {
        Self {
            symbol: "¶".into(),
            css_class: "permalink".into(),
            aria_label: "Permalink".into(),
            levels: vec![1, 2, 3, 4, 5, 6],
            prepend: false,
            show_on_hover: false,
            copy_to_clipboard: false,
            lowercase_ids: false,
        }
    }
}
struct HeadingPermalinks(HeadingPermalinksOptions);

/// Points the links to the generated ids that `lowercase_ids` lowers at the lowered ids.
fn retarget_lowered_ids(doc: &mut Value, levels: &[u8]) {
    let mut lowered = BTreeMap::new();
    visit_read(doc, &mut |node| {
        if node.get("type").and_then(Value::as_str) != Some("heading")
            || node.get("attrs").and_then(|a| a.get("id")).is_some()
            || !node
                .get("level")
                .and_then(Value::as_u64)
                .is_some_and(|n| levels.iter().any(|l| u64::from(*l) == n))
        {
            return;
        }
        if let Some(id) = heading_id(node) {
            let to = id.to_lowercase();
            if to != id {
                lowered.insert(format!("#{id}"), format!("#{to}"));
            }
        }
    });
    visit(doc, &mut |node| {
        if node.get("type").and_then(Value::as_str) == Some("link")
            && let Some(to) = node
                .get("href")
                .and_then(Value::as_str)
                .and_then(|href| lowered.get(href))
        {
            node.insert("href".into(), to.clone().into());
        }
    });
}
impl DocumentTransform for HeadingPermalinks {
    fn transform(&self, view: Tree) -> Result<Tree, Error> {
        let top = view.top.clone();
        let mut doc = view.into_document();
        references::freeze(&mut doc, "carve.headingPermalinks");
        edit(&Tree::lazy_view(doc, top), |doc| {
            freeze_xrefs(doc, "carve.headingPermalinks");
            if self.0.lowercase_ids {
                retarget_lowered_ids(doc, &self.0.levels);
            }
            visit(doc, &mut |node| {
                if node.get("type").and_then(Value::as_str) != Some("heading") {
                    return;
                }
                let level = node
                    .get("level")
                    .and_then(Value::as_u64)
                    .and_then(|n| u8::try_from(n).ok())
                    .unwrap_or(0);
                if !self.0.levels.contains(&level) {
                    return;
                }
                let Some(mut id) = heading_id(node) else {
                    return;
                };
                let has_explicit_id = node.get("attrs").and_then(|a| a.get("id")).is_some();
                if self.0.lowercase_ids && !has_explicit_id {
                    id = id.to_lowercase();
                }
                if !has_explicit_id && let Some(a) = attrs(node) {
                    a.insert("id".into(), id.clone().into());
                }
                let mut keys = vec![json!(["aria-label", self.0.aria_label])];
                if self.0.copy_to_clipboard {
                    keys.push(json!(["data-permalink-copy", ""]));
                }
                let anchor = json!({"type":"link", "href":format!("#{id}"), "data":{"carve.headingPermalinks":"chrome"},
                "attrs":{"classes":[self.0.css_class],"keyValues":keys},
                "children":[{"type":"text","value":self.0.symbol}]});
                let anchor = if self.0.show_on_hover {
                    json!({"type":"span","data":{"carve.headingPermalinks":"chrome"},"attrs":{"classes":["permalink-wrapper","permalink-hover"]},"children":[anchor]})
                } else {
                    anchor
                };
                if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
                    if self.0.prepend {
                        children.insert(0, json!({"type":"text","value":" ","data":{"carve.headingPermalinks":"chrome"}}));
                        children.insert(0, anchor);
                    } else {
                        children.push(json!({"type":"text","value":" ","data":{"carve.headingPermalinks":"chrome"}}));
                        children.push(anchor);
                    }
                }
            });
        })
    }
}

impl EngineTransform for HeadingPermalinks {}
/// Creates the `heading_permalinks` extension bundle.
#[must_use]
pub fn heading_permalinks(options: HeadingPermalinksOptions) -> Bundle {
    bundle("carve.headingPermalinks", HeadingPermalinks(options))
}

/// The display form of a heading cross reference.
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub enum CrossrefStyle {
    /// Selects the `Number` form.
    Number,
    /// Selects the `NumberTitle` form.
    #[default]
    NumberTitle,
    /// Selects the `Title` form.
    Title,
}
/// Options for heading numbering.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct HeadingNumbersOptions {
    /// The shallowest heading level included.
    pub min_level: u8,
    /// The visible or accessible label.
    pub label: String,
    /// The display form of cross references.
    pub crossref: CrossrefStyle,
}
impl Default for HeadingNumbersOptions {
    fn default() -> Self {
        Self {
            min_level: 1,
            label: "Section".into(),
            crossref: CrossrefStyle::NumberTitle,
        }
    }
}
struct HeadingNumbers(HeadingNumbersOptions);

/// Advances the depth counter for a heading at `level`; closing deeper headings continues their counter.
fn count_heading(levels: &mut Vec<usize>, counts: &mut Vec<usize>, level: usize) -> String {
    let mut closed = None;
    while levels.last().is_some_and(|last| *last > level) {
        levels.pop();
        closed = counts.pop();
    }
    if levels.last() == Some(&level) {
        if let Some(last) = counts.last_mut() {
            *last += 1;
        }
    } else {
        levels.push(level);
        counts.push(closed.map_or(1, |n| n + 1));
    }
    counts
        .iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(".")
}

/// A heading cross-reference as a link carrying the heading's number; true
/// when it changed.
fn number_xref(
    node: &mut Map<String, Value>,
    labels: &BTreeMap<String, (String, Vec<Value>)>,
    options: &HeadingNumbersOptions,
) -> bool {
    if node.get("type").and_then(Value::as_str) != Some("xref")
        || node.get("namespace").and_then(Value::as_str) != Some("heading")
        || node
            .get("display")
            .and_then(Value::as_str)
            .is_some_and(|d| d != "title")
    {
        return false;
    }
    let Some(key) = node.get("key").and_then(Value::as_str).map(str::to_string) else {
        return false;
    };
    let Some((number, title)) = labels.get(&key) else {
        return false;
    };
    let children = match options.crossref {
        CrossrefStyle::Number => {
            vec![json!({"type":"text","value":format!("{} {number}", options.label)})]
        }
        CrossrefStyle::NumberTitle => {
            let lead = json!({"type":"text","value":format!("{} {number} - ", options.label)});
            std::iter::once(lead).chain(title.iter().cloned()).collect()
        }
        CrossrefStyle::Title => return false,
    };
    node.insert("type".into(), "link".into());
    node.insert("children".into(), Value::Array(children));
    let data = marked_data(
        node.remove("data").map(Box::new),
        "carve.headingNumbers",
        frozen_xref(&key),
    );
    node.insert("data".into(), data);
    node.remove("namespace");
    node.remove("key");
    true
}

/// [`number_xref`] over a JSON slot, visiting what [`visit`] visits except
/// the link a reference becomes (carve#6540).
fn number_xrefs_json(
    value: &mut Value,
    labels: &BTreeMap<String, (String, Vec<Value>)>,
    options: &HeadingNumbersOptions,
) {
    match value {
        Value::Array(items) => {
            for item in items {
                number_xrefs_json(item, labels, options);
            }
        }
        Value::Object(map) => {
            if map.contains_key("type") && number_xref(map, labels, options) {
                return;
            }
            for (key, child) in map.iter_mut() {
                if !matches!(
                    key.as_str(),
                    "fallback" | "source" | "payload" | "props" | "pos" | "attrs"
                ) {
                    number_xrefs_json(child, labels, options);
                }
            }
        }
        _ => {}
    }
}

impl DocumentTransform for HeadingNumbers {
    fn transform(&self, view: Tree) -> Result<Tree, Error> {
        let top = view.top.clone();
        let mut doc = view.into_document();
        self.transform_owned(&mut doc);
        Ok(Tree::lazy_view(doc, top))
    }
}

impl EngineTransform for HeadingNumbers {
    fn supports_owned(&self) -> bool {
        true
    }

    fn transform_owned(&self, doc: &mut crate::ast::owned::Document) {
        references::freeze(doc, "carve.headingNumbers");
        let mut titles = tree::heading_texts(doc);
        let labels = tree::number_headings(doc, self.0.min_level);
        tree::number_xrefs(doc, &labels, &mut titles, &self.0);
        tree::freeze_xrefs(doc, &mut titles, "carve.headingNumbers");
    }
}
/// Creates the `heading_numbers` extension bundle.
#[must_use]
pub fn heading_numbers(options: HeadingNumbersOptions) -> Bundle {
    bundle("carve.headingNumbers", HeadingNumbers(options))
}

/// The list element for the table of contents.
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub enum ListType {
    /// Selects the `Ul` form.
    #[default]
    Ul,
    /// Selects the `Ol` form.
    Ol,
}
/// Where the table of contents is placed.
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub enum Position {
    /// Selects the `Top` form.
    #[default]
    Top,
    /// Selects the `Bottom` form.
    Bottom,
}
/// Options for a table of contents.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct TableOfContentsOptions {
    /// The shallowest heading level included.
    pub min_level: u8,
    /// The deepest heading level included.
    pub max_level: u8,
    /// The list element used for the contents.
    pub list_type: ListType,
    /// The CSS class added to the output element.
    pub css_class: String,
    /// Where the generated element is placed.
    pub position: Position,
    /// Whether the control can collapse.
    pub collapsible: bool,
    /// The label of a collapsible control.
    pub summary: String,
    /// Whether a collapsible control starts open.
    pub open: bool,
}
impl Default for TableOfContentsOptions {
    fn default() -> Self {
        Self {
            min_level: 1,
            max_level: 6,
            list_type: ListType::Ul,
            css_class: "toc".into(),
            position: Position::Top,
            collapsible: false,
            summary: "Table of Contents".into(),
            open: false,
        }
    }
}
// carve#6531: nest by depth like carve-js `entryList`; a heading that closes deeper ones continues at its depth.
fn nest<T>(
    entries: impl IntoIterator<Item = (u8, T)>,
    finish: &dyn Fn(Vec<T>) -> T,
    attach: &dyn Fn(&mut T, T),
) -> Option<T> {
    let mut entries = entries.into_iter().peekable();
    let mut stack: Vec<(u8, Vec<T>)> = vec![(entries.peek()?.0, Vec::new())];
    let close = |stack: &mut Vec<(u8, Vec<T>)>| {
        if let Some((_, items)) = stack.pop()
            && let Some(item) = stack.last_mut().and_then(|(_, parent)| parent.last_mut())
        {
            attach(item, finish(items));
        }
    };
    let parent_level = |stack: &[(u8, Vec<T>)]| {
        stack
            .len()
            .checked_sub(2)
            .and_then(|i| stack.get(i))
            .map(|(level, _)| *level)
    };
    for (level, item) in entries {
        if let Some((top_level, top_items)) = stack.last()
            && !top_items.is_empty()
        {
            if level > *top_level {
                stack.push((level, Vec::new()));
            } else {
                while parent_level(&stack).is_some_and(|parent| level <= parent) {
                    close(&mut stack);
                }
                if let Some(top) = stack.last_mut() {
                    top.0 = level;
                }
            }
        }
        if let Some((_, items)) = stack.last_mut() {
            items.push(item);
        }
    }
    while stack.len() > 1 {
        close(&mut stack);
    }
    stack.pop().map(|(_, items)| finish(items))
}

fn list_node(entries: &[(u8, String, Vec<Value>)], ordered: bool) -> Option<Value> {
    let marker = if ordered {
        json!({"kind":"ordered","style":"1","delimiter":"."})
    } else {
        json!({"kind":"bullet","char":"-"})
    };
    nest(
        entries.iter().map(|(level, id, title)| {
            (
                *level,
                json!({"type":"list_item","children":[
                    {"type":"paragraph","children":[{"type":"link","href":format!("#{id}"),"children":title}]}
                ]}),
            )
        }),
        &|items| {
            let mut list = Map::new();
            list.insert("type".into(), "list".into());
            list.insert("marker".into(), marker.clone());
            list.insert("spacing".into(), "tight".into());
            list.insert("children".into(), Value::Array(items));
            Value::Object(list)
        },
        &|item, list| {
            if let Some(Value::Array(children)) = item.get_mut("children") {
                children.push(list);
            }
        },
    )
}

fn toc_entries(doc: &Value) -> Vec<(u8, String, Vec<Value>)> {
    let mut entries = Vec::new();
    let mut add = |node: &Map<String, Value>| {
        if node.get("type").and_then(Value::as_str) != Some("heading") {
            return;
        }
        let level = node
            .get("level")
            .and_then(Value::as_u64)
            .and_then(|n| u8::try_from(n).ok())
            .unwrap_or(0);
        if let Some(id) = heading_id(node) {
            let title = node
                .get("children")
                .and_then(Value::as_array)
                .map_or_else(Vec::new, |nodes| derived(nodes));
            entries.push((level, id, title));
        }
    };
    if let Some(children) = doc.get("children").and_then(Value::as_array) {
        for node in children {
            if let Some(map) = node.as_object() {
                add(map);
            }
        }
    }
    entries
}
fn visit_read(value: &Value, f: &mut impl FnMut(&Map<String, Value>)) {
    match value {
        Value::Array(items) => {
            for item in items {
                visit_read(item, f);
            }
        }
        Value::Object(map) => {
            if map.contains_key("type") {
                f(map);
            }
            for (key, child) in map {
                if !matches!(
                    key.as_str(),
                    "fallback" | "source" | "payload" | "props" | "pos" | "attrs"
                ) {
                    visit_read(child, f);
                }
            }
        }
        _ => {}
    }
}
struct TableOfContents(TableOfContentsOptions);
impl DocumentTransform for TableOfContents {
    fn transform(&self, view: Tree) -> Result<Tree, Error> {
        edit(&view, |doc| {
            let entries: Vec<_> = toc_entries(doc)
                .into_iter()
                .filter(|(level, _, _)| *level >= self.0.min_level && *level <= self.0.max_level)
                .collect();
            let Some(list) = list_node(&entries, matches!(self.0.list_type, ListType::Ol)) else {
                return;
            };
            let mut node = json!({"type":"block_extension","name":"carve.toc","version":"1",
                "children":[],"attrs":{"classes":[self.0.css_class]},"slots":{"list":[list.clone()]},
                "fallback":[list]});
            if self.0.collapsible
                && let Some(map) = node.as_object_mut()
            {
                map.insert(
                    "props".into(),
                    json!({"collapsible":true,"summary":self.0.summary,"open":self.0.open}),
                );
            }
            if let Some(children) = doc.get_mut("children").and_then(Value::as_array_mut) {
                if matches!(self.0.position, Position::Top) {
                    children.insert(0, node);
                } else {
                    children.push(node);
                }
            }
        })
    }
}

impl EngineTransform for TableOfContents {}
/// Creates the `table_of_contents` extension bundle.
#[must_use]
pub fn table_of_contents(options: TableOfContentsOptions) -> Bundle {
    toc_bundle("carve.toc", TableOfContents(options), false)
}

struct TocPlacement;
impl DocumentTransform for TocPlacement {
    fn transform(&self, view: Tree) -> Result<Tree, Error> {
        let top = view.top.clone();
        let mut doc = view.into_document();
        self.transform_owned(&mut doc);
        Ok(Tree::lazy_view(doc, top))
    }
}

impl EngineTransform for TocPlacement {
    fn supports_owned(&self) -> bool {
        true
    }

    fn transform_owned(&self, doc: &mut crate::ast::owned::Document) {
        // carve#6531: the placed table lists the top-level headings, as tableOfContents does.
        tree::place_tocs(doc);
    }
}

/// The options of [`toc_placement`]; it takes none yet.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct TocPlacementOptions {}

/// Creates the `toc_placement` extension bundle.
#[must_use]
pub fn toc_placement(_options: TocPlacementOptions) -> Bundle {
    toc_bundle("carve.tocPlacement", TocPlacement, true)
}

fn indent_html(text: &str, depth: usize) -> String {
    let prefix = "  ".repeat(depth);
    text.lines()
        .map(|line| format!("{prefix}{line}"))
        .collect::<Vec<_>>()
        .join("\n")
}

struct TocRenderer {
    placed: bool,
}
fn toc_nav_name(node: &Value, cx: &RenderContext<'_>) -> String {
    let label = cx.label("tocNav").unwrap_or("Table of contents");
    let authored = node
        .pointer("/attrs/keyValues")
        .and_then(Value::as_array)
        .is_some_and(|pairs| {
            pairs.iter().any(|pair| {
                pair.get(0).and_then(Value::as_str).is_some_and(|name| {
                    matches!(
                        name.to_ascii_lowercase().as_str(),
                        "aria-label" | "aria-labelledby"
                    )
                })
            })
        });
    if authored || label.is_empty() {
        String::new()
    } else {
        format!(
            " aria-label=\"{}\"",
            crate::api::extension::escape_attribute(label)
        )
    }
}
impl JsonRenderer for TocRenderer {
    fn render_json(&self, node: &Value, cx: &RenderContext<'_>) -> Result<String, Error> {
        self.render_parts(node, node.get("slots"), cx)
    }

    // The slots are read in place: the node's JSON value would copy the
    // slots and the fallback, each holding the whole list.
    fn render_typed(
        &self,
        node: &crate::ast::Node<'_>,
        cx: &RenderContext<'_>,
    ) -> Option<Result<String, Error>> {
        let crate::ast::Node::BlockExtension(e) = node else {
            return None;
        };
        let mut head = Map::new();
        if let Some(attrs) = e.attrs {
            head.insert("attrs".into(), serde_json::to_value(attrs).ok()?);
        }
        if let Some(pos) = &e.pos {
            head.insert("pos".into(), serde_json::to_value(pos).ok()?);
        }
        if let Some(props) = e.props {
            head.insert("props".into(), props.clone());
        }
        Some(self.render_parts(&Value::Object(head), e.slots, cx))
    }
}

/// The title and label paragraphs of a placed TOC, and the `aria-labelledby` naming that the title gives the nav.
fn placed_head(
    node: &Value,
    title_slot: Option<&Value>,
    cx: &RenderContext<'_>,
    depth: usize,
) -> Result<(String, String), Error> {
    let mut name = toc_nav_name(node, cx);
    let title = title_slot.and_then(Value::as_array);
    let mut head = String::new();
    if title.is_some_and(|items| !items.is_empty()) {
        let id = if name.is_empty() {
            String::new()
        } else {
            cx.next_id("toc-title")
        };
        if !id.is_empty() {
            name = format!(
                " aria-labelledby=\"{}\"",
                cx.attribute("aria-labelledby", &id, None)
            );
        }
        let title_html = cx.render_inlines_json(title_slot.unwrap_or(&Value::Null))?;
        let _ = writeln!(
            head,
            "{}<p class=\"admonition-title\"{}>{title_html}</p>",
            "  ".repeat(depth + 1),
            if id.is_empty() {
                String::new()
            } else {
                format!(" id=\"{}\"", cx.attribute("id", &id, None))
            }
        );
    }
    if let Some(label) = node
        .pointer("/props/label")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        let _ = writeln!(
            head,
            "{}<p class=\"div-label\">{}</p>",
            "  ".repeat(depth + 1),
            crate::html::esc::text_str(label)
        );
    }
    Ok((head, name))
}

impl TocRenderer {
    /// `node` gives the attributes, position and props; `slots` the slots.
    fn render_parts(
        &self,
        node: &Value,
        slots: Option<&Value>,
        cx: &RenderContext<'_>,
    ) -> Result<String, Error> {
        let slot = |name: &str| slots.and_then(|s| s.get(name));
        let list = cx.render_blocks_json(slot("list").unwrap_or(&Value::Null))?;
        let depth = cx.block_depth();
        let lead = "  ".repeat(depth);
        let list = indent_html(&list, depth + 1);
        let attrs = cx.attributes_json(node);
        if self.placed {
            let (head, name) = placed_head(node, slot("title"), cx, depth)?;
            let nav = match (head.is_empty(), list.is_empty()) {
                (true, true) => format!("<nav{attrs}{name}></nav>"),
                (false, true) => format!("<nav{attrs}{name}>\n{head}{lead}</nav>"),
                _ => format!("<nav{attrs}{name}>\n{head}{list}\n{lead}</nav>"),
            };
            let body = cx.render_blocks_json(slot("body").unwrap_or(&Value::Null))?;
            return Ok(if body.is_empty() {
                nav
            } else {
                format!("{body}\n{lead}{nav}")
            });
        }
        if node.pointer("/props/collapsible") == Some(&Value::Bool(true)) {
            let summary = node
                .pointer("/props/summary")
                .and_then(Value::as_str)
                .unwrap_or("Table of Contents");
            let open = if node.pointer("/props/open") == Some(&Value::Bool(true)) {
                " open"
            } else {
                ""
            };
            Ok(format!(
                "<details{attrs}{open}>\n{}<summary>{}</summary>\n{list}\n{lead}</details>",
                "  ".repeat(depth + 1),
                crate::html::esc::text_str(summary)
            ))
        } else {
            let name = toc_nav_name(node, cx);
            Ok(format!("<nav{attrs}{name}>\n{list}\n{lead}</nav>"))
        }
    }
}

fn toc_bundle(name: &str, transform: impl EngineTransform + 'static, placed: bool) -> Bundle {
    Bundle {
        extensions: vec![Extension {
            trusted_raw: true,
            // C2-X-053: a placed table also has the directive's title and body.
            declaration: declaration(
                name,
                if placed {
                    &["title", "body", "list"]
                } else {
                    &["list"]
                },
            ),
            renderers: vec![
                (Channel::Interactive, Box::new(TocRenderer { placed })),
                (Channel::BuildTime, Box::new(TocRenderer { placed })),
            ],
            transform: Some(engine_transform(Box::new(transform))),
        }],
        ..Bundle::default()
    }
}

/// Options for heading references.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct HeadingReferenceOptions {
    /// The CSS class added to the output element.
    pub css_class: String,
}
impl Default for HeadingReferenceOptions {
    fn default() -> Self {
        Self {
            css_class: "heading-ref".into(),
        }
    }
}
struct HeadingReference(HeadingReferenceOptions);
impl DocumentTransform for HeadingReference {
    fn transform(&self, view: Tree) -> Result<Tree, Error> {
        let top = view.top.clone();
        let mut doc = view.into_document();
        references::heading_references(&mut doc, &mut |reference| match reference {
            Reference::Link(link) => {
                let attrs = link.attrs.get_or_insert_default();
                for class in self.0.css_class.split_whitespace() {
                    if !attrs.classes.iter().any(|c| c == class) {
                        attrs.classes.push(class.into());
                    }
                }
            }
            Reference::Slot(node) => self.slot(node),
        });
        Ok(Tree::lazy_view(doc, top))
    }
}

impl EngineTransform for HeadingReference {}
impl HeadingReference {
    fn slot(&self, node: &mut Map<String, Value>) {
        let Some(classes) = attrs(node).and_then(|a| {
            a.entry("classes")
                .or_insert_with(|| json!([]))
                .as_array_mut()
        }) else {
            return;
        };
        for class in self.0.css_class.split_whitespace() {
            if !classes.iter().any(|c| c.as_str() == Some(class)) {
                classes.push(class.into());
            }
        }
    }
}
/// Creates the `heading_reference` extension bundle.
#[must_use]
pub fn heading_reference(options: HeadingReferenceOptions) -> Bundle {
    bundle("carve.headingReference", HeadingReference(options))
}

/// Options for autolink.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct AutolinkOptions {
    /// URL schemes accepted by this feature.
    pub allowed_schemes: Vec<String>,
}
impl Default for AutolinkOptions {
    fn default() -> Self {
        Self {
            allowed_schemes: vec!["https".into(), "http".into(), "mailto".into()],
        }
    }
}
struct Autolink(AutolinkOptions);

fn linkify_text(source: &str, url: &regex::Regex, allowed: &[String]) -> Option<Vec<Value>> {
    let mut result = Vec::new();
    let mut last = 0;
    for found in url.find_iter(source) {
        let before = source
            .get(..found.start())
            .and_then(|text| text.chars().next_back());
        if before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.') {
            continue;
        }
        let word = found
            .as_str()
            .trim_end_matches(|c: char| ".,;:!?'\"".contains(c));
        if word.is_empty() {
            continue;
        }
        let is_url = word.contains("://");
        let scheme = if is_url {
            word.split(':').next().unwrap_or("")
        } else {
            "mailto"
        };
        if !allowed.iter().any(|s| s.eq_ignore_ascii_case(scheme)) {
            continue;
        }
        if let Some(before) = source.get(last..found.start()).filter(|s| !s.is_empty()) {
            result.push(json!({"type":"text","value":before}));
        }
        let href = if is_url || word.starts_with("mailto:") {
            word.to_string()
        } else {
            format!("mailto:{word}")
        };
        result.push(json!({"type":"autolink","href":href,"text":word}));
        last = found.start() + word.len();
    }
    if result.is_empty() {
        return None;
    }
    if let Some(after) = source.get(last..).filter(|s| !s.is_empty()) {
        result.push(json!({"type":"text","value":after}));
    }
    Some(result)
}

impl DocumentTransform for Autolink {
    fn transform(&self, view: Tree) -> Result<Tree, Error> {
        let url = regex::Regex::new(r"(?i)https?://[^\s<>\[\](){}]+|mailto:[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}|[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}")
            .map_err(|e| Error::option("autolink", e.to_string()))?;
        edit(&view, |doc| {
            rewrite(doc, &mut Vec::new(), &mut |node, parents| {
                if node.get("type").and_then(Value::as_str) != Some("text")
                    || parents.iter().any(|p| {
                        matches!(
                            p.as_str(),
                            "link"
                                | "autolink"
                                | "image"
                                | "xref"
                                | "code"
                                | "raw_inline"
                                | "math"
                                | "literal_inline"
                        )
                    })
                {
                    return None;
                }
                linkify_text(
                    node.get("value").and_then(Value::as_str)?,
                    &url,
                    &self.0.allowed_schemes,
                )
            });
        })
    }
}

impl EngineTransform for Autolink {}
/// Creates the `autolink` extension bundle.
#[must_use]
pub fn autolink(options: AutolinkOptions) -> Bundle {
    bundle("carve.autolink", Autolink(options))
}

/// Options for URL filtering.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct LinkPolicyOptions {
    /// URL schemes accepted by this feature.
    pub allowed_schemes: Option<Vec<String>>,
    /// URL schemes refused by this feature.
    pub denied_schemes: Vec<String>,
    /// Domains accepted by this feature.
    pub allowed_domains: Option<Vec<String>>,
    /// Domains refused by this feature.
    pub denied_domains: Vec<String>,
    /// Whether external URLs are accepted.
    pub allow_external: bool,
    /// Whether internal URLs are accepted.
    pub allow_internal: bool,
    /// Link relation tokens added to the output.
    pub rel: Vec<String>,
    /// The host used to classify relative URLs.
    pub base_host: Option<String>,
}
impl Default for LinkPolicyOptions {
    fn default() -> Self {
        Self {
            allowed_schemes: None,
            denied_schemes: vec![
                "javascript".into(),
                "vbscript".into(),
                "data".into(),
                "file".into(),
            ],
            allowed_domains: None,
            denied_domains: Vec::new(),
            allow_external: true,
            allow_internal: true,
            rel: Vec::new(),
            base_host: None,
        }
    }
}
fn numeric_host(host: &str) -> Option<String> {
    let parts: Vec<&str> = host.split('.').collect();
    if parts.is_empty() || parts.len() > 4 {
        return None;
    }
    let nums: Vec<u64> = parts
        .iter()
        .map(|part| {
            if let Some(hex) = part.strip_prefix("0x").or_else(|| part.strip_prefix("0X")) {
                u64::from_str_radix(hex, 16).ok()
            } else if part.len() > 1 && part.starts_with('0') {
                u64::from_str_radix(part, 8).ok()
            } else {
                part.parse().ok()
            }
        })
        .collect::<Option<_>>()?;
    let mut ip = 0u64;
    for (i, num) in nums.iter().enumerate() {
        let bits = if i + 1 == nums.len() {
            8 * (5 - nums.len())
        } else {
            8
        };
        if *num >= 1u64 << bits {
            return None;
        }
        ip = (ip << bits) | num;
    }
    if ip > u64::from(u32::MAX) {
        return None;
    }
    Some(format!(
        "{}.{}.{}.{}",
        ip >> 24,
        (ip >> 16) & 255,
        (ip >> 8) & 255,
        ip & 255
    ))
}
fn canonical_host(host: &str) -> String {
    let lower = host.trim_end_matches('.').to_ascii_lowercase();
    numeric_host(&lower).unwrap_or(lower)
}
fn domain(host: &str, list: &[String]) -> bool {
    list.iter().any(|d| {
        let d = canonical_host(d);
        host == d || host.ends_with(&format!(".{d}"))
    })
}
fn link_allowed(href: &str, opts: &LinkPolicyOptions) -> bool {
    let trimmed = href.trim_matches(|c: char| c.is_ascii_whitespace() || c.is_ascii_control());
    let clean = trimmed.replace(['\t', '\r', '\n'], "");
    let clean = clean.as_str();
    let prefix = clean.replace('\\', "/");
    if clean.starts_with('#') || (!clean.contains(':') && !prefix.starts_with("//")) {
        return opts.allow_internal;
    }
    if let Some(colon) = clean.find(':')
        && clean[..colon].contains(['/', '?', '#'])
    {
        return opts.allow_internal;
    }
    let (scheme, rest) = if let Some(rest) = prefix.strip_prefix("//") {
        ("http", rest)
    } else if let Some((scheme, rest)) = clean.split_once(':') {
        (scheme, rest.trim_start_matches('/'))
    } else {
        return opts.allow_internal;
    };
    let scheme = scheme.to_ascii_lowercase();
    if opts
        .denied_schemes
        .iter()
        .any(|s| s.eq_ignore_ascii_case(&scheme))
        || opts
            .allowed_schemes
            .as_ref()
            .is_some_and(|list| !list.iter().any(|s| s.eq_ignore_ascii_case(&scheme)))
    {
        return false;
    }
    if !matches!(scheme.as_str(), "http" | "https") {
        return true;
    }
    allowed_http_host(rest, opts)
}

fn allowed_http_host(rest: &str, opts: &LinkPolicyOptions) -> bool {
    let authority = rest
        .split(['/', '\\', '?', '#'])
        .next()
        .unwrap_or("")
        .rsplit('@')
        .next()
        .unwrap_or("");
    let host = if let Some(bracketed) = authority.strip_prefix('[') {
        bracketed
            .find(']')
            .and_then(|end| authority.get(..end + 2))
            .unwrap_or(authority)
    } else {
        authority.split(':').next().unwrap_or("")
    }
    .trim_end_matches('.');
    let host = canonical_host(host);
    if domain(&host, &opts.denied_domains)
        || opts
            .allowed_domains
            .as_ref()
            .is_some_and(|list| !domain(&host, list))
    {
        return false;
    }
    opts.allow_external
        || opts
            .base_host
            .as_ref()
            .is_some_and(|base| host == canonical_host(base))
}
struct LinkPolicy(LinkPolicyOptions);
impl DocumentTransform for LinkPolicy {
    fn transform(&self, view: Tree) -> Result<Tree, Error> {
        edit(&view, |doc| {
            rewrite(doc, &mut Vec::new(), &mut |node, _| {
                let ty = node.get("type").and_then(Value::as_str)?;
                if !matches!(ty, "link" | "autolink" | "image") {
                    return None;
                }
                let href = node
                    .get(if ty == "image" { "src" } else { "href" })
                    .and_then(Value::as_str)?;
                if !link_allowed(href, &self.0) {
                    return Some(match ty {
                        "link" => node
                            .get("children")
                            .and_then(Value::as_array)
                            .cloned()
                            .unwrap_or_default(),
                        "image" => node
                            .get("alt")
                            .and_then(Value::as_str)
                            .filter(|s| !s.is_empty())
                            .map_or_else(Vec::new, |s| vec![json!({"type":"text","value":s})]),
                        _ => vec![
                            json!({"type":"text","value":node.get("text").and_then(Value::as_str).unwrap_or(href)}),
                        ],
                    });
                }
                if ty == "image" || self.0.rel.is_empty() {
                    return None;
                }
                let mut link = node.as_object().cloned().unwrap_or_default();
                if ty == "autolink" {
                    link.insert("type".into(), "link".into());
                    link.insert("children".into(), json!([{"type":"text","value":node.get("text").and_then(Value::as_str).unwrap_or(href)}]));
                }
                let a = attrs(&mut link)?;
                let existing = a
                    .get("keyValues")
                    .and_then(Value::as_array)
                    .and_then(|kv| {
                        kv.iter().find(|v| {
                            v.get(0)
                                .and_then(Value::as_str)
                                .is_some_and(|k| k.eq_ignore_ascii_case("rel"))
                        })
                    })
                    .and_then(|v| v.get(1))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let mut parts: Vec<String> =
                    existing.split_whitespace().map(str::to_string).collect();
                for value in &self.0.rel {
                    if !parts.contains(value) {
                        parts.push(value.clone());
                    }
                }
                key(a, "rel", &parts.join(" "));
                Some(vec![Value::Object(link)])
            });
        })
    }
}

impl EngineTransform for LinkPolicy {}
/// Creates the `link_policy` extension bundle.
#[must_use]
pub fn link_policy(options: LinkPolicyOptions) -> Bundle {
    bundle("carve.linkPolicy", LinkPolicy(options))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frozen_slot_xref_keeps_host_annotations_and_attributes() {
        let xref = json!({
            "type": "xref", "namespace": "heading", "key": "Foo",
            "attrs": {"classes": ["host"]}, "data": {"host": "annotation"}
        });
        let link = frozen_xref_link(
            &xref,
            "Foo",
            vec![json!({"type": "text", "value": "Foo"})],
            "carve.headingPermalinks",
        );
        assert_eq!(link.get("attrs"), xref.get("attrs"));
        assert_eq!(link.pointer("/data/host"), Some(&json!("annotation")));
        assert_eq!(
            link.pointer("/data/carve.headingPermalinks"),
            Some(&json!(frozen_xref("Foo")))
        );

        let mut slot = xref.as_object().cloned().unwrap_or_default();
        let labels = BTreeMap::from([("Foo".into(), ("1".into(), Vec::new()))]);
        let options = HeadingNumbersOptions {
            crossref: CrossrefStyle::Number,
            ..Default::default()
        };
        assert!(number_xref(&mut slot, &labels, &options));
        assert_eq!(slot.get("attrs"), xref.get("attrs"));
        assert_eq!(
            slot.get("data").and_then(|v| v.get("host")),
            Some(&json!("annotation"))
        );
    }
}
