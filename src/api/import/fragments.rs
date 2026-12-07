//! The single-file GFM heading fragment fixup of carve#3323 and carve#7024.

use crate::api::{Carve, Entry, Options, Tree};
use crate::import::value::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

struct LinkSite {
    path: String,
    href: String,
}

struct Sites {
    links: Vec<LinkSite>,
    simple: bool,
    headings: Vec<String>,
    /// Any link to `#...`, whatever its form.
    local: bool,
    /// carve-js resolves the imported tree in place outside its one-heading
    /// shortcut, so each heading keeps the `generatedId` the resolve gave it.
    stamp_ids: bool,
    heading_count: usize,
}

/// Rewrite only local links with a unique case-only heading target. The HTML
/// renderer supplies all actual ids, including generated footnote ids, so an
/// exact target always wins over a heading alias.
pub(super) fn rewrite(host: &Carve, value: &mut Value) -> Vec<Entry> {
    let sites = link_sites(value);
    if !sites.local {
        return Vec::new();
    }
    let stamp = sites.stamp_ids || sites.heading_count > 1;
    if sites.links.is_empty() || (sites.simple && !sites.headings.is_empty()) {
        let results = if stamp { resolved_json(value) } else { None };
        let diagnostics = if sites.links.is_empty() {
            Vec::new()
        } else {
            let (aliases, ids) = simple_targets(&sites.headings);
            rewrite_links(value, sites.links, &aliases, &ids)
        };
        if let Some(results) = results {
            keep_results(value, &results, 0);
        }
        return diagnostics;
    }
    let Ok(tree) = Tree::trusted_imported_value(value.clone()) else {
        return Vec::new();
    };
    let arena = crate::Arena::new();
    let mut resolved = tree.document().in_arena(&arena);
    crate::resolve::resolve(&mut resolved, &Options::default(), &arena);
    let mut aliases = HashMap::new();
    for node in &*resolved.children {
        collect_headings(node, &mut aliases, 0);
    }
    let results = stamp
        .then(|| serde_json::from_str(&crate::owned_json(&resolved.owned())).ok())
        .flatten();
    let diagnostics = rewrite_resolved(host, value, &tree, sites.links, &aliases);
    if let Some(results) = results {
        keep_results(value, &results, 0);
    }
    diagnostics
}

fn resolved_json(value: &Value) -> Option<serde_json::Value> {
    let tree = Tree::trusted_imported_value(value.clone()).ok()?;
    let arena = crate::Arena::new();
    let mut resolved = tree.document().in_arena(&arena);
    crate::resolve::resolve(&mut resolved, &Options::default(), &arena);
    serde_json::from_str(&crate::owned_json(&resolved.owned())).ok()
}

/// carve-js resolves the imported nodes in place, so every result field the
/// resolve fills (`generatedId`, note `number`, ...) stays on the tree.
fn keep_results(value: &mut Value, resolved: &serde_json::Value, depth: usize) {
    if depth > crate::resolve::WALK_CAP + 16 {
        return;
    }
    match (value, resolved) {
        (Value::Array(items), serde_json::Value::Array(done)) => {
            for (item, done) in items.iter_mut().zip(done) {
                keep_results(item, done, depth + 1);
            }
        }
        (Value::Object(map), serde_json::Value::Object(done))
            if map.get("type").and_then(Value::as_str)
                == done.get("type").and_then(serde_json::Value::as_str) =>
        {
            keep_node_results(map, done, depth);
        }
        _ => {}
    }
}

fn keep_node_results(
    map: &mut Map,
    done: &serde_json::Map<String, serde_json::Value>,
    depth: usize,
) {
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
    for (key, result) in done {
        if !result.is_array() && !result.is_object() && !map.contains_key(key) {
            map.insert(key.into(), Value::from(result.clone()));
        }
    }
}

fn rewrite_resolved(
    host: &Carve,
    value: &mut Value,
    tree: &Tree,
    links: Vec<LinkSite>,
    aliases: &HashMap<String, Option<String>>,
) -> Vec<Entry> {
    if aliases.is_empty() {
        return Vec::new();
    }
    let Ok(html) = host.render_tree(tree, &Options::default()) else {
        return Vec::new();
    };
    let mut ids = rendered_ids(&html);
    authored_ids(value, &mut ids);
    rewrite_links(value, links, aliases, &ids)
}

fn rewrite_links(
    value: &mut Value,
    links: Vec<LinkSite>,
    aliases: &HashMap<String, Option<String>>,
    ids: &HashSet<String>,
) -> Vec<Entry> {
    let mut diagnostics = Vec::new();
    for link in links {
        if let Some(entry) = rewrite_link(value, &link, aliases, ids) {
            diagnostics.push(entry);
        }
    }
    diagnostics
}

fn link_sites(value: &Value) -> Sites {
    let mut sites = Sites {
        links: Vec::new(),
        simple: true,
        headings: Vec::new(),
        local: false,
        stamp_ids: false,
        heading_count: 0,
    };
    visit_sites(value, &mut String::new(), &mut sites, 0);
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
    if ty == Some("link")
        && map
            .get("href")
            .and_then(Value::as_str)
            .is_some_and(|href| href.starts_with('#'))
    {
        sites.local = true;
    }
    if ty == Some("link")
        && !map.contains_key("ref")
        && map
            .get("targetKind")
            .and_then(Value::as_str)
            .is_none_or(|kind| kind == "url")
        && let Some(href) = map.get("href").and_then(Value::as_str)
        && href.starts_with('#')
        && href.len() > 1
    {
        sites.links.push(LinkSite {
            path: path.clone(),
            href: href.to_owned(),
        });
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

fn simple_targets(headings: &[String]) -> (HashMap<String, Option<String>>, HashSet<String>) {
    let mut taken = crate::resolve::slug::Taken::default();
    let mut aliases = HashMap::new();
    let mut ids = HashSet::new();
    for heading in headings {
        let slug = crate::resolve::slug::slug(heading, Options::default().heading_ids);
        let id = taken.unique(&slug);
        ids.insert(id.clone());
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
    (aliases, ids)
}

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
                    Options::default().heading_ids,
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

fn rendered_ids(html: &str) -> HashSet<String> {
    let dom = crate::import::parse::fragment(html);
    let mut ids = HashSet::new();
    for at in 0..dom.nodes.len() {
        if let Some(id) = dom.attr(at, "id") {
            ids.insert(id.to_owned());
        }
        if dom.is(at, "a")
            && let Some(name) = dom.attr(at, "name")
        {
            ids.insert(name.to_owned());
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

fn rewrite_link(
    value: &mut Value,
    link: &LinkSite,
    aliases: &HashMap<String, Option<String>>,
    ids: &HashSet<String>,
) -> Option<Entry> {
    let fragment = decode_fragment(link.href.strip_prefix('#')?)?;
    if ids.contains(&fragment) {
        return None;
    }
    let target = aliases.get(&fragment.to_lowercase())?.as_deref()?;
    if target == fragment {
        return None;
    }
    let encoded = encode_fragment(target);
    let node = value.pointer_mut(&link.path)?.as_object_mut()?;
    let key = node.get("key").and_then(Value::as_str).map(str::to_owned);
    let href = format!("#{encoded}");
    node.insert("href".into(), Value::String(href.clone()));
    if let Some(key) = key {
        rewrite_reference_definition(value, &key, &link.href, &href);
    }
    Some(Entry {
        code: "link-fragment-case-rewritten".into(),
        severity: "hint".into(),
        channel: "parse".into(),
        message: format!(
            "Rewrote link fragment #{fragment} to #{encoded}, the one heading id it matches without regard to case."
        ),
        path: Some(link.path.clone()),
        range: None,
        file: None,
        foreign_type: None,
        assessment: None,
        included_by: Vec::new(),
    })
}

fn rewrite_reference_definition(value: &mut Value, key: &str, old: &str, new: &str) {
    let Some(children) = value.get_mut("children").and_then(Value::as_array_mut) else {
        return;
    };
    for node in children {
        if node.get("type").and_then(Value::as_str) == Some("link_reference_definition")
            && node.get("key").and_then(Value::as_str) == Some(key)
            && node.get("href").and_then(Value::as_str) == Some(old)
        {
            if let Some(map) = node.as_object_mut() {
                map.insert("href".into(), new.into());
            }
            break;
        }
    }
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
