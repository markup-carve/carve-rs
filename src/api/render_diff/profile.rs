//! The blocks a render profile degrades, compared in the form it writes them
//! (C2-H-219, C2-H-165).

use super::{Carve, Error, HashMap, RenderOptions, Tree, Value};
use std::sync::LazyLock;

/// The accessible name of each task box of one tree, as the degraded tree
/// writes it and as its authored blocks give it (C2-H-032), in document order.
#[derive(Default)]
pub(super) struct TaskLabels(Vec<(String, String)>);

impl Carve {
    /// Degrades `tree`, the value of `source`, in place.
    pub(super) fn degrade_profile_blocks(
        &self,
        tree: &mut Value,
        source: &Tree,
        opts: &RenderOptions,
        internal_positions: bool,
    ) -> Result<TaskLabels, Error> {
        if opts.profile == crate::options::Profile::Full {
            return Ok(TaskLabels::default());
        }
        let quotes = opts
            .smart_typography
            .then_some(self.quote_glyphs.as_ref())
            .flatten();
        let tasks = holds(tree, is_task, 0);
        let xrefs = if holds(
            tree,
            |node| node.get("type").and_then(Value::as_str) == Some("xref"),
            0,
        ) {
            crate::export::xref_texts(source, opts, quotes)
        } else {
            HashMap::new()
        };
        let text = crate::export::profile::Text {
            xrefs: &xrefs,
            smart: opts.smart_typography,
            quotes,
            heading_shift: opts.heading_shift,
        };
        let scope = crate::export::profile::Scope::Blocks;
        crate::export::profile::apply(tree, opts.profile, text, &opts.url_policy, scope);
        if !tasks {
            return Ok(TaskLabels::default());
        }
        let authored = task_labels(&self.render_tree(source, opts)?);
        let view = Tree::trusted_view(std::mem::take(tree), None)?;
        let rendered = crate::resolve::fragment::Facts::scope(None, internal_positions, || {
            self.render_tree(&view, opts)
        });
        *tree = view.value()?;
        let degraded = task_labels(&rendered?);
        if authored.len() != degraded.len() || authored == degraded {
            return Ok(TaskLabels::default());
        }
        Ok(TaskLabels(degraded.into_iter().zip(authored).collect()))
    }
}

/// The task labels of the old tree, with the index of the first task item
/// at or after each of its nodes, so a deleted fragment restores its own.
#[derive(Default)]
pub(super) struct OldTasks {
    labels: TaskLabels,
    first: HashMap<*const Value, usize>,
}

impl OldTasks {
    pub(super) fn new(labels: TaskLabels, tree: &Value) -> Self {
        let mut first = HashMap::new();
        if !labels.0.is_empty() {
            index_tasks(tree, &mut first, &mut 0, 0);
        }
        Self { labels, first }
    }

    /// Restores the task boxes of the deleted fragment rendered from `node`.
    pub(super) fn restore(&self, node: &Value, html: String) -> String {
        let Some(start) = self.first.get(&std::ptr::from_ref(node)) else {
            return html;
        };
        let mut labels = self.labels.0.iter().skip(*start);
        replace_labels(&html, |label| {
            labels
                .next()
                .filter(|(from, _)| from == label)
                .map(|(_, to)| to.clone())
        })
    }
}

impl TaskLabels {
    /// Writes each task box outside a deleted region under the name of its
    /// authored blocks; those boxes are the items of the new tree in order.
    pub(super) fn restore(&self, html: String) -> String {
        if self.0.is_empty() {
            return html;
        }
        let mut regions: Vec<bool> = Vec::new();
        let mut next = self.0.iter();
        let Some(pattern) = MARKS.as_ref() else {
            return html;
        };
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
                    None
                } else {
                    next.next().filter(|(from, _)| from == label.as_str())
                };
                let to = found.map_or(label.as_str(), |(_, to)| to.as_str());
                format!("{}{to}\"", &caps[2])
            })
            .into_owned()
    }
}

fn replace_labels(html: &str, mut label: impl FnMut(&str) -> Option<String>) -> String {
    let Some(pattern) = MARKS.as_ref() else {
        return html.to_string();
    };
    pattern
        .replace_all(html, |caps: &regex::Captures<'_>| match caps.get(3) {
            Some(found) => {
                let to = label(found.as_str()).unwrap_or_else(|| found.as_str().to_string());
                format!("{}{to}\"", &caps[2])
            }
            None => caps[0].to_string(),
        })
        .into_owned()
}

fn index_tasks(
    node: &Value,
    first: &mut HashMap<*const Value, usize>,
    seen: &mut usize,
    depth: usize,
) {
    if depth > crate::resolve::WALK_CAP {
        return;
    }
    match node {
        Value::Array(items) => {
            for item in items {
                index_tasks(item, first, seen, depth + 1);
            }
        }
        Value::Object(map) => {
            first.insert(std::ptr::from_ref(node), *seen);
            if is_task(node) {
                *seen += 1;
            }
            for (key, value) in map {
                if key != "pos" {
                    index_tasks(value, first, seen, depth + 1);
                }
            }
        }
        _ => {}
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
fn is_task(node: &Value) -> bool {
    node.get("type").and_then(Value::as_str) == Some("list_item")
        && node.get("task").is_some_and(|task| !task.is_null())
}

/// Whether `node` or a node below it satisfies `found`.
fn holds(node: &Value, found: fn(&Value) -> bool, depth: usize) -> bool {
    if depth > crate::resolve::WALK_CAP {
        return false;
    }
    match node {
        Value::Array(items) => items.iter().any(|item| holds(item, found, depth + 1)),
        Value::Object(map) => {
            found(node)
                || map
                    .iter()
                    .any(|(key, value)| key != "pos" && holds(value, found, depth + 1))
        }
        _ => false,
    }
}
