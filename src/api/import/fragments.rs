//! The single-file GFM heading fragment fixup of carve#3323 and carve#7024.

use super::heading_anchors::{Numbered, number, of_tree};
use crate::api::{Carve, Entry, RenderOptions, Tree};
use crate::gfm_anchors::composed;
use crate::import::value::{Map, Value};
use std::cell::LazyCell;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

type Anchors<'a> =
    LazyCell<HashMap<String, String>, Box<dyn FnOnce() -> HashMap<String, String> + 'a>>;

/// What a local fragment can name.
struct Targets<'a> {
    /// The one heading id by its lower case; none where several differ in case only, which stay as written (carve#3323).
    aliases: HashMap<String, Option<String>>,
    /// The heading ids by GitHub anchor (carve#8811), read once a fragment is no id.
    anchors: Anchors<'a>,
    ids: HashSet<String>,
}

impl Targets<'_> {
    /// The heading a fragment names that is no id itself, and why.
    fn heading(&self, fragment: &str) -> Option<(&str, &'static str)> {
        if self.ids.contains(fragment) {
            return None;
        }
        let alias = match self.aliases.get(&fragment.to_lowercase()) {
            Some(None) => return None,
            alias => alias.and_then(Option::as_deref),
        };
        let id = self
            .anchors
            .get(&*composed(fragment))
            .map(String::as_str)
            .or(alias)?;
        let reason = if Some(id) == alias {
            "the one heading id it matches without regard to case"
        } else {
            "the id of the heading with that GitHub anchor"
        };
        Some((id, reason))
    }
}

struct LinkSite {
    path: String,
    href: String,
    /// `src` for an image, `href` for the others.
    field: &'static str,
    /// The key of a reference use, which follows its definition.
    used: Option<String>,
}

struct Sites {
    links: Vec<LinkSite>,
    /// The local destination of each link definition by its key.
    definitions: HashMap<String, String>,
    simple: bool,
    headings: Vec<String>,
    /// Any link or link definition to `#...`, whatever its form.
    local: bool,
    /// carve-js resolves the imported tree in place outside its one-heading
    /// shortcut, so each heading keeps the `generatedId` the resolve gave it.
    stamp_ids: bool,
    heading_count: usize,
}

/// Whether a GFM input can hold a local fragment. The HTML holds no unused link definition, so those count by source.
pub(super) fn possible(input: &str, html: &str) -> bool {
    html.contains("href=\"#") || (input.contains("]:") && input.contains(['#', '&']))
}

/// Rewrite only local links that name a heading by its GitHub anchor or in
/// another case. The HTML
/// renderer supplies all actual ids, including generated footnote ids, so an
/// exact target always wins over a heading alias.
pub(super) fn rewrite(host: &Carve, value: &mut Value) -> Vec<Entry> {
    let sites = link_sites(value);
    if !sites.local {
        return Vec::new();
    }
    let stamp = sites.stamp_ids || sites.heading_count > 1;
    // A simple tree holds no result field but the heading ids.
    if sites.simple {
        let headings = sites.headings;
        let (aliases, ids, generated) = simple_targets(&headings);
        let anchors = || {
            number(headings.into_iter().zip(&generated).map(|(text, id)| {
                let id = Some(id.clone());
                Numbered { text, id }
            }))
        };
        let targets = Targets {
            aliases,
            anchors: LazyCell::new(Box::new(anchors)),
            ids,
        };
        let diagnostics = rewrite_links(value, sites.links, &targets);
        drop(targets);
        if stamp {
            stamp_generated_ids(value, generated);
        }
        return diagnostics;
    }
    if sites.links.is_empty() && !stamp {
        return Vec::new();
    }
    let Ok(tree) = Tree::trusted_imported_value(value.clone()) else {
        return Vec::new();
    };
    let arena = crate::Arena::new();
    let mut resolved = tree.document().in_arena(&arena);
    crate::resolve::resolve(&mut resolved, &RenderOptions::default(), &arena);
    let aliases = aliases_of(&resolved);
    let results = stamp.then(|| resolved_value(&resolved));
    let diagnostics = if sites.links.is_empty() {
        Vec::new()
    } else {
        rewrite_resolved(host, value, &tree, sites.links, aliases, || {
            of_tree(&resolved)
        })
    };
    if let Some(results) = results {
        keep_results(value, &results, 0);
    }
    diagnostics
}

fn stamp_generated_ids(value: &mut Value, generated: Vec<String>) {
    let mut generated = generated.into_iter();
    super::heading_ids::visit_mut(value, &mut |heading| {
        if let Some(id) = generated.next() {
            heading.insert("generatedId".into(), Value::String(id.into()));
        }
    });
}

/// The wire form of a resolved tree, results included.
fn resolved_value(resolved: &crate::ast::Document<'_>) -> Value {
    Value::from(crate::engine::tree_value(resolved))
}

/// carve-js resolves the imported nodes in place, so every result field the
/// resolve fills (`generatedId`, note `number`, ...) stays on the tree.
fn keep_results(value: &mut Value, resolved: &Value, depth: usize) {
    if depth > crate::resolve::WALK_CAP + 16 {
        return;
    }
    match (value, resolved) {
        (Value::Array(items), Value::Array(done)) => {
            for (item, done) in items.iter_mut().zip(done) {
                keep_results(item, done, depth + 1);
            }
        }
        (Value::Object(map), Value::Object(done))
            if map.get("type").and_then(Value::as_str)
                == done.get("type").and_then(Value::as_str) =>
        {
            keep_node_results(map, done, depth);
        }
        _ => {}
    }
}

fn keep_node_results(map: &mut Map, done: &Map, depth: usize) {
    for (key, child) in map.iter_mut() {
        if !matches!(key.as_str(), "attrs" | "pos" | "data" | "extensions")
            && (child.is_array() || child.is_object())
            && let Some(done) = done.get(key.as_str())
        {
            keep_results(child, done, depth + 1);
        }
    }
    // The document is a wrapper carve-js builds for the resolve.
    if depth == 0 {
        return;
    }
    for (key, result) in done.iter() {
        if !result.is_array() && !result.is_object() && !map.contains_key(key) {
            map.insert(key.clone(), result.clone());
        }
    }
}

fn rewrite_resolved(
    host: &Carve,
    value: &mut Value,
    tree: &Tree,
    links: Vec<LinkSite>,
    aliases: HashMap<String, Option<String>>,
    anchors: impl FnOnce() -> HashMap<String, String>,
) -> Vec<Entry> {
    if aliases.is_empty() {
        return Vec::new();
    }
    let Ok(html) = host.render_tree(tree, &RenderOptions::default()) else {
        return Vec::new();
    };
    let mut ids = rendered_ids(&html);
    authored_ids(value, &mut ids);
    let targets = Targets {
        aliases,
        anchors: LazyCell::new(Box::new(anchors)),
        ids,
    };
    rewrite_links(value, links, &targets)
}

fn rewrite_links(value: &mut Value, links: Vec<LinkSite>, targets: &Targets<'_>) -> Vec<Entry> {
    let mut diagnostics = Vec::new();
    for link in links {
        if let Some(entry) = rewrite_link(value, &link, targets) {
            diagnostics.push(entry);
        }
    }
    diagnostics
}

fn link_sites(value: &Value) -> Sites {
    let mut sites = Sites {
        links: Vec::new(),
        definitions: HashMap::new(),
        simple: true,
        headings: Vec::new(),
        local: false,
        stamp_ids: false,
        heading_count: 0,
    };
    visit_sites(value, &mut String::new(), &mut sites, 0);
    let Sites {
        links, definitions, ..
    } = &mut sites;
    links.retain(|link| {
        link.used
            .as_ref()
            .is_none_or(|key| definitions.get(key) == Some(&link.href))
    });
    sites
}

fn visit_sites(value: &Value, path: &mut String, sites: &mut Sites, depth: usize) {
    if depth > crate::resolve::WALK_CAP + 16 {
        sites.simple = false;
        return;
    }
    match value {
        Value::Array(items) => {
            for (at, child) in items.iter().enumerate() {
                if child.get("type").and_then(Value::as_str) == Some("text")
                    || is_plain_paragraph(child)
                {
                    continue;
                }
                let len = path.len();
                path.push('/');
                let _ = write!(path, "{at}");
                visit_sites(child, path, sites, depth + 1);
                path.truncate(len);
            }
        }
        Value::Object(map) => visit_site_object(map, path, sites, depth),
        _ => {}
    }
}

fn is_plain_paragraph(value: &Value) -> bool {
    let Some(map) = value.as_object() else {
        return false;
    };
    map.len() == 2
        && map.get("type").and_then(Value::as_str) == Some("paragraph")
        && map
            .get("children")
            .and_then(Value::as_array)
            .is_some_and(|children| {
                children
                    .iter()
                    .all(|child| child.get("type").and_then(Value::as_str) == Some("text"))
            })
}

fn visit_site_object(map: &Map, path: &mut String, sites: &mut Sites, depth: usize) {
    let ty = map.get("type").and_then(Value::as_str);
    inspect_simple(map, ty, sites);
    inspect_stamp(map, ty, sites);
    if let Some(link) = link_site(map, ty, path) {
        sites.local = true;
        if ty == Some("link_reference_definition")
            && let Some(key) = map.get("key").and_then(Value::as_str)
        {
            sites.definitions.insert(key.to_owned(), link.href.clone());
        }
        if link.href.len() > 1 {
            sites.links.push(link);
        }
    }
    for (key, child) in map.iter() {
        if !matches!(key.as_str(), "attrs" | "pos" | "data" | "extensions")
            && (child.is_array() || child.is_object())
        {
            let len = path.len();
            path.push('/');
            if key.contains(['~', '/']) {
                path.push_str(&key.replace('~', "~0").replace('/', "~1"));
            } else {
                path.push_str(key);
            }
            visit_sites(child, path, sites, depth + 1);
            path.truncate(len);
        }
    }
}

/// A link, a link definition or an image reference with a local destination.
fn link_site(map: &Map, ty: Option<&str>, path: &str) -> Option<LinkSite> {
    let key = map.get("key").and_then(Value::as_str);
    let (field, used) = match ty? {
        "link" => ("href", key),
        "link_reference_definition" => ("href", None),
        "image" => ("src", Some(key?)),
        _ => return None,
    };
    let url = map
        .get("targetKind")
        .and_then(Value::as_str)
        .is_none_or(|kind| kind == "url");
    let href = map.get(field).and_then(Value::as_str)?;
    (url && href.starts_with('#')).then(|| LinkSite {
        path: path.to_owned(),
        href: href.to_owned(),
        field,
        used: used.map(str::to_owned),
    })
}

fn inspect_simple(map: &Map, ty: Option<&str>, sites: &mut Sites) {
    if map.contains_key("attrs") {
        sites.simple = false;
    }
    match ty {
        Some(
            "document" | "paragraph" | "link" | "text" | "block_quote" | "list" | "list_item"
            | "thematic_break" | "code_block" | "soft_break" | "hard_break",
        )
        | None => {}
        Some("heading") => {
            if let Some(text) = simple_heading_text(map) {
                sites.headings.push(text);
            } else {
                sites.simple = false;
            }
        }
        Some(_) => sites.simple = false,
    }
}

/// The carve-js test for leaving its one-heading shortcut.
fn inspect_stamp(map: &Map, ty: Option<&str>, sites: &mut Sites) {
    if map
        .get("attrs")
        .and_then(|attrs| attrs.get("id"))
        .and_then(Value::as_str)
        .is_some_and(|id| !id.is_empty())
    {
        sites.stamp_ids = true;
    }
    match ty {
        Some("heading") => sites.heading_count += 1,
        Some("document" | "paragraph" | "text" | "link") | None => {}
        Some(_) => sites.stamp_ids = true,
    }
}

/// Case-only aliases, the set of heading ids, and each heading's id in order.
fn simple_targets(headings: &[String]) -> SimpleTargets {
    let mut taken = crate::resolve::slug::Taken::default();
    let mut aliases = HashMap::new();
    let mut ids = HashSet::new();
    let mut generated = Vec::with_capacity(headings.len());
    for heading in headings {
        let slug = crate::resolve::slug::slug(heading, RenderOptions::default().heading_ids);
        let id = taken.unique(&slug);
        ids.insert(id.clone());
        generated.push(id.clone());
        // CARVE-P2-031: collision suffixes do not gain case-only aliases.
        if id == slug {
            aliases
                .entry(id.to_lowercase())
                .and_modify(|previous: &mut Option<String>| {
                    if previous.as_deref() != Some(id.as_str()) {
                        *previous = None;
                    }
                })
                .or_insert_with(|| Some(id));
        }
    }
    (aliases, ids, generated)
}

type SimpleTargets = (
    HashMap<String, Option<String>>,
    HashSet<String>,
    Vec<String>,
);

fn simple_heading_text(map: &Map) -> Option<String> {
    let children = map.get("children")?.as_array()?;
    let mut text = String::new();
    for child in children {
        if child.get("type")?.as_str()? != "text" {
            return None;
        }
        text.push_str(child.get("value")?.as_str()?);
    }
    Some(text)
}

/// The one heading id by its lower case; none where several differ in case only.
fn aliases_of(resolved: &crate::ast::Document<'_>) -> HashMap<String, Option<String>> {
    let mut aliases = HashMap::new();
    for node in &*resolved.children {
        collect_headings(node, &mut aliases, 0);
    }
    aliases
}

/// The heading ids of an imported tree that a case-only fragment may stand for (carve#3323).
#[cfg(feature = "fs")]
pub(crate) fn heading_aliases(tree: &Tree) -> HashMap<String, Option<String>> {
    let arena = crate::Arena::new();
    let mut resolved = tree.document().in_arena(&arena);
    crate::resolve::resolve(&mut resolved, &RenderOptions::default(), &arena);
    aliases_of(&resolved)
}

fn collect_headings(
    node: &crate::ast::Node<'_>,
    aliases: &mut HashMap<String, Option<String>>,
    depth: usize,
) {
    if depth > crate::resolve::WALK_CAP {
        return;
    }
    if let crate::ast::Node::Heading(heading) = node
        && let Some(id) = heading
            .attrs
            .and_then(|attrs| attrs.id)
            .or(heading.generated_id)
    {
        // CARVE-P2-031: generated collision suffixes differ from Markdown's,
        // so a suffixed heading id has no case-only alias.
        if heading.attrs.and_then(|attrs| attrs.id).is_none()
            && id
                != crate::resolve::slug::slug(
                    &crate::resolve::plain::text_of(heading.children),
                    RenderOptions::default().heading_ids,
                )
        {
            return;
        }
        let key = id.to_lowercase();
        aliases
            .entry(key)
            .and_modify(|previous| {
                if previous.as_deref() != Some(id) {
                    *previous = None;
                }
            })
            .or_insert_with(|| Some(id.to_owned()));
    }
    node.for_each_child(&mut |child| collect_headings(child, aliases, depth + 1));
}

/// The ids a link fragment may name in rendered HTML.
pub(crate) fn rendered_ids(html: &str) -> HashSet<String> {
    let mut ids = HashSet::new();
    for element in crate::import::raw_elements::raw_elements(html) {
        for (name, value) in element.attrs {
            if &*name == "id" || (&*name == "name" && &*element.name == "a") {
                ids.insert(value.to_string());
            }
        }
    }
    ids
}

fn authored_ids(value: &Value, ids: &mut HashSet<String>) {
    let mut pending = vec![value];
    while let Some(value) = pending.pop() {
        match value {
            Value::Array(items) => pending.extend(items),
            Value::Object(map) => {
                if let Some(id) = map
                    .get("attrs")
                    .and_then(|attrs| attrs.get("id"))
                    .and_then(Value::as_str)
                {
                    ids.insert(id.to_owned());
                }
                if matches!(
                    map.get("type").and_then(Value::as_str),
                    Some("raw_inline" | "raw_block")
                ) && map.get("format").and_then(Value::as_str) == Some("html")
                    && let Some(raw) = map.get("value").and_then(Value::as_str)
                {
                    ids.extend(rendered_ids(raw));
                }
                pending.extend(map.values());
            }
            _ => {}
        }
    }
}

fn rewrite_link(value: &mut Value, link: &LinkSite, targets: &Targets<'_>) -> Option<Entry> {
    let fragment = decode_fragment(link.href.strip_prefix('#')?)?;
    let (target, reason) = targets.heading(&fragment)?;
    let encoded = encode_fragment(target);
    let node = value.pointer_mut(&link.path)?.as_object_mut()?;
    node.insert(
        link.field.into(),
        Value::String(format!("#{encoded}").into()),
    );
    // The definition of a use reports the destination.
    if link.used.is_some() {
        return None;
    }
    Some(Entry {
        code: "link-fragment-case-rewritten".into(),
        severity: "hint".into(),
        channel: "parse".into(),
        message: format!("Rewrote link fragment #{fragment} to #{encoded}, {reason}."),
        path: Some(link.path.clone()),
        range: None,
        file: None,
        foreign_type: None,
        assessment: None,
        included_by: Vec::new(),
        mark: crate::api::WriterMark::None,
    })
}

fn decode_fragment(value: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(value.len());
    let source = value.as_bytes();
    let mut at = 0;
    while let Some(&byte) = source.get(at) {
        if byte == b'%' {
            let digits = source.get(at + 1..at + 3)?;
            let hex = std::str::from_utf8(digits).ok()?;
            bytes.push(u8::from_str_radix(hex, 16).ok()?);
            at += 3;
        } else {
            bytes.push(byte);
            at += 1;
        }
    }
    String::from_utf8(bytes).ok()
}

fn encode_fragment(value: &str) -> String {
    use std::fmt::Write as _;
    let mut encoded = String::new();
    for ch in value.chars() {
        if ch.is_ascii_alphanumeric()
            || matches!(ch, '-' | '_' | '.' | '!' | '~' | '*' | '\'' | '(' | ')')
            || (!ch.is_ascii() && !ch.is_whitespace() && !ch.is_control())
        {
            encoded.push(ch);
        } else {
            let mut buffer = [0; 4];
            for byte in ch.encode_utf8(&mut buffer).bytes() {
                let _ = write!(encoded, "%{byte:02X}");
            }
        }
    }
    encoded
}
