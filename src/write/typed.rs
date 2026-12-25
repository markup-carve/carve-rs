//! The typed owned-tree writer path and shared refusal diagnostics.

use super::{
    Entry, HashSet, JsonFacts, Pool, Settings, V, flatten, in_document_order, loss_entry, node,
    write_trimmed,
};
use crate::ast::NodeKind;
use crate::write::line_block_comments::LineBlockComments;
use crate::write::node::kind;
use crate::write::unhosted_fields::Unhosted;

#[path = "owned_normalize.rs"]
mod owned_normalize;
pub(crate) use owned_normalize::{
    for_each_owned_node, for_each_owned_node_mut, strip_line_comments,
};

/// Paths in the tree actually offered to the source writer after owned normalization.
#[derive(Default)]
pub(crate) struct NormalizedPaths {
    /// The comments that left the tree before the normalization.
    lines: Option<LineBlockComments>,
    state: Option<NormalizedPathState>,
}

struct NormalizedPathState {
    coalesced: super::Coalesced,
    trimmed: Option<super::trim::PathMap>,
}

impl NormalizedPaths {
    pub(crate) fn of_tree(tree: &crate::api::Tree, normalizes: bool) -> Self {
        if !normalizes {
            return Self::default();
        }
        let arena = crate::Arena::new();
        let document = tree.document().in_arena(&arena);
        let mut facts = JsonFacts::of_view(V::Doc(&document));
        if !facts.unhosted_fields && !facts.line_comments() && !facts.needs_normalizing() {
            return Self::default();
        }
        let mut normalized = tree.document().clone();
        if facts.unhosted_fields {
            Unhosted::of(V::Doc(&document), &[]).strip(&mut normalized);
            facts = JsonFacts::of_view(V::Doc(&normalized.in_arena(&arena)));
        }
        let lines = (facts.line_comments())
            .then(|| LineBlockComments::in_tree(V::Doc(&normalized.in_arena(&arena))))
            .flatten();
        if let Some(lines) = &lines {
            strip_line_comments(&mut normalized, lines);
            facts = JsonFacts::of_view(V::Doc(&normalized.in_arena(&arena)));
        }
        if !facts.needs_normalizing() {
            return Self { lines, state: None };
        }
        let (coalesced, _) = owned_normalize::normalize(&mut normalized);
        let trimmed = facts
            .spaced_text
            .then(|| owned_normalize::trim(&mut normalized, None));
        Self {
            lines,
            state: Some(NormalizedPathState { coalesced, trimmed }),
        }
    }

    pub(crate) fn forward(&self, path: &str) -> Option<String> {
        let path = match &self.lines {
            None => path.to_string(),
            Some(lines) => lines.forward(path)?,
        };
        match &self.state {
            None => Some(path),
            Some(NormalizedPathState { coalesced, trimmed }) => {
                let path = coalesced.forward(&path);
                trimmed
                    .as_ref()
                    .map_or(Some(path.clone()), |map| map.forward(&path))
            }
        }
    }
}

impl JsonFacts {
    /// Gather writer facts from an owned tree without constructing its JSON form.
    pub(crate) fn of_view(doc: V<'_>) -> Self {
        let mut facts = Self::of_parts();
        let mut pending = vec![doc];
        while let Some(value) = pending.pop() {
            facts.estimate = facts.estimate.saturating_add(
                value
                    .as_str()
                    .map_or(2, |text| text.len().saturating_mul(2).saturating_add(2)),
            );
            if let Some(items) = value.as_array() {
                if !facts.adjacent_plain_text {
                    let mut previous_plain = false;
                    for node in items {
                        let plain = kind(node) == NodeKind::Text && node.get("attrs").is_none();
                        if previous_plain && plain {
                            facts.adjacent_plain_text = true;
                            break;
                        }
                        previous_plain = plain;
                    }
                }
                pending.extend(items.iter());
            } else if value.is_object() {
                facts.read(value);
                value.each(&mut |_, child| pending.push(child));
            }
        }
        facts
    }

    /// Whether a supplied tree needs the writer's mutable normalization pass.
    pub(crate) const fn needs_normalizing(&self) -> bool {
        self.attribute_lines || self.adjacent_plain_text || self.spaced_text
    }
}

/// A stopped repair of a caption with directly empty nested formatting has
/// exact node losses. The host's provisional refusal does not name a loss.
pub(super) fn report_nested_empty_captions(doc: V<'_>, mut entries: Vec<Entry>) -> Vec<Entry> {
    if !entries.iter().any(|entry| entry.code == "writer-refused") {
        return entries;
    }
    let mut hosts = HashSet::new();
    let mut added = Vec::new();
    for entry in &entries {
        if entry.code != "writer-refused" {
            continue;
        }
        let Some(host) = entry.path.as_deref() else {
            continue;
        };
        let caption_path = format!("{host}/caption");
        if !entries.iter().any(|loss| {
            loss.code == "structure-unspellable"
                && loss
                    .path
                    .as_deref()
                    .is_some_and(|path| path.starts_with(&caption_path))
        }) {
            continue;
        }
        let Some(caption) = node::pointer(doc, &caption_path) else {
            continue;
        };
        let losses = flatten::nested_empty_losses(caption, &caption_path);
        if !losses.is_empty() {
            hosts.insert(host.to_string());
            added.extend(losses);
        }
    }
    if hosts.is_empty() {
        return entries;
    }
    entries.retain(|entry| {
        entry.code != "writer-refused"
            || !entry.path.as_ref().is_some_and(|path| hosts.contains(path))
    });
    let mut seen: HashSet<_> = entries
        .iter()
        .filter_map(|entry| entry.path.clone())
        .collect();
    for (path, kind) in added {
        if seen.insert(path.clone()) {
            entries.push(loss_entry(
                "structure-unspellable",
                format!("Carve source cannot spell a {kind} node here"),
                path,
                None,
            ));
        }
    }
    in_document_order(doc, entries)
}

/// A checked owned tree with facts gathered from its typed view.
pub(crate) fn write_owned_view<'t>(
    doc: V<'t>,
    pool: &'t Pool,
    settings: &Settings,
    facts: JsonFacts,
) -> (String, Vec<Entry>) {
    let (source, entries) = write_trimmed(doc, pool, settings, None, Some(&facts));
    if entries.iter().any(|entry| entry.code == "writer-refused") {
        (source, report_nested_empty_captions(doc, entries))
    } else {
        (source, entries)
    }
}

/// Normalize a caller-owned tree without materializing a JSON tree.
pub(crate) fn write_owned_normalized(
    tree: &crate::api::Tree,
    settings: &Settings,
    original_facts: &JsonFacts,
) -> (String, Vec<Entry>) {
    let mut normalized = tree.document().clone();
    let (coalesced, mut losses) = owned_normalize::normalize(&mut normalized);
    let mut moved = settings.clone();
    moved.text_at = true;
    forward_layout(&mut moved, &coalesced);
    let trimmed = original_facts.spaced_text.then(|| {
        let paths = owned_normalize::trim(&mut normalized, moved.layout.as_deref());
        if let Some(layout) = &moved.layout {
            moved.layout = Some(paths.forward_layout(layout));
        }
        paths
    });
    let arena = crate::Arena::new();
    let document = normalized.in_arena(&arena);
    let pool = Pool::new();
    let view = V::Doc(&document);
    let facts = JsonFacts::of_view(view);
    let result = super::entry::write_sized(view, &pool, &moved, None, Some(&facts));
    let source = result.source;
    let mut written = result.entries;
    if let Some(paths) = &trimmed {
        for entry in &mut written {
            if let Some(path) = &entry.path {
                entry.path = Some(paths.remap(path));
            }
        }
    }
    let original_arena = crate::Arena::new();
    let original = tree.document().in_arena(&original_arena);
    let original_view = V::Doc(&original);
    let lines = super::joined_losses::WrittenLines {
        edges: *result.boundaries.unwrap_or_default(),
        doc: view,
        trimmed: trimmed.as_ref(),
        joined: &coalesced,
    };
    let additional = super::joined_losses::joined_value_losses(original_view, &lines, &written);
    for entry in &mut written {
        if let Some(path) = &entry.path {
            entry.path = Some(coalesced.remap(path));
        }
    }
    super::append_new_losses(&mut written, additional);
    for entry in &mut losses {
        if let Some(path) = &entry.path {
            entry.path = Some(coalesced.remap(path));
        }
    }
    written.extend(losses);
    let entries = in_document_order(original_view, written);
    (source, report_nested_empty_captions(original_view, entries))
}

fn forward_layout(settings: &mut Settings, coalesced: &super::Coalesced) {
    if let Some(layout) = &mut settings.layout {
        for entry in layout {
            entry.path = coalesced.forward(&entry.path);
            if let Some(wraps) = &mut entry.facts.wraps {
                for wrap in wraps {
                    wrap.offset = wrap
                        .offset
                        .saturating_add(coalesced.offsets.get(&wrap.path).copied().unwrap_or(0));
                    wrap.path = coalesced.forward(&wrap.path);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{V, flatten, node};
    use crate::api;
    use serde_json::{Value as JsonValue, json};

    fn assert_wire_parity(wire: &JsonValue) -> Result<(), Box<dyn std::error::Error>> {
        let tree = api::decode_tree(&wire.to_string(), &api::TreeReadOptions::default())?;
        let value = tree.value()?;
        let expected = super::super::write_value(&value, &super::Settings::default());
        let written =
            api::Carve::new().write_with_diagnostics(&tree, &api::WriteOptions::default())?;
        assert_eq!(written.source, expected.0, "{wire}");
        assert_eq!(
            serde_json::to_value(&written.diagnostics)?,
            serde_json::to_value(&expected.1)?,
            "{wire}"
        );
        Ok(())
    }

    #[test]
    fn mutable_owned_normalization_matches_wire_writer() -> Result<(), Box<dyn std::error::Error>> {
        for wire in [
            json!({"type":"document","astVersion":"3.0","children":[
                {"type":"paragraph","children":[
                    {"type":"text","value":"one"},{"type":"text","value":" two "}
                ]}
            ]}),
            json!({"type":"document","astVersion":"3.0","children":[
                {"type":"paragraph","children":[
                    {"type":"text","value":"first "},{"type":"soft_break"},
                    {"type":"text","value":"second "}
                ]}
            ]}),
            json!({"type":"document","astVersion":"3.0","children":[
                {"type":"paragraph","children":[
                    {"type":"text","value":"one"},{"type":"text","value":" two"}
                ]}
            ]}),
            json!({"type":"document","astVersion":"3.0","children":[
                {"type":"paragraph","attrs":{"keyValues":[["title","a\nb"]]},
                 "children":[{"type":"text","value":"text"}]}
            ]}),
            json!({"type":"document","astVersion":"3.0","children":[
                {"type":"table","columns":[{"type":"table_column"}],"children":[
                    {"type":"table_body","children":[
                        {"type":"table_row","children":[
                            {"type":"table_cell","header":false,"children":[
                                {"type":"cell_paragraph","children":[
                                    {"type":"text","value":"a"},
                                    {"type":"text","value":"b"}
                                ]}
                            ]}
                        ]}
                    ]}
                ]}
            ]}),
        ] {
            assert_wire_parity(&wire)?;
        }
        Ok(())
    }

    #[test]
    fn normalization_variants_match_wire_writer() -> Result<(), Box<dyn std::error::Error>> {
        let ends = ["", " ", "\t", "x", "x ", "x\t", "x\n", "[", "|", "*"];
        for depth in 0..5 {
            for ending in ends {
                for attr in 0..10 {
                    for sibling in [false, true] {
                        let mut first = json!({"type":"paragraph","children":[
                            {"type":"text","value":"a"},
                            {"type":"text","value":ending}
                        ]});
                        if attr % 3 == 0
                            && let Some(fields) = first.as_object_mut()
                        {
                            fields.insert(
                                "attrs".into(),
                                json!({"keyValues":[["title",format!("a\nb{attr}")]]}),
                            );
                        }
                        for _ in 0..depth {
                            first = json!({"type":"block_quote","children":[first]});
                        }
                        let mut children = vec![first];
                        if sibling {
                            children.push(json!({"type":"paragraph","children":[
                                {"type":"text","value":"after"}
                            ]}));
                        }
                        assert_wire_parity(&json!({"type":"document","astVersion":"3.0",
                            "children":children}))?;
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    fn opaque_slot_normalization_matches_wire_writer() -> Result<(), Box<dyn std::error::Error>> {
        for wire in [
            json!({"type":"document","astVersion":"3.0","children":[
                {"type":"paragraph","children":[
                    {"type":"citation_group","raw":"[@doe, p. 4]","children":[
                        {"type":"citation","key":"doe","namespace":"citation","locator":{
                            "label":"page","children":[
                                {"type":"text","value":"4","attrs":{"keyValues":[["title","a\nb"]]}}
                            ]
                        }}
                    ]}
                ]}
            ]}),
            json!({"type":"document","astVersion":"3.0",
              "extensions":[{"name":"sample.widget","version":"1","required":false,
                             "slots":["body"]}],"children":[
                {"type":"block_extension","name":"sample.widget","version":"1",
                 "slots":{"body":[{"type":"paragraph","children":[
                     {"type":"text","value":"one"},{"type":"text","value":" two "}
                 ]}]},"children":[],"fallback":[]}
            ]}),
            json!({"type":"document","astVersion":"3.0",
              "metadata":{"title":[{"type":"text","value":"one"},
                                   {"type":"text","value":" two"}]},
              "children":[]}),
        ] {
            assert_wire_parity(&wire)?;
        }
        Ok(())
    }

    #[test]
    fn opaque_slot_variants_match_wire_writer() -> Result<(), Box<dyn std::error::Error>> {
        let endings = ["", " ", "\t", "x", "x ", "x\t", "x\n", "[", "|", "*"];
        for depth in 0..5 {
            for ending in endings {
                for attr in 0..5 {
                    for sibling in [false, true] {
                        for citation in [false, true] {
                            let mut inner = json!({"type":"text","value":format!("x{ending}")});
                            if attr % 2 == 0
                                && let Some(fields) = inner.as_object_mut()
                            {
                                fields.insert(
                                    "attrs".into(),
                                    json!({"keyValues":[["title","a\nb"]]}),
                                );
                            }
                            for _ in 0..depth {
                                inner = json!({"type":"emphasis","children":[inner]});
                            }
                            let mut nodes = vec![inner];
                            if sibling {
                                nodes.push(json!({"type":"text","value":" y "}));
                            }
                            let tree = if citation {
                                json!({"type":"document","astVersion":"3.0","children":[
                                    {"type":"paragraph","children":[
                                        {"type":"citation_group","raw":"[@doe]","children":[
                                            {"type":"citation","key":"doe","namespace":"citation",
                                             "locator":{"label":"page","children":nodes}}
                                        ]}
                                    ]}
                                ]})
                            } else {
                                json!({"type":"document","astVersion":"3.0",
                                  "extensions":[{"name":"sample.widget","version":"1",
                                                 "required":false,"slots":["body"]}],
                                  "children":[{"type":"block_extension","name":"sample.widget",
                                    "version":"1","children":[],"fallback":[],
                                    "slots":{"body":[{"type":"paragraph","children":nodes}]}}]})
                            };
                            assert_wire_parity(&tree)?;
                        }
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    fn nested_caption_losses_match_between_wire_and_typed_views()
    -> Result<(), Box<dyn std::error::Error>> {
        let wire = json!({
            "type": "document",
            "astVersion": "3.0",
            "children": [{
                "type": "paragraph",
                "role": "image",
                "children": [{"type": "image", "alt": "a", "src": "b"}],
                "caption": {
                    "type": "caption",
                    "children": [{
                        "type": "paragraph",
                        "children": [{
                            "type": "emphasis",
                            "children": [{"type": "strong", "children": []}]
                        }]
                    }]
                }
            }]
        });
        let decoded = api::decode_tree(&wire.to_string(), &api::TreeReadOptions::default())?;
        let arena = crate::Arena::new();
        let document = decoded.document().in_arena(&arena);
        let path = "/children/0/caption";
        let json_caption = node::pointer(V::Json(&wire), path).ok_or("wire caption missing")?;
        let typed_caption =
            node::pointer(V::Doc(&document), path).ok_or("typed caption missing")?;
        let json_losses = flatten::nested_empty_losses(json_caption, path);
        assert_eq!(json_losses.len(), 2);
        assert_eq!(
            json_losses,
            flatten::nested_empty_losses(typed_caption, path)
        );
        Ok(())
    }
}
