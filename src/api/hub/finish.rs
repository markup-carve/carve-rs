//! The last pass of an import: notes, abbreviations and flow contexts.

use super::dialect::Reading;
use super::{
    ImportFormat, Sink, abbreviations, admonition_carriers, attach_list_comments,
    definition_carriers, dialect, djot_heading_refs, djot_space, fill_empty_items, math_code,
    note_keys, restore, restore_djot_notes, to_html,
};
use crate::import::value::{Value, arr, obj};

/// The finished GFM tree of the unused-note document; its own notes are all called, the
/// first `notes` of them by its first line. The losses in those go to `losses`.
pub(in crate::api) fn import_notes(
    synthetic: &str,
    notes: usize,
    reading: Reading,
    losses: &mut Vec<super::super::Entry>,
) -> Option<Value> {
    let mut sink = Sink::with_math(reading.math);
    sink.dialect = reading.dialect;
    let html = to_html(synthetic, ImportFormat::Gfm, &mut sink).ok()?;
    let mut parsed = crate::import::parse_html(&html).ok()?;
    if sink.dialect.attributes {
        dialect::attach::attach(parsed.dom_mut(), &mut sink.attribute_cache);
    }
    let imported = crate::import::build(
        &html,
        parsed,
        true,
        crate::api::ImportAdapter::Generic,
        false,
        crate::import::Edges::Markdown,
        crate::import::BuildOptions {
            labels: None,
            alignment_classes: None,
            from: ImportFormat::Gfm,
        },
    )
    .ok()?;
    let mut items = html.match_indices("<li id=\"fn-").map(|(at, _)| at);
    let start = items.next().unwrap_or(html.len());
    let end = items.nth(notes.saturating_sub(1)).unwrap_or(html.len());
    losses.extend(imported.diagnostics.into_iter().filter(|entry| {
        entry
            .range
            .as_ref()
            .is_some_and(|range| (start..end).contains(&range.start_offset))
    }));
    sink.references.notes.clear();
    Some(finish(imported.tree, &sink, losses))
}

/// The tree of the HTML importer with the frontmatter in front and each raw
/// placeholder swapped back for the block it stands for. The losses in the notes it
/// restores go to `losses`.
pub(crate) fn finish(mut tree: Value, sink: &Sink, losses: &mut Vec<super::super::Entry>) -> Value {
    let mut note_scopes = Vec::new();
    if let Some(children) = tree.get_mut("children").and_then(Value::as_array_mut) {
        if !sink.raw.is_empty() {
            restore(children, sink);
        }
        if sink.dialect.carries() {
            dialect::attach::restore_tree(children);
        }
        if !sink.carrier_admonitions.is_empty() {
            admonition_carriers::restore_fields(children, sink);
        }
        if !sink.carrier_list_attrs.is_empty() {
            definition_carriers::restore_attrs(children, sink);
        }
        if sink.gfm {
            attach_list_comments(children);
        }
        super::super::gfm::restore(children, &sink.references, sink.reading(), losses);
        // An abbreviation can take these nodes into its expansion text.
        if sink.has_code {
            math_code::separate(children);
        }
        abbreviations::restore(children, &sink.abbreviations, &sink.references);
        fill_empty_items(children);
        if let Some(mark) = &sink.djot_break {
            drop_break_marks(children, mark);
        }
        if sink.is_djot {
            note_scopes = restore_djot_notes(children, sink);
        } else if sink.gfm {
            // The evidence restores a note after the HTML import filled the empty ones (carve-rs#5341).
            crate::import::fill_empty_notes(children);
        }
        if let Some(marker) = &sink.djot_space {
            djot_space::restore(children, marker, true);
        }
        if let Some((format, value)) = &sink.frontmatter {
            children.insert(
                0,
                obj! {"type" => "frontmatter", "format" => format, "value" => value},
            );
        }
    }
    finish_note_keys(&mut tree, sink, &note_scopes);
    if let Some(refs) = &sink.djot_heading_refs {
        djot_heading_refs::restore(&mut tree, refs);
    }
    tree
}

fn finish_note_keys(tree: &mut Value, sink: &Sink, note_scopes: &[Option<String>]) {
    if let Some(notes) = &sink.djot_note_attrs {
        notes.restore(tree, note_scopes, &sink.djot_numbers);
    }
    if let Some(children) = tree.get_mut("children").and_then(Value::as_array_mut) {
        sink.cell_notes.restore(children);
        note_keys::respell(children);
    }
}

/// A GFM abbreviation definition changes the reading of plain text in its
/// imported Carve source. Use the parser's whole-word matcher before writing.
pub(crate) fn resolve_abbreviations(tree: &mut Value) {
    let Some(children) = tree.get_mut("children").and_then(Value::as_array_mut) else {
        return;
    };
    let mut definitions = std::collections::BTreeMap::new();
    for child in children.iter() {
        if child.get("type").and_then(Value::as_str) == Some("abbreviation_def")
            && let (Some(key), Some(expansion)) = (
                child.get("key").and_then(Value::as_str),
                child.get("expansion").and_then(Value::as_str),
            )
        {
            definitions
                .entry(key.to_string())
                .or_insert_with(|| expansion.to_string());
        }
    }
    if definitions.is_empty() {
        return;
    }
    let definitions: Vec<(String, String)> = definitions.into_iter().collect();
    resolve_abbreviation_children(children, &definitions, None, None, false);
}

pub(super) fn resolve_abbreviation_children(
    nodes: &mut Vec<Value>,
    definitions: &[(String, String)],
    before: Option<char>,
    after: Option<char>,
    inline_flow: bool,
) {
    let (befores, afters) = flow_contexts(nodes, before, after, inline_flow);
    let mut output = Vec::with_capacity(nodes.len());
    for (index, mut node) in nodes.drain(..).enumerate() {
        let before = befores.get(index).copied().flatten();
        let after = afters.get(index).copied().flatten();
        if node.get("type").and_then(Value::as_str) == Some("text") {
            let text = node.get("value").and_then(Value::as_str).unwrap_or("");
            let hits = crate::inline::abbreviation_hits(text, before, after, definitions);
            if hits.is_empty() {
                output.push(node);
                continue;
            }
            let mut from = 0;
            for (start, end, term_index) in hits {
                if start > from {
                    output.push(
                        obj! {"type" => "text", "value" => text.get(from..start).unwrap_or("")},
                    );
                }
                let Some((key, expansion)) = definitions.get(term_index) else {
                    continue;
                };
                output.push(obj! {"type" => "abbreviation", "key" => key, "expansion" => expansion, "namespace" => "abbr"});
                from = end;
            }
            if from < text.len() {
                output.push(obj! {"type" => "text", "value" => text.get(from..).unwrap_or("")});
            }
        } else {
            if node.get("type").and_then(Value::as_str) == Some("abbreviation")
                && (before.is_some_and(crate::chars::is_word)
                    || after.is_some_and(crate::chars::is_word))
            {
                unspellable_abbreviation_as_span(&mut node);
            }
            let inline = inline_container(node.get("type").and_then(Value::as_str).unwrap_or(""));
            if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
                resolve_abbreviation_children(children, definitions, before, after, inline);
            }
            output.push(node);
        }
    }
    *nodes = output;
}

pub(super) fn unspellable_abbreviation_as_span(node: &mut Value) {
    let Some(m) = node.as_object_mut() else {
        return;
    };
    let (Some(key), Some(expansion)) = (
        m.get("key").and_then(Value::as_str).map(str::to_string),
        m.get("expansion")
            .and_then(Value::as_str)
            .map(str::to_string),
    ) else {
        return;
    };
    m.insert("type".into(), "span".into());
    m.remove("key");
    m.remove("expansion");
    m.remove("namespace");
    m.insert(
        "children".into(),
        arr![obj! {"type" => "text", "value" => key}],
    );
    let attrs = m
        .entry_or_insert_with("attrs".into(), || {
            Value::Object(crate::import::value::Map::new())
        })
        .and_then(Value::as_object_mut);
    if let Some(attrs) = attrs {
        let key_values = attrs
            .entry_or_insert_with("keyValues".into(), || arr![])
            .and_then(Value::as_array_mut);
        if let Some(key_values) = key_values {
            key_values.insert(0, arr!["abbr", expansion]);
        }
    }
}

pub(super) fn inline_container(kind: &str) -> bool {
    matches!(
        kind,
        "paragraph"
            | "cell_paragraph"
            | "heading"
            | "caption"
            | "definition_term"
            | "line_block_line"
    ) || crate::reader::is_inline_container(kind)
}

pub(super) fn flow_contexts(
    nodes: &[Value],
    before: Option<char>,
    after: Option<char>,
    inline: bool,
) -> (Vec<Option<char>>, Vec<Option<char>>) {
    let mut befores = vec![None; nodes.len()];
    let mut afters = vec![None; nodes.len()];
    if !inline {
        return (befores, afters);
    }
    let mut prev = before;
    for (slot, node) in befores.iter_mut().zip(nodes) {
        *slot = prev;
        prev = last_flow_char(node).or(prev);
    }
    let mut next = after;
    for (slot, node) in afters.iter_mut().rev().zip(nodes.iter().rev()) {
        *slot = next;
        next = first_flow_char(node).or(next);
    }
    (befores, afters)
}

pub(super) fn first_flow_char(node: &Value) -> Option<char> {
    match node.get("type")?.as_str()? {
        "text" => node.get("value")?.as_str()?.chars().next(),
        "abbreviation" => node.get("key")?.as_str()?.chars().next(),
        "code" | "image" | "math" | "raw_inline" | "literal_inline" | "symbol" | "mention"
        | "tag" | "autolink" | "xref" | "footnote_ref" | "snippet_use" | "non_breaking_space"
        | "smart_punctuation" | "comment" | "soft_break" | "hard_break" => Some(' '),
        _ => node
            .get("children")?
            .as_array()?
            .iter()
            .find_map(first_flow_char),
    }
}

pub(super) fn last_flow_char(node: &Value) -> Option<char> {
    match node.get("type")?.as_str()? {
        "text" => node.get("value")?.as_str()?.chars().next_back(),
        "abbreviation" => node.get("key")?.as_str()?.chars().next_back(),
        "code" | "image" | "math" | "raw_inline" | "literal_inline" | "symbol" | "mention"
        | "tag" | "autolink" | "xref" | "footnote_ref" | "snippet_use" | "non_breaking_space"
        | "smart_punctuation" | "comment" | "soft_break" | "hard_break" => Some(' '),
        _ => node
            .get("children")?
            .as_array()?
            .iter()
            .rev()
            .find_map(last_flow_char),
    }
}

pub(super) fn drop_break_marks(nodes: &mut [Value], mark: &str) {
    for node in nodes {
        if matches!(
            node.get("type").and_then(Value::as_str),
            Some("paragraph" | "heading")
        ) {
            drop_last_break_mark(node, mark);
        } else if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
            drop_break_marks(children, mark);
        }
    }
}

pub(super) fn drop_last_break_mark(block: &mut Value, mark: &str) {
    let mut children = block.get_mut("children").and_then(Value::as_array_mut);
    while let Some(nodes) = children {
        let len = nodes.len();
        let marked = len > 1
            && nodes.last().is_some_and(|last| {
                last.get("type").and_then(Value::as_str) == Some("raw_inline")
                    && last.get("value").and_then(Value::as_str) == Some(mark)
            })
            && nodes
                .get(len - 2)
                .and_then(|node| node.get("type"))
                .and_then(Value::as_str)
                == Some("hard_break");
        if marked {
            nodes.pop();
            return;
        }
        children = nodes
            .last_mut()
            .and_then(|last| last.get_mut("children"))
            .and_then(Value::as_array_mut);
    }
}
