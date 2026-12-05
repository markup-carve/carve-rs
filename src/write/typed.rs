//! The typed owned-tree writer path and shared refusal diagnostics.

use super::{
    Entry, HashSet, JsonFacts, Pool, Settings, V, flatten, in_document_order, loss_entry, node,
    write_trimmed,
};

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
                        let plain =
                            node.ty().as_str() == Some("text") && node.get("attrs").is_none();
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

#[cfg(test)]
mod tests {
    use super::{V, flatten, node};
    use crate::api;
    use serde_json::json;

    #[test]
    fn nested_caption_losses_match_between_wire_and_typed_views()
    -> Result<(), Box<dyn std::error::Error>> {
        let wire = json!({
            "type": "document",
            "astVersion": "2.0",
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
        let decoded = api::decode_tree(&wire.to_string())?;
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
