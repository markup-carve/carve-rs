//! The standard extensions of `data/extensions.json`, the
//! `carve.tabs` and `carve.tab` pair (C2-X-039 to C2-X-048, C2-X-056). The
//! claim runs as a separate pass over the parsed tree (C2-X-005).

use super::Error;
pub(crate) mod tabs_output;
use super::extensions::included_scope;
use crate::ast::owned;
use crate::view::V;
use crate::write::{ClaimLines, Definition, SourceScope, Spelled};
use serde_json::{Map, Value, json};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

/// The standard extensions a host enables, and whether their standard
/// renderers are registered.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)] // one flag per extension and renderer
pub(crate) struct Standard {
    pub tabs: bool,
    pub tabs_renderer: bool,
    pub tabs_aria: bool,
    pub wiki: bool,
    pub cite: bool,
    /// C2-X-059: `carve.imgFence.img` and `carve.imgFence.image`, and
    /// whether their standard renderer is registered.
    pub img: bool,
    pub image: bool,
    pub img_renderer: bool,
    pub image_renderer: bool,
}

impl Standard {
    pub(crate) fn enable(&mut self, name: &str, renderer: bool) -> Result<(), Error> {
        let slot = match name {
            "carve.tabs" => {
                self.tabs_renderer |= renderer;
                &mut self.tabs
            }
            // C2-X-057, C2-X-058: matchers with the core-text fallback and no
            // standard renderer.
            "carve.wiki" | "carve.cite" if renderer => {
                return Err(Error::option(
                    "renderers",
                    format!("{name} has no standard renderer in this engine"),
                ));
            }
            "carve.wiki" => &mut self.wiki,
            "carve.cite" => &mut self.cite,
            "carve.imgFence.img" => {
                self.img_renderer |= renderer;
                &mut self.img
            }
            "carve.imgFence.image" => {
                self.image_renderer |= renderer;
                &mut self.image
            }
            _ => {
                return Err(Error::option(
                    "extensions",
                    format!("{name} is not a standard extension of this engine"),
                ));
            }
        };
        *slot = true;
        Ok(())
    }

    pub(crate) const fn is_empty(self) -> bool {
        !(self.tabs || self.wiki || self.cite || self.img || self.image)
    }

    /// The fence matchers enabled: language and qualified name.
    pub(crate) fn fence_matchers(self) -> Vec<(&'static str, &'static str)> {
        super::img_fence::MATCHERS
            .iter()
            .filter(|(name, _)| if *name == "img" { self.img } else { self.image })
            .copied()
            .collect()
    }

    /// Whether the standard renderer of the claimed extension `name` is registered.
    pub(crate) fn renders(self, name: &str) -> bool {
        match name {
            "carve.imgFence.img" => self.img_renderer,
            "carve.imgFence.image" => self.image_renderer,
            _ => false,
        }
    }

    /// The inline matchers enabled: source name and qualified name.
    pub(crate) fn inline_matchers(self) -> Vec<(&'static str, &'static str)> {
        let mut out = Vec::new();
        if self.cite {
            out.push(("cite", "carve.cite"));
        }
        if self.wiki {
            out.push(("wiki", "carve.wiki"));
        }
        out
    }
}

/// C2-X-006, C2-X-057, C2-X-058: claims each unqualified `:name[...]` of an
/// enabled inline matcher as its extension node, the plain text of the
/// content as fallback. Returns the extensions whose claim source could not
/// be written; those core nodes stay (C2-X-051).
pub(crate) fn claim_inline(
    doc: &mut Value,
    matchers: &[(&'static str, &'static str)],
) -> Vec<&'static str> {
    let mut claimed = Vec::new();
    let mut failed = Vec::new();
    let root = document_scope(doc);
    let mut pending: Vec<(&mut Value, SourceScope)> = vec![(doc, root)];
    while let Some((v, scope)) = pending.pop() {
        match v {
            Value::Array(items) => pending.extend(items.iter_mut().map(|v| (v, scope.clone()))),
            Value::Object(map) => {
                let scope = included_scope(map, &scope);
                if let Some(&(source, qualified)) = inline_matcher(map, matchers) {
                    match inline_node(map, source, qualified, &scope) {
                        Some(node) => {
                            *map = node;
                            if !claimed.contains(&qualified) {
                                claimed.push(qualified);
                            }
                        }
                        None if !failed.contains(&qualified) => failed.push(qualified),
                        None => {}
                    }
                    continue;
                }
                let extension = matches!(
                    map.get("type").and_then(Value::as_str),
                    Some("block_extension" | "inline_extension")
                );
                for (key, child) in map.iter_mut() {
                    if (extension && key == "fallback") || key == "source" || key == "pos" {
                        continue;
                    }
                    pending.push((child, scope.clone()));
                }
            }
            _ => {}
        }
    }
    let declared: Vec<(&str, Value)> = claimed.into_iter().map(|n| (n, json!([]))).collect();
    if !declared.is_empty() {
        declare_names(doc, &declared);
    }
    failed
}

/// The one of `matchers` that takes the core node `map`.
pub(crate) fn inline_matcher<'m>(
    map: &Map<String, Value>,
    matchers: &'m [(&'static str, &'static str)],
) -> Option<&'m (&'static str, &'static str)> {
    if map.get("type").and_then(Value::as_str) != Some("inline_extension")
        || map.get("version").is_some()
    {
        return None;
    }
    let name = map.get("name").and_then(Value::as_str)?;
    if name == "cite"
        && !map
            .get("children")
            .and_then(Value::as_array)
            .is_some_and(|children| {
                plain_text(children)
                    .split(';')
                    .any(|key| !key.trim().is_empty())
            })
    {
        return None;
    }
    matchers.iter().find(|(source, _)| *source == name)
}

/// The extension node that the matcher `source` makes of `node`.
pub(crate) fn inline_node(
    node: &Map<String, Value>,
    source: &str,
    qualified: &str,
    scope: &SourceScope,
) -> Option<Map<String, Value>> {
    let children = node
        .get("children")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let body = inline_body(node, source, scope)?;
    let mut out = Map::new();
    out.insert("type".into(), "inline_extension".into());
    out.insert("name".into(), qualified.into());
    out.insert("version".into(), "1".into());
    out.insert("children".into(), json!([]));
    let full_text = plain_text(&children);
    let text = if source == "wiki" {
        let (target, display) = full_text
            .split_once('|')
            .unwrap_or((&full_text, &full_text));
        out.insert("props".into(), json!({"target": target}));
        display.to_string()
    } else {
        let keys: Vec<_> = full_text
            .split(';')
            .map(str::trim)
            .filter(|key| !key.is_empty())
            .collect();
        out.insert("props".into(), json!({"keys": keys}));
        full_text
    };
    out.insert("fallback".into(), json!([{"type": "text", "value": text}]));
    out.insert(
        "source".into(),
        json!({"form": "inline", "name": source, "body": body}),
    );
    for key in ["pos", "lang", "dir"] {
        if let Some(value) = node.get(key) {
            out.insert(key.into(), value.clone());
        }
    }
    if let Some(attrs) = node.get("attrs") {
        out.insert("attrs".into(), attrs.clone());
    }
    Some(out)
}

/// C2-X-039 to C2-X-042: claims each `tabs` div whose body is one or more
/// `tab` divs with a nonempty quoted title. `opener` gives the source name of
/// the div at a file id and byte offset; `false` means the claim source could not be
/// written and the core node stays (C2-X-051). A div that `outer` names is left alone, with its content.
pub(crate) fn claim_tabs(
    doc: &mut Value,
    opener: &dyn Fn(Option<&str>, usize) -> Option<String>,
    outer: &dyn Fn(&str) -> bool,
    matchers: &super::extensions::Matchers,
) -> bool {
    let cx = Claim {
        opener,
        outer,
        failed: RefCell::new(false),
        lines: RefCell::default(),
    };
    let scope = document_scope(doc).with_divs(matchers.div_names());
    let mut claimed = false;
    if let Some(children) = doc.get_mut("children") {
        claimed = cx.visit(children, &scope);
    }
    if claimed {
        declare(doc);
    }
    !*cx.failed.borrow()
}

struct Claim<'a> {
    opener: &'a dyn Fn(Option<&str>, usize) -> Option<String>,
    outer: &'a dyn Fn(&str) -> bool,
    failed: RefCell<bool>,
    lines: RefCell<ClaimLines>,
}

impl Claim<'_> {
    fn name(&self, node: &Value) -> Option<String> {
        if at(node, "/type") != "div" {
            return None;
        }
        let offset = at(node, "/pos/startOffset").as_u64()?;
        (self.opener)(
            at(node, "/pos/file").as_str(),
            usize::try_from(offset).ok()?,
        )
    }

    fn is_tab(&self, node: &Value) -> bool {
        let has_text = |title: &Value| {
            title
                .as_array()
                .is_some_and(|t| !plain_text(t).trim().is_empty())
        };
        // A claimed inline keeps what its author wrote, where its fallback may be empty. An index
        // term shows no text (C2-H-143).
        let written = |node: &Value| {
            at(node, "/source/form") == "inline"
                && at(node, "/source/name") != "index"
                && at(node, "/source/body")
                    .as_str()
                    .is_some_and(|body| !body.trim().is_empty())
        };
        self.name(node).as_deref() == Some("tab")
            && node.get("title").is_some_and(|title| {
                has_text(title) || title.as_array().is_some_and(|t| t.iter().any(written)) || {
                    // The text of a node that is already claimed stands in its fallback.
                    let mut title = title.clone();
                    super::extensions::unclaim(&mut title);
                    has_text(&title)
                }
            })
    }

    /// Claims in every block list below `v`; true when a claim was made.
    fn visit(&self, v: &mut Value, scope: &SourceScope) -> bool {
        let mut claimed = false;
        match v {
            Value::Array(items) => {
                for item in items.iter_mut() {
                    let name = self.name(item);
                    if name.as_deref().is_some_and(self.outer) {
                        continue;
                    }
                    if name.as_deref() == Some("tabs")
                        && let Some(next) = self.tabs(item, scope)
                    {
                        *item = next;
                        claimed = true;
                    }
                    claimed |= self.visit(item, scope);
                }
            }
            Value::Object(map) => {
                let scope = included_scope(map, scope);
                let extension = matches!(
                    map.get("type").and_then(Value::as_str),
                    Some("block_extension" | "inline_extension")
                );
                for (key, child) in map.iter_mut() {
                    if (extension && key == "fallback") || key == "source" || key == "pos" {
                        continue;
                    }
                    claimed |= self.visit(child, &scope);
                }
            }
            _ => {}
        }
        claimed
    }

    fn tabs(&self, node: &Value, scope: &SourceScope) -> Option<Value> {
        let body = at(node, "/children").as_array()?;
        if body.is_empty() || !body.iter().all(|n| self.is_tab(n)) {
            return None;
        }
        let lines = &mut *self.lines.borrow_mut();
        let Some(source) = div_source(node, "tabs", scope, self.opener, lines) else {
            *self.failed.borrow_mut() = true;
            return None;
        };
        let mut tabs = Vec::new();
        for tab in body {
            let Some(source) = div_source(tab, "tab", scope, self.opener, lines) else {
                *self.failed.borrow_mut() = true;
                return None;
            };
            tabs.push(tab_node(tab, source));
        }
        let fallback: Vec<Value> = tabs
            .iter()
            .flat_map(|t| at(t, "/fallback").as_array().cloned().unwrap_or_default())
            .collect();
        let mut out = Map::new();
        out.insert("type".into(), "block_extension".into());
        out.insert("name".into(), "carve.tabs".into());
        out.insert("version".into(), "1".into());
        out.insert("children".into(), json!([]));
        out.insert("slots".into(), json!({ "tabs": tabs }));
        out.insert("fallback".into(), Value::Array(fallback));
        out.insert("source".into(), source);
        finish(&mut out, node);
        super::extensions::core_fallbacks(&mut out);
        Some(Value::Object(out))
    }
}

fn document_scope(doc: &Value) -> SourceScope {
    let children = at(doc, "/children").as_array().into_iter().flatten();
    SourceScope::new(children.filter_map(Definition::of_json))
}

/// C2-X-026, C2-W-089: the source of a claimed node, written in its context, so
/// what its document defines for it keeps its form. The engine's own claim input
/// skips the reader checks and the typed decode (carve-rs#4366).
fn write_claimed(node: Value, scope: &SourceScope) -> Option<Spelled> {
    let mut doc = json!({"type": "document", "astVersion": "3.0"});
    // `json!` would serialize the node again.
    doc.as_object_mut()?
        .insert("children".into(), Value::Array(vec![node]));
    let spelled = crate::write::spell_value(&doc, &scope.of_tree(V::Json(&doc)).settings());
    (!spelled.lost).then_some(spelled)
}

/// C2-X-026, C2-W-089: the source record of a claimed div, its body written
/// in the scope of the document around it.
pub(crate) fn div_source(
    node: &Value,
    name: &str,
    scope: &SourceScope,
    opener: &dyn Fn(Option<&str>, usize) -> Option<String>,
    lines: &mut ClaimLines,
) -> Option<Value> {
    let text = lines.of(V::Json(node), scope, || {
        write_claimed(node.clone(), &scope.for_claim(V::Json(node), opener))
    })?;
    crate::write::div_record(&text, V::Json(node), name)
}

/// [`div_source`] of a div in an arena, written from a typed copy of it; the
/// same as the write of its JSON value.
pub(crate) fn div_source_typed(
    node: &crate::ast::Node<'_>,
    name: &str,
    scope: &SourceScope,
    opener: &dyn Fn(Option<&str>, usize) -> Option<String>,
    lines: &mut ClaimLines,
) -> Option<Value> {
    let children = std::iter::once(node.owned()).collect();
    let arena = crate::Arena::new();
    let doc = crate::ast::owned::Document {
        ast_version: "3.0".into(),
        children,
        ..Default::default()
    }
    .in_arena(&arena);
    let doc = arena.alloc(doc);
    let node = V::Node(doc.children.first()?);
    let doc = V::Doc(doc);
    let pool = crate::write::Pool::new();
    let text = lines.of(node, scope, || {
        let settings = scope.for_claim(node, opener).of_tree(doc).settings();
        let spelled = crate::write::spell_view(doc, &pool, &settings);
        (!spelled.lost).then_some(spelled)
    })?;
    crate::write::div_record(&text, node, name)
}

/// The body of the source form `:name[body]` of an inline extension node.
pub(crate) fn inline_body(
    node: &Map<String, Value>,
    source: &str,
    scope: &SourceScope,
) -> Option<String> {
    let mut bare = node.clone();
    bare.remove("attrs");
    bare.remove("lang");
    bare.remove("dir");
    let paragraph = json!({"type": "paragraph", "children": [Value::Object(bare)]});
    let text = write_claimed(paragraph, scope)?.text;
    text.trim_end_matches('\n')
        .strip_prefix(&format!(":{source}["))?
        .strip_suffix(']')
        .map(str::to_string)
}

/// C2-B-238: the label of a leaf extension as its line spells it, without the attribute blocks.
pub(crate) fn leaf_body(
    node: &Map<String, Value>,
    source: &str,
    scope: &SourceScope,
) -> Option<String> {
    let core = json!({"type": "leaf_extension", "name": source, "children": node.get("children")?});
    let text = write_claimed(core, scope)?.text;
    text.trim_end_matches('\n')
        .strip_prefix(&format!("::{source}["))?
        .strip_suffix(']')
        .map(str::to_string)
}

fn tab_node(node: &Value, source: Value) -> Value {
    let title = at(node, "/title").as_array().cloned().unwrap_or_default();
    let children = at(node, "/children")
        .as_array()
        .cloned()
        .unwrap_or_default();
    let mut fallback = Vec::new();
    if !title.is_empty() {
        fallback.push(
            json!({"type": "paragraph", "children": [{"type": "strong", "children": title}]}),
        );
    }
    fallback.extend(children.iter().cloned());
    let mut out = Map::new();
    out.insert("type".into(), "block_extension".into());
    out.insert("name".into(), "carve.tab".into());
    out.insert("version".into(), "1".into());
    out.insert("children".into(), json!([]));
    out.insert("slots".into(), json!({ "title": title, "body": children }));
    out.insert("fallback".into(), Value::Array(fallback));
    out.insert("source".into(), source);
    finish(&mut out, node);
    Value::Object(out)
}

/// The position and the attributes left after the source name (C2-X-009).
fn finish(out: &mut Map<String, Value>, node: &Value) {
    for key in ["pos", "lang", "dir"] {
        if let Some(value) = node.get(key) {
            out.insert(key.into(), value.clone());
        }
    }
    let Some(attrs) = node.get("attrs").and_then(Value::as_object) else {
        return;
    };
    let mut rest = attrs.clone();
    if let Some(classes) = rest.get_mut("classes").and_then(Value::as_array_mut) {
        if !classes.is_empty() {
            classes.remove(0);
        }
        if classes.is_empty() {
            rest.remove("classes");
        }
    }
    if !rest.is_empty() {
        out.insert("attrs".into(), Value::Object(rest));
    }
}

fn declare(doc: &mut Value) {
    declare_names(
        doc,
        &[
            ("carve.tab", json!(["title", "body"])),
            ("carve.tabs", json!(["tabs"])),
        ],
    );
}

/// C2-A-017: the root declares each qualified extension once, sorted by name.
pub(crate) fn declare_names(doc: &mut Value, names: &[(&str, Value)]) {
    let mut list: Vec<Value> = at(doc, "/extensions")
        .as_array()
        .cloned()
        .unwrap_or_default();
    for (name, slots) in names {
        if !list.iter().any(|d| at(d, "/name") == *name) {
            list.push(json!({"name": name, "version": "1", "required": false, "slots": slots}));
        }
    }
    list.sort_by(|a, b| at(a, "/name").as_str().cmp(&at(b, "/name").as_str()));
    if let Some(map) = doc.as_object_mut() {
        map.insert("extensions".into(), Value::Array(list));
    }
}

fn at<'v>(v: &'v Value, pointer: &str) -> &'v Value {
    v.pointer(pointer).unwrap_or(&Value::Null)
}

/// The plain text of inline nodes (C2-H-143), as an accessible name reads it.
pub(crate) fn plain_text(nodes: &[Value]) -> String {
    plain_text_with_style(nodes, true)
}

/// Generated accessible text uses the source spelling when smart typography is off.
pub(crate) fn written_text(nodes: &[Value]) -> String {
    plain_text_with_style(nodes, crate::resolve::plain::generated_smart())
}

fn plain_text_with_style(nodes: &[Value], smart: bool) -> String {
    let mut out = String::new();
    if let Ok(typed) = <Vec<owned::Node> as owned::Wire>::de(Value::Array(nodes.to_vec())) {
        owned_plain_text_styled(&typed, &mut out, 0, smart);
        return out;
    }
    let mut pending: Vec<&Value> = nodes.iter().rev().collect();
    while let Some(n) = pending.pop() {
        let value = if !smart && at(n, "/type").as_str() == Some("smart_punctuation") {
            at(n, "/source").as_str()
        } else {
            at(n, "/value").as_str()
        };
        if let Some(v) = value {
            out.push_str(v);
        }
        if let Some(children) = at(n, "/children").as_array() {
            pending.extend(children.iter().rev());
        }
    }
    out
}

/// The plain text of owned inline nodes (C2-H-143), as [`crate::resolve::plain`]
/// reads borrowed ones.
pub(crate) fn owned_plain_text(nodes: &[owned::Node], out: &mut String, depth: usize) {
    owned_plain_text_styled(nodes, out, depth, true);
}

fn owned_plain_text_styled(nodes: &[owned::Node], out: &mut String, depth: usize, smart: bool) {
    if depth > crate::resolve::VIEW_WALK_CAP {
        return;
    }
    for node in nodes {
        if leaf_text(node, out, smart) {
            continue;
        }
        match node {
            owned::Node::Ruby(r) => {
                for pair in &r.pairs {
                    if let owned::Node::RubyPair(p) = pair {
                        owned_plain_text_styled(&p.base, out, depth + 1, smart);
                        out.push('(');
                        owned_plain_text_styled(&p.annotation, out, depth + 1, smart);
                        out.push(')');
                    }
                }
            }
            owned::Node::InlineExtension(e) if e.name.as_str() == "index" => {}
            owned::Node::FootnoteRef(_)
            | owned::Node::InlineFootnote(_)
            | owned::Node::Xref(_)
            | owned::Node::RawInline(_)
            | owned::Node::CriticComment(_)
            | owned::Node::Comment(_)
            | owned::Node::CitationGroup(_)
            | owned::Node::Symbol(_) => {}
            other => {
                if let Some(children) = other.children() {
                    owned_plain_text_styled(children, out, depth + 1, smart);
                }
            }
        }
    }
}

/// The nodes that give a fixed text; true when `node` was one of them.
fn leaf_text(node: &owned::Node, out: &mut String, smart: bool) -> bool {
    match node {
        owned::Node::Text(t) => out.push_str(&t.value),
        owned::Node::Code(t) => out.push_str(&t.value),
        owned::Node::LiteralInline(t) => out.push_str(&t.value),
        owned::Node::Math(t) => out.push_str(&t.value),
        owned::Node::NonBreakingSpace(_) => out.push('\u{a0}'),
        owned::Node::SoftBreak(_) | owned::Node::HardBreak(_) => out.push(' '),
        owned::Node::SmartPunctuation(s) => owned_smart_text(&s.glyph, &s.source, smart, out),
        owned::Node::Image(i) => out.push_str(i.alt.as_deref().unwrap_or("")),
        owned::Node::Autolink(a) => out.push_str(a.text.as_deref().unwrap_or(&a.href)),
        owned::Node::Abbreviation(a) => out.push_str(&a.key),
        owned::Node::Mention(m) => {
            out.push('@');
            out.push_str(&m.target);
        }
        owned::Node::Tag(t) => {
            out.push('#');
            out.push_str(&t.name);
        }
        owned::Node::CaptionNumber(c) => {
            if let Some(n) = c.n {
                out.push_str(&n.to_string());
            }
        }
        _ => return false,
    }
    true
}

fn owned_smart_text(glyph: &str, source: &str, smart: bool, out: &mut String) {
    out.push_str(if smart { glyph } else { source });
}

pub(crate) fn is_attribute_line(line: &str) -> bool {
    line.trim_start_matches([' ', '\t', '>'])
        .trim_start_matches([' ', '\t'])
        .starts_with('{')
}

/// The source name of a div whose opener starts at `at`: the word after
/// the colon run (C2-X-008).
pub(crate) fn opener_name(source: &str, at: usize) -> Option<String> {
    // The span of a div with attributes starts at its attribute lines.
    let line = source.get(at..)?.lines().find(|l| !is_attribute_line(l))?;
    let line = line
        .trim_start_matches([' ', '\t', '>'])
        .trim_start_matches([' ', '\t']);
    crate::block::shapes::div_opener(&crate::block::line::Cursor::new(line, 0))?
        .1
        .name
}

/// Authored and generated heading IDs reserved in the render document (C2-X-048).
#[derive(Debug, Default)]
pub(crate) struct UsedIds {
    ids: HashSet<String>,
    /// Every request, of a host and of a standard scheme.
    count: usize,
    groups: HashMap<String, Groups>,
}

/// The numbers of one standard scheme, which counts its groups from 1 (C2-X-048).
#[derive(Debug, Default)]
struct Groups {
    last: usize,
    taken: HashSet<usize>,
}

impl Groups {
    /// The scheme `prefix`, with the numbers whose ids stand in `ids`.
    fn of(prefix: &str, ids: &HashSet<String>) -> Self {
        let number = |id: &String| {
            let rest = id.strip_prefix(prefix)?.strip_prefix('-')?;
            rest.split('-').next()?.parse().ok()
        };
        Self {
            last: 0,
            taken: ids.iter().filter_map(number).collect(),
        }
    }
}

impl UsedIds {
    /// The ids of a resolved render view in an arena.
    pub(crate) fn of_arena(view: &crate::ast::Document<'_>) -> Self {
        fn walk(node: &crate::ast::Node<'_>, used: &mut UsedIds, depth: usize) {
            if depth > crate::resolve::WALK_CAP {
                return;
            }
            if let Some(id) = node.attrs().and_then(|attrs| attrs.id) {
                used.ids.insert(id.to_string());
            }
            if let crate::ast::Node::Heading(heading) = node
                && let Some(id) = heading.generated_id
            {
                used.ids.insert(id.to_string());
            }
            node.for_each_child(&mut |child| walk(child, used, depth + 1));
            let slots = match node {
                crate::ast::Node::BlockExtension(ext) => ext.slots.as_deref(),
                crate::ast::Node::InlineExtension(ext) => ext.slots.as_deref(),
                _ => None,
            };
            for child in slots.into_iter().flatten().flat_map(|slot| &*slot.nodes) {
                walk(child, used, depth + 1);
            }
        }
        let mut used = Self::default();
        if let Some(id) = view.attrs.and_then(|attrs| attrs.id) {
            used.ids.insert(id.to_string());
        }
        for node in &*view.children {
            walk(node, &mut used, 0);
        }
        used
    }

    pub(crate) fn next(&mut self, prefix: &str) -> String {
        loop {
            self.count += 1;
            let id = format!("{prefix}-{}", self.count);
            if self.ids.insert(id.clone()) {
                return id;
            }
        }
    }

    /// The next id of the standard scheme `prefix`, whose groups have their own count.
    pub(crate) fn next_group(&mut self, prefix: &str) -> String {
        self.count += 1;
        let ids = &self.ids;
        let groups = self
            .groups
            .entry(prefix.to_string())
            .or_insert_with(|| Groups::of(prefix, ids));
        loop {
            groups.last += 1;
            let id = format!("{prefix}-{}", groups.last);
            if !groups.taken.contains(&groups.last) && self.ids.insert(id.clone()) {
                return id;
            }
        }
    }

    pub(crate) fn next_tabs(&mut self, count: usize, aria: bool) -> String {
        self.count += 1;
        let groups = self.groups.entry("tabs".to_string()).or_default();
        loop {
            groups.last += 1;
            let group = format!("tabs-{}", groups.last);
            let controls = (0..count).map(|i| format!("{group}-{i}"));
            let panels = (0..count).map(|i| format!("{group}-{i}-panel"));
            if controls.clone().all(|id| !self.ids.contains(&id))
                && (!aria || panels.clone().all(|id| !self.ids.contains(&id)))
            {
                self.ids.extend(controls);
                if aria {
                    self.ids.extend(panels);
                }
                return group;
            }
        }
    }
}
