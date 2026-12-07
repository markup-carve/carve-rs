//! The opt-in Markdown carriers of a flattened colon-fence container: its
//! canonical Carve opener and closer in HTML comments, for GFM reimport.

use regex::Regex;
use serde_json::{Map, Value, json};
use std::sync::LazyLock;

pub(super) struct Markers {
    pub head: String,
    pub tail: String,
}

/// The only sequence that could close a carrier comment early.
static COMMENT_CLOSE: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"--(\\*)>").ok());

fn comment(line: &str) -> String {
    let escaped = COMMENT_CLOSE
        .as_ref()
        .map_or(std::borrow::Cow::Borrowed(line), |re| {
            re.replace_all(line, r"--$1\>")
        });
    format!("<!-- carve: {escaped} -->\n")
}

fn colons(line: &str) -> usize {
    line.bytes().take_while(|&b| b == b':').count()
}

/// The canonical writer supplies the fences, so the carrier follows every container spelling.
pub(super) fn markers(node: &Value, depth: usize) -> Option<Markers> {
    let mut bodyless: Map<String, Value> = node
        .as_object()?
        .iter()
        .filter(|(k, _)| *k != "children")
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    bodyless.insert("children".into(), json!([]));
    let doc = json!({"type": "document", "astVersion": "3.0", "children": [bodyless]});
    let (source, losses) = crate::write::write_value(&doc, &crate::write::Settings::default());
    if crate::write::has_loss(&losses) {
        return None;
    }
    let lines: Vec<&str> = source.trim_end().split('\n').collect();
    let open = lines.iter().position(|l| {
        let n = colons(l);
        n >= 3 && matches!(l.as_bytes().get(n), None | Some(b' '))
    })?;
    let close = (open + 1..lines.len()).rev().find(|&at| {
        lines
            .get(at)
            .is_some_and(|l| colons(l) >= 3 && colons(l) == l.len())
    })?;
    let width = ":".repeat(3 + depth);
    let widen = |line: &str| format!("{width}{}", line.get(colons(line)..).unwrap_or_default());
    let mut head: String = lines.get(..open)?.iter().map(|l| comment(l)).collect();
    head.push_str(&comment(&widen(lines.get(open)?)));
    let mut tail = comment(&widen(lines.get(close)?));
    tail.extend(
        lines
            .get(close + 1..)?
            .iter()
            .filter(|l| !l.is_empty())
            .map(|l| comment(l)),
    );
    Some(Markers { head, tail })
}
