//! The standard canonical spelling service for roundtrip rendering.

use crate::ast::Node;
use crate::render_service::{CanonicalSpeller, CanonicalSpelling, SpellingLoss};

pub(crate) struct Standard;

impl CanonicalSpeller for Standard {
    fn template_blocks(&self, nodes: &[&Node<'_>]) -> CanonicalSpelling {
        let document = || {
            let encoded = nodes.iter().map(serde_json::to_value);
            let mut children: Vec<_> = encoded.filter_map(Result::ok).collect();
            plain_abbreviations(&mut children);
            serde_json::json!({"type": "document", "astVersion": "3.0", "children": children})
        };
        let doc = document();
        let settings = crate::write::Settings::default();
        let first = crate::write::write_value(&doc, &settings);
        let view = crate::view::V::Json(&doc);
        let arena = std::cell::OnceCell::new();
        let read_back = crate::write::ReadBack::new(&arena);
        let finished = crate::write::finish_losses(view, &settings, first, &read_back, |escaped| {
            Some(escaped.write_json(document(), &settings))
        });
        let written = crate::write::with_kept_links(view, finished, &read_back, |joined| {
            Some(joined.write_json(view, &settings))
        });
        let (source, entries) = crate::write::with_false_signs(view, written, &read_back);
        let losses = entries
            .into_iter()
            .filter_map(|entry| {
                crate::tables::MESSAGES
                    .iter()
                    .find(|(code, ..)| entry.code == *code)
                    .map(|(code, ..)| SpellingLoss {
                        code,
                        message: entry.message,
                        path: entry.path,
                    })
            })
            .collect();
        CanonicalSpelling { source, losses }
    }
}

/// C2-I-098: an abbreviation in a definition is its term as text in the template.
fn plain_abbreviations(nodes: &mut Vec<serde_json::Value>) {
    use serde_json::Value;
    for node in nodes.iter_mut() {
        if node["type"] == "abbreviation" {
            let key = node["key"].clone();
            *node = serde_json::json!({"type": "text", "value": key});
            continue;
        }
        if let Some(map) = node.as_object_mut() {
            for value in map.values_mut() {
                if let Value::Array(list) = value
                    && list.iter().all(|v| v.get("type").is_some())
                {
                    plain_abbreviations(list);
                }
            }
        }
    }
    let plain = |v: &Value| v["type"] == "text" && v.as_object().is_some_and(|m| m.len() == 2);
    let mut joined = Vec::with_capacity(nodes.len());
    for node in nodes.drain(..) {
        if let Some(last) = joined.last_mut()
            && plain(last)
            && plain(&node)
        {
            let text = format!(
                "{}{}",
                last["value"].as_str().unwrap_or(""),
                node.get("value").and_then(Value::as_str).unwrap_or("")
            );
            last["value"] = Value::String(text);
            continue;
        }
        joined.push(node);
    }
    *nodes = joined;
}
