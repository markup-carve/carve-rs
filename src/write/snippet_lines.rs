//! C2-W-159: a snippet value is one line. The writer writes a copy of a supplied tree with a space in
//! place of each line break of a value, so its readback compares what was written. Each break is
//! reported at its own path (C2-W-124).

use super::TEXT_AT;
use super::flatten::is_blank;
use super::hidden_losses::is_written_slot;
use super::inline::empty_wrapper;
use super::located::{in_document_order, loss_entry};
use super::node::{self, children, kind, slot_paths};
use super::spans::Marked;
use crate::api::{ByteRange, Entry};
use crate::ast::NodeKind;
use crate::shared_value::Value;
use crate::view::V;
use std::collections::{HashMap, HashSet};

/// A line break that a value holds and the copy does not.
struct Replaced {
    code: &'static str,
    message: String,
    /// The offset of the first line feed of a text, whose value is the lost field.
    line_feed: Option<usize>,
    /// The extension whose fallback holds it, which is written only where its source is lost.
    holder: Option<String>,
}

/// The copy of a tree with every snippet value on one line.
pub(super) struct SnippetLines {
    pub(super) doc: Marked,
    replaced: HashMap<String, Replaced>,
}

impl Replaced {
    /// The field with the offset of the first line feed of the text, which names the text of a joined one.
    fn field(&self, text_at: bool) -> String {
        match self.line_feed {
            Some(at) if text_at => format!("/value{TEXT_AT}{at}"),
            Some(_) => "/value".to_string(),
            None => String::new(),
        }
    }
}

/// The replaced breaks by their paths.
#[derive(Default)]
struct Replacements(HashMap<String, Replaced>);

impl Replacements {
    /// Puts a space in place of each line break of `list`, in any slot that is written, except at `kept`.
    fn replace(&mut self, list: &mut [Value], at: &str, holder: Option<&str>, kept: Option<usize>) {
        for (index, node) in list.iter_mut().enumerate() {
            let path = format!("{at}/{index}");
            match ty(node) {
                NodeKind::SoftBreak | NodeKind::HardBreak if kept == Some(index) => {}
                NodeKind::SoftBreak | NodeKind::HardBreak => {
                    let name = node.get("type").and_then(Value::as_str).unwrap_or("");
                    let message = format!("Carve source cannot spell a {name} node here");
                    self.lose(path, "structure-unspellable", message, None, holder);
                    *node = Value::Object(
                        [("type", "text".into()), ("value", " ".into())]
                            .into_iter()
                            .collect(),
                    );
                }
                NodeKind::Text => {
                    if let Some(Value::String(value)) = node.get_mut("value")
                        && let Some(at) = value.find('\n')
                    {
                        *value = value.replace('\n', " ").into();
                        let message = "Carve source cannot spell field value of a text node here";
                        self.lose(path, "field-unspellable", message.into(), Some(at), holder);
                    }
                }
                _ => self.replace_below(node, &path, holder),
            }
        }
    }

    fn lose(
        &mut self,
        path: String,
        code: &'static str,
        message: String,
        line_feed: Option<usize>,
        holder: Option<&str>,
    ) {
        let holder = holder.map(str::to_string);
        let replaced = Replaced {
            code,
            message,
            line_feed,
            holder,
        };
        self.0.insert(path, replaced);
    }

    fn replace_below(&mut self, node: &mut Value, path: &str, holder: Option<&str>) {
        let is_qualified = is_qualified_extension(node);
        let holder = if is_qualified { Some(path) } else { holder };
        for slot in slot_paths(ty(node)) {
            let name = slot.join("/");
            if is_written_slot(V::Imp(node), &name) && (!is_qualified || name == "fallback") {
                self.replace_slot(node, slot, path, holder);
            }
        }
    }

    fn replace_slot(&mut self, value: &mut Value, slot: &[String], at: &str, holder: Option<&str>) {
        let Some((first, rest)) = slot.split_first() else {
            if let Some(list) = value.as_array_mut() {
                self.replace(list, at, holder, None);
            }
            return;
        };
        if first != "*" {
            if let Some(inner) = value.get_mut(first.as_str()) {
                self.replace_slot(inner, rest, &format!("{at}/{first}"), holder);
            }
            return;
        }
        for (index, inner) in value.as_array_mut().into_iter().flatten().enumerate() {
            self.replace_slot(inner, rest, &format!("{at}/{index}"), holder);
        }
    }
}

impl SnippetLines {
    /// The copy of `doc`, or `None` where every value is one line already.
    pub(super) fn of(doc: V<'_>) -> Option<Self> {
        let is_broken = |node| kind(node) == NodeKind::SnippetDefinition && holds_break(node);
        if !children(doc).iter().any(is_broken) {
            return None;
        }
        let mut copy = doc.to_value();
        let mut replaced = Replacements::default();
        for (at, node) in children(doc).iter().enumerate() {
            let path = format!("/children/{at}");
            if is_broken(node)
                && let Some(target) = copy.pointer_mut(&path)
            {
                let mut definition: Value = std::mem::take(target).into();
                if let Some(Value::Array(list)) = definition.get_mut("children") {
                    let kept = end_break(list);
                    replaced.replace(list, &(path + "/children"), None, kept);
                }
                *target = definition.into_json();
            }
        }
        (!replaced.0.is_empty()).then_some(Self {
            doc: Marked::Json(copy),
            replaced: replaced.0,
        })
    }

    /// The losses of the written copy with those of the breaks, in the order of the supplied tree `doc`.
    pub(super) fn with_losses(
        &self,
        doc: V<'_>,
        mut entries: Vec<Entry>,
        text_at: bool,
    ) -> Vec<Entry> {
        let lost: HashSet<String> = entries
            .iter()
            .filter(|entry| entry.code == "structure-unspellable")
            .filter_map(|entry| entry.path.clone())
            .collect();
        entries.retain(|entry| {
            let path = entry.path.as_deref().unwrap_or("");
            let path = path.split_once(TEXT_AT).map_or(path, |(path, _)| path);
            let node = path.strip_suffix("/value").unwrap_or(path);
            !self.replaced.contains_key(node)
        });
        for (path, replaced) in &self.replaced {
            if replaced
                .holder
                .as_ref()
                .is_none_or(|holder| lost.contains(holder))
            {
                let range = node::pointer(doc, path).and_then(node::span).map(
                    |(start_offset, end_offset)| ByteRange {
                        start_offset,
                        end_offset,
                    },
                );
                let path = path.clone() + &replaced.field(text_at);
                entries.push(loss_entry(
                    replaced.code,
                    replaced.message.clone(),
                    path,
                    range,
                ));
            }
        }
        in_document_order(doc, entries)
    }
}

/// Whether `node` is a snippet definition whose value writes nothing.
pub(super) fn is_unwritten(node: V<'_>) -> bool {
    kind(node) == NodeKind::SnippetDefinition && children(node).iter().all(writes_nothing)
}

/// Whether `node` writes nothing but a blank, small caps and a fallback by their content (C2-A-175).
fn writes_nothing(node: V<'_>) -> bool {
    match kind(node) {
        NodeKind::SmallCaps => children(node).iter().all(writes_nothing),
        NodeKind::InlineExtension if node.get("source").is_none() => {
            let fallback = node.get("fallback").and_then(V::as_array);
            fallback.is_some_and(|content| content.iter().all(writes_nothing))
        }
        _ => is_blank(node) || empty_wrapper(node),
    }
}

fn ty(node: &Value) -> NodeKind {
    kind(V::Imp(node))
}

fn is_qualified_extension(node: &Value) -> bool {
    let name = node.get("name").and_then(Value::as_str);
    ty(node) == NodeKind::InlineExtension && name.is_some_and(|name| name.contains('.'))
}

/// The place of the hard break that ends a value, which is a backslash there. An empty text behind it writes nothing.
/// A line comment would take the backslash as its content.
fn end_break(list: &[Value]) -> Option<usize> {
    let is_line_comment = |node: &Value| {
        ty(node) == NodeKind::Comment && node.get("form").and_then(Value::as_str) == Some("line")
    };
    if list.iter().any(is_line_comment) {
        return None;
    }
    let is_empty = |node: &Value| node.get("value").and_then(Value::as_str) == Some("");
    let last = list
        .iter()
        .rposition(|node| ty(node) != NodeKind::Text || !is_empty(node))?;
    (list.get(last).map(ty) == Some(NodeKind::HardBreak)).then_some(last)
}

/// Whether a slot below `node` holds a line break.
fn holds_break(node: V<'_>) -> bool {
    let mut found = false;
    node::for_each_slot(node, false, &mut |list, _, _| {
        found = found || list.iter().any(is_or_holds_break);
    });
    found
}

fn is_or_holds_break(node: V<'_>) -> bool {
    match kind(node) {
        NodeKind::SoftBreak | NodeKind::HardBreak => true,
        NodeKind::Text => node::text(node).contains('\n'),
        _ => holds_break(node),
    }
}
