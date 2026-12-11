//! The attributes Carve reads from a `{...}` list: the engine decides, the importer carries them.
use std::collections::HashMap;

/// The HTML attribute that carries a list to the DOM pass.
pub(crate) const ATTRIBUTES: &str = "data-carve-import-attrs";
/// The HTML attribute that marks a span as an inline note.
pub(crate) const NOTE: &str = "data-carve-import-note";
/// The id of a GFM note call travels beside the generated one (C2-H-088).
pub(crate) const ID: &str = "data-carve-import-id";
const CACHE_SIZE: usize = 1024;

/// The rendered attributes of each list read so far.
#[derive(Default)]
pub(crate) struct AttributeCache(HashMap<String, Option<Vec<(String, String)>>>);

impl AttributeCache {
    /// The HTML attributes the Carve renderer writes for `payload` on a span, or `None` where
    /// Carve reads no list there.
    pub fn get(&mut self, payload: &str) -> Option<Vec<(String, String)>> {
        if let Some(found) = self.0.get(payload) {
            return found.clone();
        }
        if self.0.len() >= CACHE_SIZE {
            self.0.clear();
        }
        let attrs = rendered_span_attributes(payload);
        self.0.insert(payload.to_string(), attrs.clone());
        attrs
    }

    /// A list that is valid where it stands: an empty one only behind a bracketed span.
    pub fn accepts(&mut self, payload: &str, empty: bool) -> bool {
        (empty || !payload[1..payload.len() - 1].trim().is_empty()) && self.get(payload).is_some()
    }
}

fn rendered_span_attributes(payload: &str) -> Option<Vec<(String, String)>> {
    let html = crate::api::render(
        format!("[x]{payload}").as_str(),
        &crate::api::RenderOptions::default(),
    )
    .ok()?;
    let tag = html
        .trim_end()
        .strip_prefix("<p><span")?
        .strip_suffix(">x</span></p>")?;
    parse_attributes(tag)
}

/// The attributes of a start tag the renderer wrote: ` name="value"` or ` name`.
fn parse_attributes(mut rest: &str) -> Option<Vec<(String, String)>> {
    let mut out = Vec::new();
    while !rest.is_empty() {
        rest = rest.strip_prefix(' ')?;
        let end = rest.find(['=', ' ']).unwrap_or(rest.len());
        let name = &rest[..end];
        if name.is_empty() || name.contains(['"', '<', '>']) {
            return None;
        }
        rest = &rest[end..];
        let value = if let Some(quoted) = rest.strip_prefix("=\"") {
            let close = quoted.find('"')?;
            rest = &quoted[close + 1..];
            unescape(&quoted[..close])
        } else {
            String::new()
        };
        out.push((name.to_string(), value));
    }
    Some(out)
}

fn unescape(value: &str) -> String {
    value
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

pub(crate) fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::AttributeCache;

    #[test]
    fn the_engine_decides_each_list() {
        let mut cache = AttributeCache::default();
        assert_eq!(
            cache.get("{.c #i k=v}"),
            Some(vec![
                ("id".into(), "i".into()),
                ("class".into(), "c".into()),
                ("k".into(), "v".into())
            ])
        );
        assert!(cache.accepts("{}", true));
        assert!(!cache.accepts("{}", false));
        assert!(cache.get("{.c").is_none());
    }
}
