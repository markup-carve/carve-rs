//! Inline HTML to inline nodes (C2-M-014 to C2-M-020, C2-M-044 to C2-M-051),
//! with the elements and carriers of a 0.2 render (C2-H-072 to C2-H-101).

use super::attrs::{self, Mapped, Treatment, class_list, is_key, is_raw_format, is_raw_span};
use super::dom::{Dom, Id};
use super::keys::{
    BRACKET_KEY, UNSPELLABLE_KEY, undefinable_key, unspellable_key, unspelled_label,
};
use super::line_ends::{CopyBudget, LineEnds, line_children};
use super::notes;
use super::value::{Map, Value, arr, obj};
use super::{Code, Cx};
use crate::chars::{fold_label, js_space};

pub(crate) fn ty(v: &Value) -> &str {
    v["type"].as_str().unwrap_or("")
}

pub(crate) fn node(kind: &str) -> Map {
    let mut m = Map::new();
    m.insert("type".into(), kind.into());
    m
}

pub(crate) fn with(kind: &str, children: Vec<Value>, mapped: &Mapped) -> Value {
    let mut m = node(kind);
    m.insert("children".into(), Value::Array(children));
    mapped.apply(&mut m);
    Value::Object(m)
}

/// A node of `kind` holding `children`, moved where `obj!` would take a copy.
pub(crate) fn parent(kind: &str, children: Vec<Value>) -> Value {
    let mut m = node(kind);
    m.insert("children".into(), Value::Array(children));
    Value::Object(m)
}

/// [`parent`] with a `role`.
pub(crate) fn with_role(kind: &str, role: &str, children: Vec<Value>) -> Value {
    let mut m = node(kind);
    m.insert("role".into(), role.into());
    m.insert("children".into(), Value::Array(children));
    Value::Object(m)
}

/// The text a reference's label would be spelled from.
#[derive(Clone, Copy)]
enum Label<'a> {
    Inlines(&'a [Value]),
    Text(Option<&'a str>),
}

fn blank(s: &str) -> bool {
    s.bytes().all(|b| matches!(b, b' ' | b'\t' | b'\n'))
}

/// C2-I-072, C2-I-079: a text that folds to an empty key spells no collapsed or shortcut label.
fn blank_label(label: Label<'_>) -> bool {
    match label {
        Label::Text(t) => blank(t.unwrap_or("")),
        Label::Inlines(children) => children.iter().all(|c| match ty(c) {
            "soft_break" => true,
            "text" => c.get("value").and_then(Value::as_str).is_some_and(blank),
            _ => false,
        }),
    }
}

/// A plain label identical to its key cannot change its fold when written.
fn plain_key_label(label: Label<'_>, key: &str) -> bool {
    let text = match label {
        Label::Text(text) => text,
        Label::Inlines(children) => match children {
            [only] if ty(only) == "text" => only.get("value").and_then(Value::as_str),
            _ => None,
        },
    };
    text == Some(key)
        && !key.is_empty()
        && key.chars().all(|c| c.is_alphanumeric() || c == ' ')
        && !key.starts_with(' ')
        && !key.ends_with(' ')
        && !key.contains("  ")
}

pub(crate) fn text(value: &str) -> Value {
    sourced_text(value, None)
}

fn sourced_text(value: &str, source: Option<&Value>) -> Value {
    let mut m = Map::with_capacity(2 + usize::from(source.is_some()));
    m.insert("type".into(), "text".into());
    let value = if value.contains('\0') {
        value.replace('\0', "\u{fffd}")
    } else {
        value.to_string()
    };
    m.insert("value".into(), value.into());
    if let Some(at) = source {
        m.push_last(TEXT_SOURCE.into(), at.clone());
    }
    Value::Object(m)
}

fn soft_break(source: Option<&Value>) -> Value {
    let mut m = Map::with_capacity(1 + usize::from(source.is_some()));
    m.insert("type".into(), "soft_break".into());
    if let Some(at) = source {
        m.push_last(TEXT_SOURCE.into(), at.clone());
    }
    Value::Object(m)
}

pub(crate) fn soft_text(value: &str) -> Vec<Value> {
    sourced_soft_text(value, None)
}

/// [`soft_text`] with each node tagged with `source`, a [`TEXT_SOURCE`] index.
fn sourced_soft_text(value: &str, source: Option<&Value>) -> Vec<Value> {
    let mut out = Vec::new();
    let mut start = 0;
    let bytes = value.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        let b = bytes.get(at).copied().unwrap_or(0);
        if b != b'\n' && b != b'\r' {
            at += 1;
            continue;
        }
        if at > start {
            out.push(sourced_text(value.get(start..at).unwrap_or(""), source));
        }
        out.push(soft_break(source));
        if b == b'\r' && bytes.get(at + 1) == Some(&b'\n') {
            at += 1;
        }
        at += 1;
        start = at;
    }
    if start < bytes.len() {
        out.push(sourced_text(value.get(start..).unwrap_or(""), source));
    }
    out
}

fn str_of(v: &Value) -> &str {
    v["value"].as_str().unwrap_or("")
}

fn set_str(v: &mut Value, s: String) {
    if let Some(m) = v.as_object_mut() {
        m.insert("value".into(), s.into());
    }
}

pub(crate) fn coalesce(children: Vec<Value>) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::with_capacity(children.len());
    for child in children {
        if ty(&child) == "text"
            && let Some(prev) = out.last_mut()
            && ty(prev) == "text"
        {
            if let Some(Value::String(s)) = prev.get_mut("value") {
                s.to_mut().push_str(str_of(&child));
            } else {
                set_str(prev, str_of(&child).to_string());
            }
            if let Some(m) = prev.as_object_mut() {
                if let Some(source) = child.get(SOURCE_TRAILING) {
                    m.insert(SOURCE_TRAILING.into(), source.clone());
                } else {
                    m.remove(SOURCE_TRAILING);
                }
            }
            continue;
        }
        out.push(child);
    }
    out
}

fn edge_byte(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\x0c' | b'\r')
}

fn carries_edge_space(value: &Value, front: bool) -> bool {
    match ty(value) {
        "span" => span_kids(value)
            .and_then(|kids| if front { kids.first() } else { kids.last() })
            .is_some_and(|edge| {
                carries_edge_space(edge, front) || (!front && ty(edge) == "hard_break")
            }),
        "soft_break" => true,
        "text" => {
            let bytes = str_of(value).as_bytes();
            bytes.first().copied().is_some_and(edge_byte)
                || bytes.last().copied().is_some_and(edge_byte)
        }
        _ => false,
    }
}

fn may_trim_edges(children: &[Value]) -> bool {
    children
        .first()
        .is_some_and(|first| carries_edge_space(first, true))
        || children
            .last()
            .is_some_and(|last| carries_edge_space(last, false) || ty(last) == "hard_break")
}

fn span_kids(value: &Value) -> Option<&Vec<Value>> {
    value.get("children").and_then(Value::as_array)
}

fn span_kids_mut(value: &mut Value) -> Option<&mut Vec<Value>> {
    value.get_mut("children").and_then(Value::as_array_mut)
}

pub(crate) fn paragraph(children: Vec<Value>) -> Value {
    parent("paragraph", coalesce(children))
}

const EDGE_ELEMENTS: &[&str] = &[
    "p",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "td",
    "th",
    "dt",
    "caption",
    "figcaption",
];

fn horizontal(c: char) -> bool {
    c == ' ' || c == '\t'
}

fn edge_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\x0c' | '\r')
}

fn edge_space_but_form_feed(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r')
}

fn is_break(v: Option<&Value>) -> bool {
    v.is_some_and(|v| matches!(ty(v), "soft_break" | "hard_break"))
}

/// `seen` gets the node whose whitespace a line-ending normalization changed,
/// before it leaves the run, and whether its leading edge changed.
fn append_soft(out: &mut Vec<Value>, child: Value, seen: &mut impl FnMut(&Value, bool)) -> bool {
    let mut changed = false;
    if let Some(prev) = out.last_mut()
        && ty(prev) == "text"
    {
        let value = str_of(prev).trim_end_matches(horizontal).to_string();
        let empty = value.is_empty();
        if value != str_of(prev) {
            set_str(prev, value);
            seen(prev, false);
            changed = true;
        }
        if empty {
            out.pop();
        }
    }
    if is_break(out.last()) {
        if !changed {
            seen(&child, false);
        }
        return true;
    }
    out.push(child);
    changed
}

/// C2-H-045: a render writes a hard break as `<br>` and a line ending.
fn append_hard(out: &mut Vec<Value>, child: Value, seen: &mut impl FnMut(&Value, bool)) -> bool {
    let dropped = out.last().is_some_and(|v| ty(v) == "soft_break");
    if dropped && let Some(soft) = out.pop() {
        seen(&soft, false);
    }
    out.push(child);
    dropped
}

fn append_text(
    out: &mut Vec<Value>,
    mut child: Value,
    seen: &mut impl FnMut(&Value, bool),
) -> bool {
    if !is_break(out.last()) {
        out.push(child);
        return false;
    }
    let value = str_of(&child).trim_start_matches(horizontal).to_string();
    let changed = value != str_of(&child);
    let empty = value.is_empty();
    if changed || empty {
        seen(&child, true);
    }
    if !empty {
        set_str(&mut child, value);
        out.push(child);
    }
    changed || empty
}

fn math_append_soft(out: &mut Vec<(Value, Id)>, child: Value, source: Id) -> Option<Id> {
    let mut changed = None;
    // The texts are not joined yet: trim each one the line ending follows, nearest first.
    while let Some((previous, previous_source)) = out.last_mut()
        && ty(previous) == "text"
    {
        let value = str_of(previous).trim_end_matches(horizontal).to_string();
        if value != str_of(previous) {
            set_str(previous, value);
            changed = changed.or(Some(*previous_source));
        }
        if !str_of(previous).is_empty() {
            break;
        }
        out.pop();
    }
    if out.last().is_some_and(|(value, _)| is_break(Some(value))) {
        return changed.or(Some(source));
    }
    out.push((child, source));
    changed
}

fn math_append_text(out: &mut Vec<(Value, Id)>, mut child: Value, source: Id) -> Option<Id> {
    if !out.last().is_some_and(|(value, _)| is_break(Some(value))) {
        out.push((child, source));
        return None;
    }
    let value = str_of(&child).trim_start_matches(horizontal).to_string();
    let changed = value != str_of(&child) || value.is_empty();
    if !value.is_empty() {
        set_str(&mut child, value);
        out.push((child, source));
    }
    changed.then_some(source)
}

/// Whether `item` starts or ends with whitespace or a break, its own or that of the content at its edge.
fn is_spacing(item: &Value, end: bool) -> bool {
    let mut edge = item;
    while let Some(kids) = line_children(edge) {
        let Some(kid) = (if end { kids.last() } else { kids.first() }) else {
            return false;
        };
        edge = kid;
    }
    if ty(edge) == "text" {
        let value = str_of(edge);
        let c = if end {
            value.chars().next_back()
        } else {
            value.chars().next()
        };
        return c.is_some_and(js_space);
    }
    is_break(Some(edge))
}

const TABLE_PARTS: &[&str] = &["thead", "tbody", "tfoot", "tr", "td", "th"];

/// Whether `id` starts and ends lines of its own; a dropped element such as `<meta>` shows nothing.
fn separates(dom: &Dom, id: Id) -> bool {
    dom.is_element(id)
        && (dom.tag(id).is_some_and(|t| TABLE_PARTS.contains(&t))
            || (attrs::is_block_element(dom, id) && attrs::treatment(dom, id) != Treatment::Drop))
}

impl Cx {
    /// C2-M-014: the inline content of `nodes`, where a space keeps a block element apart from the content beside it.
    fn separated_content(&mut self, nodes: &[Id]) -> Vec<Value> {
        let mut out: Vec<Value> = Vec::new();
        let mut boundary = false;
        for &n in nodes {
            let items = self.inline(n);
            let block = separates(&self.dom, n);
            boundary |= block;
            let Some(first) = items.first() else { continue };
            if boundary
                && out.last().is_some_and(|last| !is_spacing(last, true))
                && !is_spacing(first, false)
            {
                out.push(sourced_text(" ", None));
            }
            out.extend(items);
            boundary = block;
        }
        out
    }

    pub(crate) fn normalize_breaks(&mut self, children: Vec<Value>, host: Id) -> Vec<Value> {
        let mut out = Vec::with_capacity(children.len());
        let mut changed = false;
        let mut source = None;
        // carve#7347, C2-M-081: the first text or break whose whitespace changed.
        let mut seen = |node: &Value, leading: bool| {
            if source.is_none() {
                source = self
                    .text_source(node)
                    .map(|(first, last)| if leading { first } else { last });
            }
        };
        for child in children {
            changed = match ty(&child) {
                "soft_break" => append_soft(&mut out, child, &mut seen),
                "hard_break" => append_hard(&mut out, child, &mut seen),
                "text" => append_text(&mut out, child, &mut seen),
                _ => {
                    out.push(child);
                    false
                }
            } || changed;
        }
        if changed {
            self.report(
                source.unwrap_or(host),
                Code::WhitespaceNormalized,
                "HTML whitespace around a line ending removed",
            );
        }
        out
    }

    /// The first and last HTML node of a text or soft break, see [`TEXT_SOURCE`].
    fn text_source(&self, v: &Value) -> Option<(Id, Id)> {
        let at = v.get(TEXT_SOURCE)?.as_u64()?;
        self.text_sources.get(usize::try_from(at).ok()?).copied()
    }

    /// The first HTML node of a text or soft break.
    pub(crate) fn text_leading_source(&self, v: &Value) -> Option<Id> {
        self.text_source(v).map(|(first, _)| first)
    }

    /// The last HTML node of a text or soft break.
    pub(crate) fn text_trailing_source(&self, v: &Value) -> Option<Id> {
        self.text_source(v).map(|(_, last)| last)
    }

    fn new_text_source(&mut self, first: Id, last: Id) -> Value {
        let at = serde_json::Number::from(self.text_sources.len());
        self.text_sources.push((first, last));
        Value::Number(at)
    }

    /// carve#7347: the texts and soft breaks `id` gave, unless a deeper node gave them.
    fn sourced(&mut self, mut items: Vec<Value>, id: Id) -> Vec<Value> {
        let mut at = None;
        for item in &mut items {
            if !matches!(ty(item), "text" | "soft_break") || item.get(TEXT_SOURCE).is_some() {
                continue;
            }
            let index = at
                .get_or_insert_with(|| self.new_text_source(id, id))
                .clone();
            if let Some(m) = item.as_object_mut() {
                m.push_last(TEXT_SOURCE.into(), index);
            }
        }
        items
    }

    /// [`coalesce`] that keeps the first leading and the last trailing source node.
    pub(crate) fn coalesce_sourced(&mut self, children: Vec<Value>) -> Vec<Value> {
        let mut out: Vec<Value> = Vec::with_capacity(children.len());
        for child in children {
            if ty(&child) == "text"
                && let Some(prev) = out.last_mut()
                && ty(prev) == "text"
            {
                if let Some(Value::String(s)) = prev.get_mut("value") {
                    s.to_mut().push_str(str_of(&child));
                } else {
                    set_str(prev, str_of(&child).to_string());
                }
                let joined = out.last().and_then(|p| self.text_source(p));
                if let Some(m) = out.last_mut().and_then(Value::as_object_mut) {
                    if let Some(source) = child.get(SOURCE_TRAILING) {
                        m.insert(SOURCE_TRAILING.into(), source.clone());
                    } else {
                        m.remove(SOURCE_TRAILING);
                    }
                }
                if let (Some((first, _)), Some((_, last))) = (joined, self.text_source(&child)) {
                    let index = self.new_text_source(first, last);
                    if let Some(m) = out.last_mut().and_then(Value::as_object_mut) {
                        m.remove_last(TEXT_SOURCE);
                        m.push_last(TEXT_SOURCE.into(), index);
                    }
                }
                continue;
            }
            out.push(child);
        }
        out
    }

    /// C2-M-018, C2-M-019: whitespace and breaks at the edges of a block.
    pub(crate) fn trim_inline_edges(&mut self, children: Vec<Value>, host: Id) -> Vec<Value> {
        if !may_trim_edges(&children) {
            return children;
        }
        let raw = if self.dom.is_element(host) {
            self.kids(host)
        } else {
            vec![host]
        };
        self.trim_inline_edges_from(children, host, &raw)
    }

    pub(crate) fn trim_inline_edges_from(
        &mut self,
        mut children: Vec<Value>,
        host: Id,
        raw: &[Id],
    ) -> Vec<Value> {
        if !may_trim_edges(&children) {
            return children;
        }
        // CommonMark strips spaces and tabs at a block's edges, not U+000C; a
        // GFM table cell strips it (carve#7076).
        let edge: fn(char) -> bool = if self.edges == super::Edges::Markdown
            && !self.dom.tag(host).is_some_and(|t| t == "td" || t == "th")
        {
            edge_space_but_form_feed
        } else {
            edge_space
        };
        // A text names its own HTML text node; the edge keys name the element it came through.
        let first_source = children.first().and_then(|v| {
            matches!(ty(v), "text" | "soft_break")
                .then(|| self.text_leading_source(v))
                .flatten()
                .or_else(|| source_id(v, SOURCE_LEADING))
        });
        let last = children.last();
        let last_source = last.and_then(|v| {
            matches!(ty(v), "text" | "soft_break")
                .then(|| self.text_trailing_source(v))
                .flatten()
                .or_else(|| source_id(v, SOURCE_TRAILING))
        });
        let last_is_text = last.is_some_and(|v| ty(v) == "text");
        let leading = trim_leading(&mut children, edge, false);
        let mut dropped = Vec::new();
        let trailing = trim_trailing(&mut children, edge, &mut dropped, false);
        if leading || trailing {
            let first_text = raw.iter().copied().find(|&id| self.dom.is_text(id));
            let last_text = raw.iter().rev().copied().find(|&id| self.dom.is_text(id));
            let removed_source = dropped.first().and_then(|v| source_id(v, SOURCE_TRAILING));
            let at = if leading {
                first_source.or(first_text).or_else(|| raw.first().copied())
            } else if last_is_text {
                last_source.or(last_text).or_else(|| raw.last().copied())
            } else {
                removed_source
                    .or(last_source)
                    .or(last_text)
                    .or_else(|| raw.last().copied())
            };
            self.report(
                at.unwrap_or(host),
                Code::WhitespaceNormalized,
                "Whitespace at the edge of a block removed",
            );
            let fallback = raw.last().copied().unwrap_or(host);
            for br in &dropped {
                self.report_dropped_break(br, fallback);
            }
        }
        children
    }

    pub(crate) fn inline_children(&mut self, id: Id) -> Vec<Value> {
        let nodes = self.kids(id);
        self.inline_of(id, &nodes)
    }

    pub(crate) fn inline_of(&mut self, id: Id, nodes: &[Id]) -> Vec<Value> {
        let children = self.separated_content(nodes);
        let children = self.coalesce_sourced(children);
        let children = self.normalize_breaks(children, id);
        if self.dom.tag(id).is_some_and(|t| EDGE_ELEMENTS.contains(&t)) {
            self.trim_inline_edges_from(children, id, nodes)
        } else {
            children
        }
    }

    pub(crate) fn inline(&mut self, id: Id) -> Vec<Value> {
        if let Some((parent, read)) = self.probe_reads.as_mut()
            && *parent != id
        {
            read.push(id);
            return Vec::new();
        }
        if self.probe_skip.as_ref().is_some_and(|s| s.contains(&id)) {
            return Vec::new();
        }
        let mut result = if self.dom.is_text(id) {
            let source = self.new_text_source(id, id);
            sourced_soft_text(self.dom.text(id), Some(&source))
        } else if self.dom.is_comment(id) {
            let items = self.raw_inline(id);
            self.sourced(items, id)
        } else if self.dom.is_element(id) {
            let items = self.inline_element(id);
            self.sourced(items, id)
        } else {
            self.report(id, Code::ElementDropped, "Doctype dropped");
            Vec::new()
        };
        // The source run names direct nodes. Children returned through an
        // unwrapped parent need their identities carried into its caller.
        if self
            .unwrapped_parent
            .is_none_or(|parent| self.dom.parent(id) != Some(parent))
        {
            return result;
        }
        for value in &mut result {
            if ty(value) != "span"
                && carries_edge_space(value, true)
                && let Some(m) = value.as_object_mut()
            {
                self.source_ids = super::SourceTracking::Present;
                let source = Value::from(id);
                if m.get(SOURCE_LEADING).is_none() {
                    m.insert(SOURCE_LEADING.into(), source.clone());
                }
                if m.get(SOURCE_TRAILING).is_none() {
                    m.insert(SOURCE_TRAILING.into(), source);
                }
            }
        }
        result
    }

    /// C2-M-065, C2-M-066: a comment or raw element in inline content.
    fn raw_inline(&mut self, id: Id) -> Vec<Value> {
        if !self.keeps_raw(id) {
            return Vec::new();
        }
        vec![obj! { "type" => "raw_inline", "format" => "html", "value" => self.raw_value(id) }]
    }

    /// C2-M-065, C2-M-067: the outer HTML, without the reserved names.
    pub(crate) fn raw_value(&self, id: Id) -> String {
        self.dom.outer_html(id, &attrs::is_carrier)
    }

    /// C2-M-066: with `rawHtml` off, raw content is dropped and reported.
    pub(crate) fn keeps_raw(&mut self, id: Id) -> bool {
        if self.raw_html {
            return true;
        }
        self.report(
            id,
            Code::ElementDropped,
            "Raw content dropped with rawHtml off",
        );
        false
    }

    /// C2-M-057: an element of the treatment `drop` is reported, but `rp`.
    pub(crate) fn drop_element(&mut self, id: Id) {
        if !self.dom.is(id, "rp") {
            let tag = self.dom.tag_name(id);
            self.report(id, Code::ElementDropped, format!("HTML {tag} dropped"));
        }
    }

    fn treated(&mut self, id: Id) -> Option<Vec<Value>> {
        let kind = attrs::treatment(&self.dom, id);
        let tag = self.dom.tag_name(id);
        if kind == Treatment::Drop {
            self.drop_element(id);
            return Some(Vec::new());
        }
        // C2-M-066: an `<input>` that is no task box is raw.
        if kind == Treatment::Raw || &*tag == "input" {
            return Some(self.raw_inline(id));
        }
        if kind == Treatment::Unwrap || attrs::is_orphan(&self.dom, id) {
            if &*tag != "html" && &*tag != "body" {
                self.report(id, Code::ElementMapped, format!("HTML {tag} unwrapped"));
            }
            let previous = self.unwrapped_parent.replace(id);
            let children = self.inline_children(id);
            self.unwrapped_parent = previous;
            return Some(children);
        }
        // C2-M-014: a block element in inline content is a span.
        if kind == Treatment::Map && !attrs::is_block_element(&self.dom, id) {
            return None;
        }
        self.report(
            id,
            Code::ElementMapped,
            format!("HTML {tag} read as a span"),
        );
        let children = self.inline_children(id);
        let mapped = self.plain_attrs(id);
        Some(self.non_empty(vec![with("span", children, &mapped)], id))
    }

    fn inline_element(&mut self, id: Id) -> Vec<Value> {
        if let Some(u) = self.inline_snippet(id) {
            return u;
        }
        let nodes = self.element_inline(id);
        if self.line_ends == LineEnds::Split {
            self.split_at_breaks(nodes, id)
        } else {
            nodes
        }
    }

    fn element_inline(&mut self, id: Id) -> Vec<Value> {
        if let Some(own) = self.carve_inline(id) {
            return self.non_empty(own, id);
        }
        if let Some(kept) = self.treated(id) {
            return kept;
        }
        if let Some(leaf) = self.leaf_inline(id) {
            return leaf;
        }
        let children = self.inline_children(id);
        let tag = self.dom.tag_name(id);
        if let Some(kind) = format_kind(&tag) {
            let mut mapped = self.plain_attrs(id);
            if matches!(kind, "insert" | "delete") {
                revision_keys(&mut mapped, &[("data-author", "author")]);
            }
            return self.non_empty(vec![with(kind, children, &mapped)], id);
        }
        match &*tag {
            "a" => {
                let link = self.html_link(id, children);
                self.non_empty(link, id)
            }
            "abbr" => self.html_abbreviation(id, children),
            "time" | "kbd" => vec![self.semantic_span(id, children)],
            _ => {
                let mapped = self.plain_attrs(id);
                self.non_empty(vec![with("span", children, &mapped)], id)
            }
        }
    }

    fn leaf_inline(&mut self, id: Id) -> Option<Vec<Value>> {
        Some(match self.dom.tag(id)? {
            "br" => vec![self.html_break(id)],
            "img" => self.html_image(id),
            "math" => self.html_math(id),
            "ruby" => self.html_ruby(id),
            "code" => {
                let mut m = node("code");
                m.insert("value".into(), self.code_value(id).into());
                self.plain_attrs(id).apply(&mut m);
                self.non_empty(vec![Value::Object(m)], id)
            }
            _ => return None,
        })
    }

    /// C2-M-052: a `<br>` keeps its attributes on the hard break (carve#7250).
    fn html_break(&mut self, id: Id) -> Value {
        let mut m = node("hard_break");
        self.plain_attrs(id).apply(&mut m);
        if m.len() > 1 {
            let at = serde_json::Number::from(self.break_sources.len());
            m.insert(BREAK_SOURCE.into(), Value::Number(at));
            self.break_sources.push(id);
        }
        self.source_ids = super::SourceTracking::Present;
        m.insert(SOURCE_TRAILING.into(), Value::from(id));
        Value::Object(m)
    }

    /// carve#7250: reports what C2-M-052 kept on a break the import then removes.
    pub(crate) fn report_dropped_break(&mut self, br: &Value, fallback: Id) {
        let at = br
            .get(BREAK_SOURCE)
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
            .and_then(|n| self.break_sources.get(n).copied())
            .unwrap_or(fallback);
        for name in break_attribute_names(br) {
            self.report(
                at,
                Code::AttributeDropped,
                format!("Attribute {name} of br dropped"),
            );
        }
    }

    /// C2-M-069: an inline node that needs content and has none is dropped. An
    /// attributed span and a link with a destination have empty source
    /// spellings, so neither needs content. A drop that loses an attribute is
    /// reported.
    pub(super) fn non_empty(&mut self, nodes: Vec<Value>, id: Id) -> Vec<Value> {
        let mut out = Vec::with_capacity(nodes.len());
        for item in nodes {
            let kind = ty(&item).to_string();
            // C2-I-017: a code span needs a character; a lone backtick run is text.
            let empty = item
                .get("children")
                .and_then(Value::as_array)
                .is_some_and(Vec::is_empty)
                || item.get("value").and_then(Value::as_str) == Some("");
            if !NEEDS_CONTENT.contains(&kind.as_str()) || !empty {
                out.push(item);
                continue;
            }
            let kept = ["attrs", "lang", "dir"]
                .iter()
                .any(|field| item.get(*field).is_some());
            if kind == "span" && kept {
                out.push(item);
                continue;
            }
            let reportable = item.get("attrs").is_some()
                || item.get("dir").is_some()
                || item
                    .get("lang")
                    .and_then(Value::as_str)
                    .is_some_and(|lang| !lang.is_empty());
            if reportable {
                let tag = self.dom.tag_name(id);
                self.report(
                    id,
                    Code::StructureRepaired,
                    format!("Empty HTML {tag} with attributes dropped"),
                );
            }
        }
        out
    }

    fn carve_inline(&mut self, id: Id) -> Option<Vec<Value>> {
        match self.dom.tag(id)? {
            "a" => self.footnote_inline(id).or_else(|| self.anchor_carrier(id)),
            "span" => self
                .ranged_comment(id)
                .or_else(|| self.span_carrier(id))
                .or_else(|| self.classed_span(id)),
            "sup" => self.note_sup(id),
            _ => None,
        }
    }

    /// C2-M-062: a `<sup>` that only holds a note reference, or whose first
    /// class is `footnote-ref`, is that reference alone.
    fn note_sup(&mut self, id: Id) -> Option<Vec<Value>> {
        if notes::is_authored_markup(&self.dom, id) {
            return None;
        }
        let nodes = self.kids(id);
        if let [only] = nodes.as_slice()
            && notes::is_note_ref(&self.dom, *only)
        {
            return self.footnote_inline(*only);
        }
        if class_list(&self.dom, id).first().map(String::as_str) != Some("footnote-ref") {
            return None;
        }
        let anchor = self
            .dom
            .elements(id)
            .into_iter()
            .find(|&c| self.dom.is(c, "a"))?;
        if notes::is_note_ref(&self.dom, anchor) {
            return self.footnote_inline(anchor);
        }
        let key = footnote_key(self.dom.attr(anchor, "href").unwrap_or(""));
        Some(vec![
            obj! { "type" => "footnote_ref", "key" => key, "namespace" => "footnote" },
        ])
    }

    /// C2-H-088: a note reference; C2-H-114: its key or the inline footnote.
    fn footnote_inline(&mut self, id: Id) -> Option<Vec<Value>> {
        // C2-M-063: a backlink is dropped without a report.
        if notes::is_backlink(&self.dom, id) {
            return Some(Vec::new());
        }
        if !notes::is_note_ref(&self.dom, id) {
            return None;
        }
        if self.dropped_mark(id) {
            return Some(Vec::new());
        }
        let href = self.dom.attr(id, "href").unwrap_or("").to_string();
        let target = href.strip_prefix('#').unwrap_or(&href).to_string();
        let note = self.notes.get(&target).cloned();
        // C2-M-062: naming no note, with no fragment or one that is empty once
        // the prefixes are cut, it is a link.
        if note.is_none() {
            match href.find('#') {
                None => return None,
                Some(hash) if footnote_key(href.get(hash + 1..).unwrap_or("")).is_empty() => {
                    return None;
                }
                Some(_) => {}
            }
        }
        let label = self
            .dom
            .attr(id, "data-carve-footnote-label")
            .map(str::to_string);
        let generated = is_generated_ref_id(self.dom.attr(id, "id"), &href, &self.dom.plain(id));
        let mut omit = vec!["href", "role", "data-footnote-ref"];
        if generated {
            omit.push("id");
        }
        let mapped = self.attrs(id, &omit, false);
        if let Some(n) = &note
            && n.inline
            && label.is_none()
        {
            let children = self.note_inline(n.item);
            return Some(vec![with("inline_footnote", children, &mapped)]);
        }
        let key = self.note_key(id, label.as_deref(), note.as_ref(), &href);
        let mut m = node("footnote_ref");
        m.insert("key".into(), key.into());
        m.insert("namespace".into(), "footnote".into());
        mapped.apply(&mut m);
        Some(vec![Value::Object(m)])
    }

    fn note_key(
        &mut self,
        id: Id,
        label: Option<&str>,
        note: Option<&notes::Note>,
        href: &str,
    ) -> String {
        if self.dom.has(id, "data-carve-xref") {
            self.ignored_carrier(id, "data-carve-xref", "the element is a footnote reference");
        }
        let fault = label.and_then(|l| label_fault(&self.dom, id, l, note));
        if let Some(l) = label
            && fault.is_none()
        {
            return l.to_string();
        }
        if let Some(f) = fault {
            self.ignored_carrier(id, "data-carve-footnote-label", f);
        }
        note.and_then(|n| n.label.clone())
            .unwrap_or_else(|| footnote_key(href))
    }

    /// C2-H-090: the body of an inline footnote is one paragraph.
    fn note_inline(&mut self, item: Id) -> Vec<Value> {
        let kids = self.dom.elements(item);
        let Some(p) = kids.into_iter().find(|&c| self.dom.is(c, "p")) else {
            return Vec::new();
        };
        // The note has lines of its own, also in a line block.
        let line_ends = std::mem::replace(&mut self.line_ends, LineEnds::Keep);
        let children = self.inline_children(p);
        self.line_ends = line_ends;
        children
    }

    fn anchor_carrier(&mut self, id: Id) -> Option<Vec<Value>> {
        let forms = link_forms(&self.dom, id);
        if forms.len() > 1 {
            for name in forms.iter().filter(|f| **f != "data-carve-ref") {
                self.ignored_carrier(id, name, "the link has one form");
            }
            return None;
        }
        let form = forms.first().copied();
        if !matches!(form, Some("data-carve-autolink" | "data-carve-xref")) {
            return None;
        }
        self.report_stray_carrier(id);
        if form == Some("data-carve-autolink") {
            self.autolink(id)
        } else {
            self.xref(id)
        }
    }

    fn autolink(&mut self, id: Id) -> Option<Vec<Value>> {
        let href = self.dom.attr(id, "href").map(str::to_string);
        let Some(href) = href.filter(|_| self.dom.elements(id).is_empty()) else {
            self.ignored_carrier(
                id,
                "data-carve-autolink",
                "an autolink is a destination and its text",
            );
            return None;
        };
        if href.contains(URL_SPACE) {
            self.ignored_carrier(id, "data-carve-autolink", "an autolink holds no whitespace");
            return None;
        }
        let label = self.dom.plain(id);
        let mut m = node("autolink");
        m.insert("href".into(), href.clone().into());
        if label != href {
            m.insert("text".into(), label.into());
        }
        self.attrs(id, &["href"], false).apply(&mut m);
        Some(vec![Value::Object(m)])
    }

    /// C2-H-096: the text of a cross-reference is generated; its target reads back.
    fn xref(&mut self, id: Id) -> Option<Vec<Value>> {
        let href = self.dom.attr(id, "href").unwrap_or("").to_string();
        let key = href.strip_prefix('#').unwrap_or("");
        // C2-I-096: a cross-reference id holds no `>`, space or line break.
        if !href.starts_with('#') || key.is_empty() || key.contains(['>', ' ', '\n']) {
            self.ignored_carrier(id, "data-carve-xref", "the target is no cross-reference id");
            return None;
        }
        let mut m = node("xref");
        m.insert("key".into(), key.into());
        m.insert("namespace".into(), "heading".into());
        m.insert("href".into(), href.clone().into());
        self.attrs(id, &["href"], false).apply(&mut m);
        Some(vec![Value::Object(m)])
    }

    fn span_carrier(&mut self, id: Id) -> Option<Vec<Value>> {
        if let Some(raw) = self.dom.attr(id, "data-carve-raw").map(str::to_string) {
            return self.raw_span(id, &raw);
        }
        if self.dom.has(id, "data-carve-caption-number") {
            return self.caption_number(id);
        }
        None
    }

    fn in_caption(&self, id: Id) -> bool {
        let mut at = self.dom.parent(id);
        while let Some(p) = at {
            if matches!(self.dom.tag(p), Some("figcaption" | "caption")) {
                return true;
            }
            at = self.dom.parent(p);
        }
        false
    }

    /// C2-H-186: a caption number mark in place of the span.
    fn caption_number(&mut self, id: Id) -> Option<Vec<Value>> {
        if self.in_caption(id)
            && self.dom.attrs(id).len() == 1
            && self.dom.children(id).iter().all(|&c| self.dom.is_text(c))
        {
            return Some(vec![obj! { "type" => "caption_number" }]);
        }
        self.ignored_carrier(
            id,
            "data-carve-caption-number",
            "the mark stands outside a caption, holds an element or has attributes",
        );
        None
    }

    /// C2-H-051, C2-H-186: a raw span.
    fn raw_span(&mut self, id: Id, format: &str) -> Option<Vec<Value>> {
        if !is_raw_span(&self.dom, id) {
            let reason = if is_raw_format(format) {
                "the span holds an element or has attributes"
            } else {
                "the value is no raw format name"
            };
            self.ignored_carrier(id, "data-carve-raw", reason);
            return None;
        }
        if !self.keeps_raw(id) {
            return Some(Vec::new());
        }
        Some(vec![
            obj! { "type" => "raw_inline", "format" => format, "value" => self.dom.plain(id) },
        ])
    }

    /// The spans whose classes a 0.2 render gives the node it writes.
    fn classed_span(&mut self, id: Id) -> Option<Vec<Value>> {
        let classes = class_list(&self.dom, id);
        let first = classes.first()?.clone();
        let second = classes.get(1).map(String::as_str);
        if first == "math" && matches!(second, Some("inline" | "display")) {
            return self.math_span(id, second == Some("display"));
        }
        if first == "critic-comment" {
            let mut m = node("critic_comment");
            m.insert("value".into(), self.dom.plain(id).into());
            let mut mapped = self.plain_attrs(id).without_classes(&[&first]);
            revision_keys(
                &mut mapped,
                &[("data-author", "author"), ("data-datetime", "datetime")],
            );
            mapped.apply(&mut m);
            return Some(vec![Value::Object(m)]);
        }
        if first == "mention" || first == "tag" {
            return self.social_span(id, &first);
        }
        // C2-M-035 row `ext`, C2-I-094: NAME has the shape of a key.
        if let Some(name) = first.strip_prefix("ext-")
            && is_key(name)
        {
            let children = self.inline_children(id);
            let mapped = self.plain_attrs(id).without_classes(&[&first]);
            let mut m = node("inline_extension");
            m.insert("name".into(), name.into());
            m.insert("children".into(), Value::Array(children));
            mapped.apply(&mut m);
            return Some(vec![Value::Object(m)]);
        }
        None
    }

    /// C2-M-113: a ranged comment is a point comment at its start; its end span is dropped.
    fn ranged_comment(&mut self, id: Id) -> Option<Vec<Value>> {
        match *self.ranged.get(&id)? {
            Ranged::End => Some(Vec::new()),
            Ranged::Empty => {
                self.report(
                    id,
                    Code::ElementDropped,
                    "Ranged comment without text dropped",
                );
                Some(Vec::new())
            }
            Ranged::Start { lost } => {
                let mut m = node("critic_comment");
                m.insert("value".into(), self.dom.plain(id).into());
                let mut mapped = self
                    .attrs(id, &["data-comment-id"], false)
                    .without_classes(&["comment-start"]);
                revision_keys(
                    &mut mapped,
                    &[("data-author", "author"), ("data-date", "datetime")],
                );
                mapped.apply(&mut m);
                if lost {
                    self.report(
                        id,
                        Code::StructureRepaired,
                        "Ranged comment read as a point comment; its range is lost",
                    );
                }
                Some(vec![Value::Object(m)])
            }
        }
    }

    /// C2-H-102: a formula between the delimiters of its display.
    fn math_span(&mut self, id: Id, display: bool) -> Option<Vec<Value>> {
        let value = self.dom.plain(id);
        let (open, close) = if display {
            ("\\[", "\\]")
        } else {
            ("\\(", "\\)")
        };
        if !value.starts_with(open) || !value.ends_with(close) || value.encode_utf16().count() < 4 {
            return None;
        }
        let inner = self.math_value(value.get(2..value.len() - 2).unwrap_or(""), id);
        let mapped = self
            .plain_attrs(id)
            .without_classes(&["math", "inline", "display"])
            .without_keys(&["role"]);
        let mut m = node("math");
        m.insert("display".into(), display.into());
        m.insert("value".into(), inner.into());
        mapped.apply(&mut m);
        Some(self.non_empty(vec![Value::Object(m)], id))
    }

    /// C2-M-117: a line edge of a math value keeps only the whitespace a parse keeps there (C2-I-002).
    fn math_value(&mut self, value: &str, id: Id) -> String {
        let trimmed = super::alt::line_edges(value);
        if trimmed != value {
            self.report(
                id,
                Code::WhitespaceNormalized,
                "Whitespace at a line edge of a math value removed",
            );
        }
        trimmed
    }

    /// C2-H-100: an inert mention or tag, its name behind its sigil.
    fn social_span(&mut self, id: Id, kind: &str) -> Option<Vec<Value>> {
        let strong = self.dom.elements(id);
        let name = self.dom.plain(id);
        let sigil = if kind == "mention" { '@' } else { '#' };
        let only_strong = matches!(strong.as_slice(), [s] if self.dom.is(*s, "strong"));
        let rest = name.strip_prefix(sigil)?;
        if !only_strong || rest.is_empty() {
            return None;
        }
        let mapped = self.plain_attrs(id).without_classes(&[kind]);
        let mut m = if kind == "tag" {
            let mut m = node("tag");
            m.insert("name".into(), rest.into());
            m
        } else {
            let mut m = node("mention");
            m.insert("target".into(), rest.into());
            m.insert("kind".into(), "user".into());
            m
        };
        mapped.apply(&mut m);
        Some(vec![Value::Object(m)])
    }

    /// C2-H-098, C2-H-075: an abbreviation a template defines, or a span.
    fn html_abbreviation(&mut self, id: Id, children: Vec<Value>) -> Vec<Value> {
        let expansion = self.dom.attr(id, "title").map(str::to_string);
        let key = self.dom.plain(id);
        let defined = self
            .abbreviations
            .get(&key)
            .is_some_and(|d| d["expansion"].as_str().map(str::to_string) == expansion);
        if defined && self.dom.elements(id).is_empty() {
            let mut m = node("abbreviation");
            m.insert("key".into(), key.into());
            m.insert("namespace".into(), "abbr".into());
            if let Some(e) = expansion {
                m.insert("expansion".into(), e.into());
            }
            self.attrs(id, &["title"], false).apply(&mut m);
            return vec![Value::Object(m)];
        }
        vec![self.semantic_span(id, children)]
    }

    /// C2-H-075: the span whose key named the element.
    fn semantic_span(&mut self, id: Id, children: Vec<Value>) -> Value {
        let tag = self.dom.tag_name(id);
        let target = match &*tag {
            "abbr" => Some("title"),
            "time" => Some("datetime"),
            _ => None,
        };
        let value = target
            .and_then(|t| self.dom.attr(id, t))
            .unwrap_or("")
            .to_string();
        let value = self.one_line(id, target.unwrap_or(""), value);
        let omit: Vec<&str> = target.into_iter().collect();
        let mut mapped = self.attrs(id, &omit, false);
        // C2-M-047: an authored attribute named like the key keeps its place, in upper case.
        for (key, _) in &mut mapped.attrs.key_values {
            if key.as_str() == &*tag {
                *key = tag.to_ascii_uppercase().to_string();
            }
        }
        mapped.attrs.key_values.insert(0, (tag.to_string(), value));
        with("span", children, &mapped)
    }

    fn html_math(&mut self, id: Id) -> Vec<Value> {
        let annotation = self
            .dom
            .elements(id)
            .into_iter()
            .flat_map(|c| self.dom.elements(c))
            .find(|&c| {
                self.dom.is(c, "annotation")
                    && matches!(
                        self.dom.attr(c, "encoding"),
                        Some("application/x-tex" | "text/x-tex" | "LaTeX")
                    )
            });
        let source = match annotation {
            Some(a) => Some(self.dom.plain(a)),
            None => self.dom.attr(id, "alttext").map(str::to_string),
        };
        if let Some(source) = source {
            let display = self.dom.attr(id, "display") == Some("block");
            let source = self.math_value(&source, id);
            return self.non_empty(
                vec![obj! { "type" => "math", "display" => display, "value" => source }],
                id,
            );
        }
        self.report(
            id,
            Code::ElementMapped,
            "MathML without a TeX source read as its text",
        );
        self.math_text(id)
    }

    /// C2-M-017, C2-M-049: fallback `MathML` text obeys the inline break rules.
    fn math_text(&mut self, id: Id) -> Vec<Value> {
        let mut pending = vec![id];
        let mut sourced = Vec::new();
        while let Some(next) = pending.pop() {
            if self.dom.is_text(next) {
                let index = self.new_text_source(next, next);
                sourced.extend(
                    sourced_soft_text(self.dom.text(next), Some(&index))
                        .into_iter()
                        .map(|v| (v, next)),
                );
            } else if self.dom.is_element(next) {
                pending.extend(self.dom.children(next).iter().rev().copied());
            }
        }
        let mut out = Vec::with_capacity(sourced.len());
        let mut changed_source = None;
        for (child, source) in sourced {
            let changed = match ty(&child) {
                "soft_break" => math_append_soft(&mut out, child, source),
                "text" => math_append_text(&mut out, child, source),
                _ => {
                    out.push((child, source));
                    None
                }
            };
            changed_source = changed_source.or(changed);
        }
        if let Some(source) = changed_source {
            self.report(
                source,
                Code::WhitespaceNormalized,
                "HTML whitespace around a line ending removed",
            );
        }
        self.coalesce_sourced(out.into_iter().map(|(value, _)| value).collect())
    }

    fn ruby_base(&mut self, id: Id) -> Vec<Value> {
        match self.dom.tag(id) {
            Some("rb") => self.inline_children(id),
            // C2-H-197: every render writes the parentheses again.
            Some("rp") => Vec::new(),
            _ => self.inline(id),
        }
    }

    fn html_ruby(&mut self, id: Id) -> Vec<Value> {
        let mut pairs = Vec::new();
        let mut base = Vec::new();
        for child in self.kids(id) {
            if self.dom.is(child, "rt") {
                let annotation = self.inline_children(child);
                pairs.push(obj! { "type" => "ruby_pair", "base" => coalesce(std::mem::take(&mut base)), "annotation" => annotation });
            } else {
                base.extend(self.ruby_base(child));
            }
        }
        if !base.is_empty() {
            self.report(
                id,
                Code::StructureRepaired,
                "Ruby base without annotation read as text",
            );
        }
        if pairs.is_empty() {
            return base;
        }
        let mut m = node("ruby");
        m.insert("pairs".into(), Value::Array(pairs));
        self.plain_attrs(id).apply(&mut m);
        let mut out = vec![Value::Object(m)];
        out.extend(base);
        out
    }

    /// C2-H-114, C2-H-117: the key and form of a reference.
    fn reference(&mut self, id: Id, label: Label<'_>) -> Option<(String, &'static str)> {
        let key = self.dom.attr(id, "data-carve-ref").map(str::to_string);
        let collapsed = self.dom.has(id, "data-carve-ref-collapsed");
        let shortcut = self.dom.has(id, "data-carve-ref-shortcut");
        if key.is_none() && !collapsed && !shortcut {
            return None;
        }
        if let Some((name, reason)) = self.reference_fault(id, key.as_deref(), collapsed) {
            self.ignored_carrier(id, name, reason);
            return None;
        }
        // Only its text could spell such a key (carve#7515).
        if key.as_deref().is_some_and(unspellable_key) && blank_label(label) {
            self.ignored_carrier(id, "data-carve-ref", UNSPELLABLE_KEY);
            return None;
        }
        let form = match (collapsed, shortcut) {
            (true, true) => {
                for name in ["data-carve-ref-collapsed", "data-carve-ref-shortcut"] {
                    self.ignored_carrier(id, name, "a reference has one form");
                }
                "full"
            }
            (true, false) => "collapsed",
            (false, true) => "shortcut",
            (false, false) => "full",
        };
        let form = self.spelled_form(id, form, label);
        Some((key?, form))
    }

    /// C2-H-186: the form carrier of a reference whose text has no spelling as its label is ignored.
    fn spelled_form(&mut self, id: Id, form: &'static str, label: Label<'_>) -> &'static str {
        if form == "full" || !blank_label(label) {
            return form;
        }
        let name = if form == "collapsed" {
            "data-carve-ref-collapsed"
        } else {
            "data-carve-ref-shortcut"
        };
        self.ignored_carrier(
            id,
            name,
            &format!("an empty text spells no {form} reference"),
        );
        "full"
    }

    /// A plain exact label needs no probe. A shortcut also needs a definition
    /// that C2-H-198 cannot omit for a heading lookup.
    fn plain_reference_form(&self, key: &str, form: &str, label: Label<'_>) -> bool {
        plain_key_label(label, key)
            && (form == "collapsed"
                || (form == "shortcut"
                    && !self.anchor_keys.contains(key)
                    && self.definitions.href(key).is_some()))
    }

    fn reference_fault(
        &self,
        id: Id,
        key: Option<&str>,
        collapsed: bool,
    ) -> Option<(&'static str, &'static str)> {
        match key {
            None => Some((
                if collapsed {
                    "data-carve-ref-collapsed"
                } else {
                    "data-carve-ref-shortcut"
                },
                "there is no reference key",
            )),
            Some(k) if k.is_empty() || fold_label(k) != k => {
                Some(("data-carve-ref", "the key is not folded"))
            }
            Some(_) if link_forms(&self.dom, id).len() > 1 => {
                Some(("data-carve-ref", "the link has one form"))
            }
            Some(k) if unspelled_label(&self.dom, id, k) => {
                Some(("data-carve-ref", UNSPELLABLE_KEY))
            }
            Some(k) => self
                .defines_nothing(id, k)
                .then_some(("data-carve-ref", "a definition needs a destination")),
        }
    }

    /// C2-B-083: the first element of a key gives its definition (C2-H-191), and no definition has an empty destination.
    fn defines_nothing(&self, id: Id, key: &str) -> bool {
        let name = if self.dom.is(id, "img") {
            "src"
        } else {
            "href"
        };
        let url = self.dom.attr(id, name);
        url.is_some_and(|url| url.trim_matches(URL_SPACE).is_empty())
            && self.definitions.href(key).is_none()
    }

    /// C2-H-192: a later element of a key resolves through the definition, so its own destination is not read.
    fn resolved_url(
        &self,
        reference: Option<&(String, &str)>,
        url: Option<String>,
    ) -> Option<String> {
        let defined = reference.and_then(|(key, _)| self.definitions.href(key));
        match (url, defined) {
            (Some(url), Some(href)) if url != href => Some(href.to_string()),
            (url, _) => url,
        }
    }

    /// C2-H-185: marks a reference whose key fits no definition label for `inline_bracket_keys`.
    fn mark_bracket_key(&mut self, m: &mut Map, key: &str, id: Id) {
        if undefinable_key(key) {
            m.insert(BRACKET_KEY.into(), id.into());
            self.bracket_keys += 1;
        }
    }

    /// C2-H-019, C2-H-191: the first reference of each key gives back its definition.
    fn define(&mut self, key: &str, href: Option<&str>, id: Id) {
        let Some(href) = href else { return };
        if self.definitions.href(key).is_some() {
            return;
        }
        if self.dom.is(id, "a") && href.starts_with('#') {
            self.anchor_keys.insert(key.to_string());
        }
        let mut m = node("link_reference_definition");
        m.insert("key".into(), key.into());
        m.insert("namespace".into(), "link".into());
        m.insert("href".into(), href.into());
        if let Some(t) = self.link_title(id) {
            m.insert("tooltip".into(), t.into());
        }
        self.with_definition_attrs(key, &mut m);
        self.definitions.push(key, Value::Object(m));
    }

    /// C2-M-050: the title of a link, an image or a code block, which stands on one line (C2-I-069).
    pub(super) fn link_title(&mut self, id: Id) -> Option<String> {
        let title = self.dom.attr(id, "title")?.to_string();
        Some(self.one_line(id, "title", title))
    }

    pub(super) fn safe_url(&mut self, id: Id, url: &str) -> Option<String> {
        if crate::html::url::allowed(url, &crate::options::UrlPolicy::default()) {
            return Some(spelled_url(url));
        }
        let tag = self.dom.tag_name(id);
        self.report(
            id,
            Code::DestinationDenied,
            format!("Denied URL scheme in {tag}"),
        );
        None
    }

    fn html_link(&mut self, id: Id, children: Vec<Value>) -> Vec<Value> {
        let href = self.dom.attr(id, "href").map(str::to_string);
        let url = href.as_deref().and_then(|h| self.safe_url(id, h));
        let reference = self.reference(id, Label::Inlines(&children));
        // C2-H-198: a heading id can hold whitespace, so `#ID` stays as written until the heading lookup.
        let anchor = href.filter(|h| reference.is_some() && h.starts_with('#'));
        // C2-M-051: a link that falls back to a span keeps its `title` as an attribute of the span.
        let span = url.is_none() && reference.is_none();
        let dropped: &[&str] = if span { &["href"] } else { &["href", "title"] };
        let mapped = self.attrs(id, dropped, false);
        let (own, given) =
            self.reference_attrs(id, reference.as_ref().map(|(k, _)| k.as_str()), mapped);
        let safe = anchor.or(url);
        if let Some((key, _)) = &reference {
            self.define(key, safe.as_deref(), id);
        }
        let safe = self.resolved_url(reference.as_ref(), safe);
        let plain_form = reference.as_ref().is_some_and(|(key, form)| {
            super::ref_attrs::own_free(&own)
                && self.plain_reference_form(key, form, Label::Inlines(&children))
        });
        let mut m = node("link");
        m.insert("children".into(), Value::Array(children));
        if let Some(s) = &safe {
            m.insert("href".into(), s.clone().into());
        }
        // C2-H-141: the title of a reference is that of its definition.
        if reference.is_none()
            && !span
            && let Some(t) = self.link_title(id)
        {
            m.insert("tooltip".into(), t.into());
        }
        if let Some((key, form)) = &reference {
            m.insert("key".into(), key.clone().into());
            m.insert("namespace".into(), "link".into());
            m.insert("refForm".into(), (*form).into());
            self.mark_bracket_key(&mut m, key, id);
            if self.edges == super::Edges::Html && *form != "full" && !plain_form {
                m.insert("__carrierId".into(), id.into());
                self.reference_forms += 1;
            }
        }
        own.apply(&mut m);
        super::ref_attrs::mark_given(&mut m, given);
        with_destination(Value::Object(m))
    }

    pub(crate) fn html_image(&mut self, id: Id) -> Vec<Value> {
        let src = self.dom.attr(id, "src").map(str::to_string);
        let present = src.is_some();
        let safe = src.and_then(|s| self.safe_url(id, &s));
        let long = self.dom.attr(id, "longdesc").map(str::to_string);
        let long_safe = long.and_then(|l| self.safe_url(id, &l));
        let alt = self.dom.attr(id, "alt").map(str::to_string);
        let reference = self.reference(id, Label::Text(alt.as_deref()));
        let mapped = self.image_attrs(id, &["src", "alt", "title", "longdesc"]);
        let (own, given) =
            self.reference_attrs(id, reference.as_ref().map(|(k, _)| k.as_str()), mapped);
        if let Some((key, _)) = &reference {
            self.define(key, safe.as_deref(), id);
        }
        let safe = self.resolved_url(reference.as_ref(), safe);
        let plain_form = reference.as_ref().is_some_and(|(key, form)| {
            super::ref_attrs::own_free(&own)
                && self.plain_reference_form(key, form, Label::Text(alt.as_deref()))
        });
        // C2-M-050: an absent `src` keeps the image; only a denied one falls back to its alt text (C2-M-051).
        if present && safe.is_none() && reference.is_none() {
            return self.denied_image(id, long_safe.is_some());
        }
        let mut m = node("image");
        if let Some(s) = &safe {
            m.insert("src".into(), s.clone().into());
        }
        self.image_alt(id, &mut m);
        self.spell_alt(id, &mut m);
        if reference.is_none()
            && let Some(t) = self.link_title(id)
        {
            m.insert("tooltip".into(), t.into());
        }
        if let Some((key, form)) = &reference {
            m.insert("key".into(), key.clone().into());
            m.insert("namespace".into(), "link".into());
            m.insert("refForm".into(), (*form).into());
            self.mark_bracket_key(&mut m, key, id);
            if self.edges == super::Edges::Html && *form != "full" && !plain_form {
                m.insert("__carrierId".into(), id.into());
                self.reference_forms += 1;
            }
        }
        if let Some(l) = long_safe {
            let link = obj! { "type" => "link", "href" => l.clone(), "children" => arr![text(&l)] };
            m.insert("longDescription".into(), arr![paragraph(vec![link])]);
        }
        own.apply(&mut m);
        super::ref_attrs::mark_given(&mut m, given);
        vec![Value::Object(m)]
    }

    /// C2-M-050: no `alt` attribute leaves the alt unknown; an empty one is decorative.
    fn image_alt(&self, id: Id, m: &mut Map) {
        match self.dom.attr(id, "alt") {
            Some("") => {
                m.insert("decorative".into(), true.into());
            }
            Some(alt) => {
                m.insert("alt".into(), alt.into());
            }
            None => {}
        }
    }

    /// The Djot HTML bridge carries an authored image alt separately from
    /// the rendered description, which occupies HTML's single alt field.
    fn image_attrs(&mut self, id: Id, omit: &[&str]) -> super::attrs::Mapped {
        let mut mapped = self.attrs(id, omit, false);
        if self.edges != super::Edges::Djot {
            return mapped;
        }
        if let Some(alt) = self.dom.attr(id, crate::jotdown::html::DJOT_ALT_CARRIER) {
            mapped
                .attrs
                .key_values
                .retain(|(key, _)| key != crate::jotdown::html::DJOT_ALT_CARRIER);
            mapped.attrs.key_values.push(("alt".into(), alt.into()));
        }
        mapped
    }

    /// C2-M-051: the span of a denied image keeps its `title` and an allowed `longdesc` as attributes.
    pub(super) fn denied_image(&mut self, id: Id, long_allowed: bool) -> Vec<Value> {
        let mut m = node("image");
        self.image_alt(id, &mut m);
        let dropped: &[&str] = if long_allowed {
            &["src", "alt"]
        } else {
            &["src", "alt", "longdesc"]
        };
        self.image_attrs(id, dropped).apply(&mut m);
        let mut fallback = with_destination(Value::Object(m));
        for child in &mut fallback {
            if ty(child) == "span"
                && let Some(kids) = child.get_mut("children").and_then(Value::as_array_mut)
            {
                let normalized = self.normalize_breaks(std::mem::take(kids), id);
                *kids = normalized;
                if let Some(m) = child.as_object_mut() {
                    self.source_ids = super::SourceTracking::Present;
                    m.insert(FALLBACK_SPAN.into(), true.into());
                }
            }
        }
        fallback
    }
}

/// C2-M-044: a carrier name read back as its revision key, unless that key is authored too.
fn revision_keys(mapped: &mut Mapped, names: &[(&str, &str)]) {
    let kv = &mut mapped.attrs.key_values;
    for &(from, to) in names {
        if kv.iter().any(|(k, _)| k == to) {
            continue;
        }
        if let Some(entry) = kv.iter_mut().find(|(k, _)| k == from) {
            entry.0 = to.to_string();
        }
    }
}

/// The role of a span in a ranged comment (C2-M-113).
#[derive(Clone, Copy)]
pub(crate) enum Ranged {
    Start {
        lost: bool,
    },
    /// A start without text, dropped with its end.
    Empty,
    End,
}

/// A `comment-start` not yet ended: its span, its comment id, and its place.
type OpenComment = (Id, Option<String>, usize);

enum Step {
    Enter(Id),
    /// An inline element, decided once its content is walked: its place, the
    /// inlines found before its content, and the nodes the reader reads for it.
    Exit(Id, usize, usize, Vec<Id>),
}

fn first_class(dom: &super::dom::Dom, id: Id) -> Option<String> {
    dom.is(id, "span")
        .then(|| dom.attr(id, "class"))
        .flatten()
        .and_then(|c| attrs::class_names(c).into_iter().next())
}

/// C2-M-113: pairs each `comment-start` span with the first later `comment-end`
/// span of the same `data-comment-id`, in document order. A range is lost when
/// a node the import keeps stands between the two.
pub(crate) fn ranged_comments(cx: &mut Cx) -> std::collections::HashMap<Id, Ranged> {
    let starts = (0..cx.dom.nodes.len())
        .any(|id| first_class(&cx.dom, id).as_deref() == Some("comment-start"));
    if !starts {
        return std::collections::HashMap::new();
    }
    // The range is measured in DOM order, but carriers take their ordinals in
    // reader order. First find the point-comment boundaries, so the reader
    // prepass discards their end spans and contents just as the real read does.
    // Then run the block reader on a copy: it visits a details summary before
    // its body and skips unread footnote items.
    let boundaries = walk_ranged(cx);
    let mut reader = cx.clone();
    reader.ranged = boundaries;
    reader.accepted_snippet_ids = Some(std::collections::HashSet::new());
    let top = reader.dom.children(reader.dom.root).to_vec();
    if let Some(&first) = top.first() {
        super::blocks::flow(
            &mut reader,
            &top,
            first,
            super::blocks::Reader::DocumentChild,
        );
    }
    cx.probe_accepted = reader.accepted_snippet_ids;
    walk_ranged(cx)
}

fn walk_ranged(cx: &mut Cx) -> std::collections::HashMap<Id, Ranged> {
    let mut walk = Walk::new(cx);
    let mut stack: Vec<Step> = cx
        .dom
        .children(cx.dom.root)
        .iter()
        .rev()
        .map(|&id| Step::Enter(id))
        .collect();
    while let Some(step) = stack.pop() {
        match step {
            Step::Enter(id) => walk.enter(cx, id, &mut stack),
            Step::Exit(id, place, before, read) => walk.settle(cx, id, place, before, &read),
        }
    }
    walk.finish(cx)
}

struct Walk {
    out: std::collections::HashMap<Id, Ranged>,
    open: Vec<OpenComment>,
    /// Each paired start with the places of its start and end.
    ranges: Vec<(Id, usize, usize)>,
    /// Whether each place, in document order, gives an inline.
    own: Vec<bool>,
    held: usize,
    probe: Probe,
}

impl Walk {
    fn new(cx: &mut Cx) -> Self {
        Self {
            out: std::collections::HashMap::new(),
            open: Vec::new(),
            ranges: Vec::new(),
            own: Vec::new(),
            held: 0,
            probe: Probe::new(cx),
        }
    }

    fn place(&mut self, gives: bool) {
        self.own.push(gives);
        self.held += usize::from(gives);
    }

    fn enter(&mut self, cx: &mut Cx, id: Id, stack: &mut Vec<Step>) {
        let place = self.own.len();
        let class = first_class(&cx.dom, id);
        if class.as_deref() == Some("comment-start") {
            return self.start(cx, id, place);
        }
        if class.as_deref() == Some("comment-end") && self.end(cx, id, place) {
            return;
        }
        if self.carrier(cx, id) {
            return;
        }
        let dom = &cx.dom;
        let descend = dom.is_element(id) && !opaque(dom, id);
        if descend && !attrs::is_block_element(dom, id) {
            // The walk goes where the reader goes: into the nodes it reads for the element.
            let read = Probe::reads(cx, id);
            self.own.push(false);
            stack.push(Step::Exit(id, place, self.held, read.clone()));
            stack.extend(read.into_iter().rev().map(Step::Enter));
            return;
        }
        // A `<pre>` is always a code block, read from its text (`html_pre`),
        // never from its children.
        let pre = dom.is(id, "pre");
        let descend = descend && !pre;
        let gives = pre || holds(dom, id, cx.raw_html);
        self.place(gives);
        if !gives && !descend {
            skip(cx, id);
        }
        if descend {
            stack.extend(cx.dom.children(id).iter().rev().map(|&c| Step::Enter(c)));
        }
    }

    fn start(&mut self, cx: &mut Cx, id: Id, place: usize) {
        let gives = !cx.dom.plain(id).is_empty();
        let kind = if gives {
            Ranged::Start { lost: false }
        } else {
            Ranged::Empty
        };
        self.out.insert(id, kind);
        self.open.push((
            id,
            cx.dom.attr(id, "data-comment-id").map(str::to_string),
            place,
        ));
        self.place(gives);
        if !gives {
            skip(cx, id);
        }
    }

    /// A snippet carrier is tried on entry, as the reader tries it before its
    /// content; an accepted one takes its ordinal and its content is never read.
    fn carrier(&mut self, cx: &mut Cx, id: Id) -> bool {
        if !cx.dom.has(id, "data-carve-snippet") {
            return false;
        }
        let block = attrs::is_block_element(&cx.dom, id);
        let used = if block {
            cx.block_snippet(id)
        } else {
            cx.inline_snippet(id)
        };
        if used.is_some() {
            self.place(!block);
        }
        used.is_some()
    }

    /// Ends the first open comment with the same optional id; the end span is dropped with its content.
    fn end(&mut self, cx: &mut Cx, id: Id, place: usize) -> bool {
        let key = cx.dom.attr(id, "data-comment-id");
        let Some(at) = self.open.iter().position(|o| o.1.as_deref() == key) else {
            return false;
        };
        let (start, _, from) = self.open.remove(at);
        self.ranges.push((start, from, place));
        self.out.insert(id, Ranged::End);
        self.place(false);
        skip(cx, id);
        true
    }

    fn settle(&mut self, cx: &mut Cx, id: Id, place: usize, before: usize, read: &[Id]) {
        let content = self.held > before;
        if Probe::keeps(cx, id, content, read) {
            if let Some(g) = self.own.get_mut(place) {
                *g = true;
            }
            self.held += 1;
        } else if !content {
            skip(cx, id);
        }
    }

    fn finish(mut self, cx: &mut Cx) -> std::collections::HashMap<Id, Ranged> {
        self.probe.restore(cx);
        let mut sums = Vec::with_capacity(self.own.len() + 1);
        let mut total = 0;
        sums.push(0);
        for &g in &self.own {
            total += usize::from(g);
            sums.push(total);
        }
        for (start, from, to) in self.ranges {
            let between = sums.get(to).zip(sums.get(from + 1));
            if let (Some(Ranged::Start { lost }), Some((end, after))) =
                (self.out.get_mut(&start), between)
            {
                *lost = end > after;
            }
        }
        self.out
    }
}

/// Leaves `id` out of later probes: it gives nothing.
fn skip(cx: &mut Cx, id: Id) {
    if let Some(s) = cx.probe_skip.as_mut() {
        s.insert(id);
    }
}

/// The importer state the probe reads change. It is kept across the walk, which
/// reads in document order as the import does, and taken back at its end.
struct Probe {
    diagnostics: usize,
    definitions: usize,
    footnotes: usize,
    anchor_keys: std::collections::HashSet<String>,
    joined_values: std::collections::HashSet<(Id, String)>,
    snippet_ordinals: std::collections::HashSet<String>,
    bare_items: std::collections::HashSet<Id>,
    copy_budget: CopyBudget,
    ref_attrs: super::ref_attrs::RefAttrsMark,
}

impl Probe {
    fn new(cx: &mut Cx) -> Self {
        cx.probe_skip = Some(std::collections::HashSet::new());
        Self {
            diagnostics: cx.diagnostics.len(),
            definitions: cx.definitions.len(),
            footnotes: cx.footnotes.len(),
            anchor_keys: cx.anchor_keys.clone(),
            joined_values: cx.joined_values.clone(),
            snippet_ordinals: cx.snippet_ordinals.clone(),
            bare_items: cx.bare_items.clone(),
            copy_budget: cx.copy_budget,
            ref_attrs: cx.ref_attrs.mark(),
        }
    }

    /// The nodes the reader asks for when it reads the element, each read as nothing.
    fn reads(cx: &mut Cx, id: Id) -> Vec<Id> {
        cx.probe_reads = Some((id, Vec::new()));
        cx.inline(id);
        let mut read = cx.probe_reads.take().map(|r| r.1).unwrap_or_default();
        let mut seen = std::collections::HashSet::new();
        read.retain(|&n| seen.insert(n));
        read
    }

    /// C2-M-069: whether the reader keeps a node for the inline element. When
    /// its content gave an inline, it is read without that content.
    fn keeps(cx: &mut Cx, id: Id, content: bool, read: &[Id]) -> bool {
        let hidden: Vec<Id> = if content {
            let skipped = cx.probe_skip.as_ref();
            read.iter()
                .copied()
                .filter(|c| !skipped.is_some_and(|s| s.contains(c)))
                .collect()
        } else {
            Vec::new()
        };
        for &c in &hidden {
            skip(cx, c);
        }
        let kept = !cx.inline(id).is_empty();
        if let Some(s) = cx.probe_skip.as_mut() {
            for c in &hidden {
                s.remove(c);
            }
        }
        kept
    }

    fn restore(self, cx: &mut Cx) {
        cx.probe_skip = None;
        cx.probe_accepted = None;
        cx.diagnostics.truncate(self.diagnostics);
        cx.definitions.truncate(self.definitions);
        cx.footnotes.truncate(self.footnotes);
        cx.anchor_keys = self.anchor_keys;
        cx.joined_values = self.joined_values;
        cx.snippet_ordinals = self.snippet_ordinals;
        cx.bare_items = self.bare_items;
        cx.copy_budget = self.copy_budget;
        cx.ref_attrs.restore(self.ref_attrs);
    }
}

/// An element whose content gives no inline of its own: it is dropped or kept whole as raw.
fn opaque(dom: &super::dom::Dom, id: Id) -> bool {
    matches!(attrs::treatment(dom, id), Treatment::Drop | Treatment::Raw)
        || attrs::is_raw_span(dom, id)
        || dom.is(id, "input")
}

/// Whether a node other than an inline element gives an inline by itself.
fn holds(dom: &super::dom::Dom, id: Id, raw_html: bool) -> bool {
    if dom.is_text(id) {
        return !dom.text(id).is_empty();
    }
    if dom.is_comment(id) {
        return raw_html;
    }
    if !dom.is_element(id) || attrs::treatment(dom, id) == Treatment::Drop {
        return false;
    }
    if opaque(dom, id) {
        return raw_html;
    }
    if !dom.children(id).is_empty() {
        return false;
    }
    let container =
        dom.is(id, "span") || dom.is(id, "a") || dom.tag(id).and_then(format_kind).is_some();
    !dom.attrs(id).is_empty() || !container
}

const NEEDS_CONTENT: &[&str] = &[
    "code",
    "math",
    "raw_inline",
    "critic_comment",
    "emphasis",
    "strong",
    "strike",
    "delete",
    "insert",
    "highlight",
    "underline",
    "subscript",
    "superscript",
    "span",
];

pub(super) fn format_kind(tag: &str) -> Option<&'static str> {
    Some(match tag {
        "em" | "i" => "emphasis",
        "strong" | "b" => "strong",
        "s" | "strike" => "strike",
        "del" => "delete",
        "ins" => "insert",
        "mark" => "highlight",
        "u" => "underline",
        "sub" => "subscript",
        "sup" => "superscript",
        _ => return None,
    })
}

/// An authored span keeps its edge whitespace (carve#7454): the trim only passes through it to reach the
/// span a denied image falls back to.
fn keeps_edges(span: &Value) -> bool {
    span.get(FALLBACK_SPAN).is_none()
}

fn trim_leading(children: &mut Vec<Value>, edge_space: fn(char) -> bool, keep: bool) -> bool {
    let mut trimmed = false;
    while let Some(first) = children.first_mut() {
        if ty(first) == "span" {
            let keep = keeps_edges(first);
            let inner =
                span_kids_mut(first).is_some_and(|kids| trim_leading(kids, edge_space, keep));
            return inner || trimmed;
        }
        if keep {
            break;
        }
        match ty(first) {
            "soft_break" => {
                children.remove(0);
            }
            "text" => {
                let value = str_of(first);
                let stripped = value.trim_start_matches(edge_space);
                if stripped == value {
                    break;
                }
                if stripped.is_empty() {
                    children.remove(0);
                } else {
                    let s = stripped.to_string();
                    set_str(first, s);
                }
            }
            _ => break,
        }
        trimmed = true;
    }
    trimmed
}

fn trim_trailing(
    children: &mut Vec<Value>,
    edge_space: fn(char) -> bool,
    dropped: &mut Vec<Value>,
    keep: bool,
) -> bool {
    let mut trimmed = false;
    while let Some(last) = children.last_mut() {
        if ty(last) == "span" {
            let keep = keeps_edges(last);
            let inner = span_kids_mut(last)
                .is_some_and(|kids| trim_trailing(kids, edge_space, dropped, keep));
            return inner || trimmed;
        }
        if keep {
            break;
        }
        match ty(last) {
            "soft_break" | "hard_break" => {
                dropped.extend(children.pop());
            }
            "text" => {
                let value = str_of(last);
                let stripped = value.trim_end_matches(edge_space);
                if stripped == value {
                    break;
                }
                if stripped.is_empty() {
                    children.pop();
                } else {
                    let s = stripped.to_string();
                    set_str(last, s);
                }
            }
            _ => break,
        }
        trimmed = true;
    }
    trimmed
}

/// The internal key of an attributed hard break naming its `<br>`, removed before the tree leaves the importer.
pub(crate) const BREAK_SOURCE: &str = "\u{0}br";
const SOURCE_LEADING: &str = "\u{0}source-leading";
/// Marks the span a denied image falls back to, whose alt edges are trimmed.
const FALLBACK_SPAN: &str = "\u{0}fallback-span";
const SOURCE_TRAILING: &str = "\u{0}source-trailing";

fn source_id(node: &Value, key: &str) -> Option<Id> {
    node.get(key)
        .and_then(Value::as_u64)
        .and_then(|id| usize::try_from(id).ok())
}

/// The attribute names C2-M-052 kept on a hard break, in the order carve-js reports them.
fn break_attribute_names(node: &Value) -> Vec<String> {
    if ty(node) != "hard_break" {
        return Vec::new();
    }
    let mut names = Vec::new();
    for field in ["lang", "dir"] {
        if node.get(field).is_some() {
            names.push(field.to_string());
        }
    }
    let Some(attrs) = node.get("attrs") else {
        return names;
    };
    if attrs.get("id").is_some() {
        names.push("id".into());
    }
    if attrs.get("classes").is_some() {
        names.push("class".into());
    }
    for pair in attrs
        .get("keyValues")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if let Some(key) = pair.get(0).and_then(Value::as_str) {
            names.push(key.to_string());
        }
    }
    names
}

/// carve#7347: the index of a text or soft break's HTML nodes in `Cx::text_sources`.
/// It sorts after every schema key, so tagging a node appends to its entries.
pub(crate) const TEXT_SOURCE: &str = "\u{7f}src";

/// Removes [`TEXT_SOURCE`] from every node below `nodes`.
pub(crate) fn strip_text_sources(nodes: &mut [Value]) {
    let mut pending: Vec<&mut Value> = nodes.iter_mut().collect();
    while let Some(v) = pending.pop() {
        match v {
            Value::Array(items) => pending.extend(items.iter_mut()),
            Value::Object(m) => {
                m.remove_last(TEXT_SOURCE);
                pending.extend(
                    m.values_mut()
                        .filter(|v| matches!(v, Value::Array(_) | Value::Object(_))),
                );
            }
            _ => {}
        }
    }
}

/// Removes private source identities before the tree leaves the importer.
pub(crate) fn strip_sources(nodes: &mut [Value]) {
    let mut pending: Vec<&mut Value> = nodes.iter_mut().collect();
    while let Some(v) = pending.pop() {
        match v {
            Value::Array(items) => pending.extend(items.iter_mut()),
            Value::Object(m) => {
                m.remove(BREAK_SOURCE);
                m.remove(SOURCE_LEADING);
                m.remove(SOURCE_TRAILING);
                m.remove(FALLBACK_SPAN);
                pending.extend(m.values_mut());
            }
            _ => {}
        }
    }
}

pub(crate) fn footnote_key(fragment: &str) -> String {
    let hash = fragment.strip_prefix('#').unwrap_or(fragment);
    for prefix in ["user-content-fn-", "fn-", "fn"] {
        if let Some(rest) = hash.strip_prefix(prefix) {
            return rest.to_string();
        }
    }
    hash.to_string()
}

/// C2-H-186: why the `data-carve-footnote-label` of a reference is not read.
fn label_fault(
    dom: &super::dom::Dom,
    id: Id,
    label: &str,
    note: Option<&notes::Note>,
) -> Option<&'static str> {
    if label.is_empty() || fold_label(label) != label {
        return Some("the key is not folded");
    }
    if dom.has(id, "data-carve-xref") {
        return Some("the reference is also a cross-reference");
    }
    note.filter(|n| n.label.as_deref() != Some(label))
        .map(|_| "it does not name the note it links to")
}

/// C2-H-088, C2-H-202: the id a render gives the Nth reference to note K.
fn is_generated_ref_id(id: Option<&str>, href: &str, shown: &str) -> bool {
    let Some(id) = id else { return true };
    let Some(number) = href.strip_prefix("#fn") else {
        return true;
    };
    [format!("fnref{number}"), format!("fnref{shown}")]
        .iter()
        .any(|stem| id == stem || suffixed(id, stem))
}

fn suffixed(id: &str, stem: &str) -> bool {
    let Some(rest) = id.strip_prefix(stem).and_then(|r| r.strip_prefix('-')) else {
        return false;
    };
    rest.split('-').all(|part| {
        !part.is_empty()
            && (part == "0" || !part.starts_with('0'))
            && part.bytes().all(|b| b.is_ascii_digit())
            && part.parse::<u64>().is_ok_and(|n| n > 1)
    })
}

const LINK_FORMS: &[&str] = &["data-carve-ref", "data-carve-autolink", "data-carve-xref"];

/// C2-H-185: a reference, an autolink and a cross-reference exclude each other.
pub(crate) fn link_forms(dom: &super::dom::Dom, id: Id) -> Vec<&'static str> {
    LINK_FORMS
        .iter()
        .copied()
        .filter(|n| dom.has(id, n))
        .collect()
}

/// C2-I-067: the whitespace that no destination holds.
const URL_SPACE: [char; 4] = ['\t', '\n', '\r', ' '];

/// C2-M-050: whitespace is removed at the edges of a destination and percent-encoded elsewhere.
pub(super) fn spelled_url(url: &str) -> String {
    let url = url.trim_matches(URL_SPACE);
    if !url.contains(URL_SPACE) {
        return url.to_string();
    }
    let mut out = String::with_capacity(url.len() + 8);
    for c in url.chars() {
        match c {
            '\t' => out.push_str("%09"),
            '\n' => out.push_str("%0A"),
            '\r' => out.push_str("%0D"),
            ' ' => out.push_str("%20"),
            _ => out.push(c),
        }
    }
    out
}

/// A link with no destination and no key becomes its text; an image its alt.
pub(super) fn with_destination(v: Value) -> Vec<Value> {
    let kind = ty(&v);
    // The span keeps the attributes, the language and the direction of the node it stands for.
    let span = |children: Vec<Value>| {
        let carried: Vec<(&str, &Value)> = ["attrs", "lang", "dir"]
            .into_iter()
            .filter_map(|k| v.get(k).map(|x| (k, x)))
            .collect();
        if carried.is_empty() {
            return children;
        }
        let mut m = node("span");
        m.insert("children".into(), Value::Array(children));
        for (k, x) in carried {
            m.insert(k.into(), x.clone());
        }
        vec![Value::Object(m)]
    };
    if kind == "link" && v.get("href").is_none() && v.get("key").is_none() {
        return span(
            v.get("children")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default(),
        );
    }
    if kind != "image" || v.get("src").is_some() || v.get("key").is_some() {
        return vec![v];
    }
    let alt = v.get("alt").and_then(Value::as_str).unwrap_or("");
    span(if alt.is_empty() {
        Vec::new()
    } else {
        soft_text(alt)
    })
}
