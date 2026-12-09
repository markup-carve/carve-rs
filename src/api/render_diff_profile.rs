//! The blocks a render profile degrades, compared in the form it writes them
//! (C2-H-219, C2-H-165).

use super::{Carve, Error, Options, Tree};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::LazyLock;

/// The accessible name of each task box the degraded tree would change,
/// mapped back to the name its authored blocks give (C2-H-032).
#[derive(Default)]
pub(super) struct TaskLabels(HashMap<String, String>);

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
        let mut labels = TaskLabels::default();
        if authored.len() == degraded.len() {
            for (from, to) in degraded.into_iter().zip(authored) {
                if from != to {
                    labels.0.entry(from).or_insert(to);
                }
            }
        }
        Ok(labels)
    }
}

impl TaskLabels {
    pub(super) fn extend(&mut self, other: Self) {
        for (from, to) in other.0 {
            self.0.entry(from).or_insert(to);
        }
    }

    /// Writes each task box under the name of its authored blocks.
    pub(super) fn restore(&self, html: String) -> String {
        if self.0.is_empty() {
            return html;
        }
        let Some(task_box) = TASK_BOX.as_ref() else {
            return html;
        };
        task_box
            .replace_all(&html, |caps: &regex::Captures<'_>| {
                let label = self.0.get(&caps[2]).map_or(&caps[2], String::as_str);
                format!("{}{label}\"", &caps[1])
            })
            .into_owned()
    }
}

static TASK_BOX: LazyLock<Option<regex::Regex>> = LazyLock::new(|| {
    regex::Regex::new(r#"(<input type="checkbox"[^>]*? aria-label=")([^"]*)""#).ok()
});

fn task_labels(html: &str) -> Vec<String> {
    TASK_BOX.as_ref().map_or_else(Vec::new, |task_box| {
        task_box
            .captures_iter(html)
            .map(|caps| caps[2].to_string())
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
