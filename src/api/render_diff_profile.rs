//! The blocks a render profile degrades, compared in the form it writes them
//! (C2-H-219, C2-H-165).

use super::{Carve, Error, Options, Tree};
use serde_json::Value;
use std::sync::LazyLock;

/// The accessible name of each task box of one tree, as the degraded tree
/// writes it and as its authored blocks give it (C2-H-032), in document order.
#[derive(Default)]
pub(super) struct TaskLabels(Vec<(String, String)>);

/// The task labels of the deleted and the kept side of a diff.
pub(super) struct SideLabels {
    pub old: TaskLabels,
    pub next: TaskLabels,
}

impl Carve {
    /// Degrades `tree`, the value of `source`, in place.
    pub(super) fn degrade_profile_blocks(
        &self,
        tree: &mut Value,
        source: &Tree,
        opts: &Options,
    ) -> Result<TaskLabels, Error> {
        if opts.profile == crate::options::Profile::Full {
            return Ok(TaskLabels::default());
        }
        let quotes = opts
            .smart_typography
            .then_some(self.quote_glyphs.as_ref())
            .flatten();
        let tasks = has_task(tree, 0);
        crate::export::degrade_profile_blocks(tree, source, opts, quotes);
        if !tasks {
            return Ok(TaskLabels::default());
        }
        let authored = task_labels(&self.render_tree(source, opts)?);
        let degraded = task_labels(&self.render_tree(&Tree::from_value(tree)?, opts)?);
        if authored.len() != degraded.len() || authored == degraded {
            return Ok(TaskLabels::default());
        }
        Ok(TaskLabels(degraded.into_iter().zip(authored).collect()))
    }
}

impl SideLabels {
    /// Writes each task box under the name of its authored blocks: a box
    /// inside a deleted region is the next deleted item of the old tree,
    /// every other box the next item of the new tree.
    pub(super) fn restore(&self, html: String) -> String {
        if self.old.0.is_empty() && self.next.0.is_empty() {
            return html;
        }
        let Some(pattern) = MARKS.as_ref() else {
            return html;
        };
        let mut regions: Vec<bool> = Vec::new();
        let mut old = self.old.0.iter();
        let mut next = self.next.0.iter();
        pattern
            .replace_all(&html, |caps: &regex::Captures<'_>| {
                let Some(label) = caps.get(3) else {
                    match caps.get(1) {
                        Some(open) => regions.push(open.as_str().contains("carve-diff")),
                        None => {
                            regions.pop();
                        }
                    }
                    return caps[0].to_string();
                };
                let found = if regions.contains(&true) {
                    old.find(|(from, _)| from == label.as_str())
                } else {
                    next.next().filter(|(from, _)| from == label.as_str())
                };
                let to = found.map_or(label.as_str(), |(_, to)| to.as_str());
                format!("{}{to}\"", &caps[2])
            })
            .into_owned()
    }
}

/// A diff region opening or closing, or a task box and its label.
static MARKS: LazyLock<Option<regex::Regex>> = LazyLock::new(|| {
    regex::Regex::new(
        r#"(<del\b[^>]*>)|</del>|(<input type="checkbox"[^>]*? aria-label=")([^"]*)""#,
    )
    .ok()
});

fn task_labels(html: &str) -> Vec<String> {
    MARKS.as_ref().map_or_else(Vec::new, |marks| {
        marks
            .captures_iter(html)
            .filter_map(|caps| caps.get(3).map(|label| label.as_str().to_string()))
            .collect()
    })
}
fn has_task(node: &Value, depth: usize) -> bool {
    if depth > crate::resolve::WALK_CAP {
        return false;
    }
    match node {
        Value::Array(items) => items.iter().any(|item| has_task(item, depth + 1)),
        Value::Object(map) => {
            (map.get("type").and_then(Value::as_str) == Some("list_item")
                && map.get("task").is_some_and(|task| !task.is_null()))
                || map
                    .iter()
                    .any(|(key, value)| key != "pos" && has_task(value, depth + 1))
        }
        _ => false,
    }
}
