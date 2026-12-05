//! The typed owned-tree writer path and shared refusal diagnostics.

use super::{
    Entry, HashSet, JsonFacts, Pool, Settings, V, Value, flatten, in_document_order, loss_entry,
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
                    let nodes: Vec<_> = items.iter().collect();
                    facts.adjacent_plain_text = nodes.windows(2).any(|pair| {
                        pair.iter().all(|node| {
                            node.ty().as_str() == Some("text") && node.get("attrs").is_none()
                        })
                    });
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
pub(super) fn report_nested_empty_captions(doc: &Value, mut entries: Vec<Entry>) -> Vec<Entry> {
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
        let Some(caption) = doc.pointer(&caption_path) else {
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
    in_document_order(V::Json(doc), entries)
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
        let value = doc.to_value();
        (source, report_nested_empty_captions(&value, entries))
    } else {
        (source, entries)
    }
}
