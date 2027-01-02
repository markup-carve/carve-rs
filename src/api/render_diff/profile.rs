//! Both sides in the form their profile writes them (C2-H-219, C2-H-165).

use super::{Carve, Error, HashMap, RenderOptions, Tree, Value};
use crate::ast::preorder::reverse_from;
use crate::export::profile;
use crate::resolve::fragment::Facts;
use crate::view::JsonTree;
use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::LazyLock;

/// The accessible name of each task box of one tree, as the degraded tree
/// writes it and as its authored blocks give it (C2-H-032), in document order.
#[derive(Default)]
pub(super) struct TaskLabels(Vec<(String, String)>);

/// One side as its profile writes it.
#[derive(Default)]
pub(super) struct Profiled {
    pub(super) labels: TaskLabels,
    /// The headings that the profile degraded, `None` without a profile.
    pub(super) hidden: Option<Rc<HashSet<String>>>,
    /// The inline nodes that text stands for now.
    pub(super) lost: Vec<Value>,
}

/// The text of the cross-references that a profile writes, which draws on one budget (C2-H-201).
struct Labels<'a> {
    facts: Option<&'a Facts>,
    display: bool,
    budget: Cell<usize>,
}

impl Labels<'_> {
    fn text(&self, xref: &profile::Xref<'_>) -> String {
        let id = xref.href.strip_prefix('#').unwrap_or(xref.href);
        let Some((text, title)) = self.facts.and_then(|facts| facts.target_text(id)) else {
            return String::new();
        };
        let title = title.as_deref().filter(|_| self.display);
        let shown = match (title, xref.display) {
            (Some(title), Some("title")) => title.to_string(),
            (Some(title), Some("full")) if !title.is_empty() => format!("{text}: {title}"),
            _ => text.clone(),
        };
        let left = self.budget.get();
        let cost = Some(shown.len())
            .filter(|len| *len <= left)
            .map(|_| crate::html::esc::text_str(&shown).len());
        if let Some(left) = cost.and_then(|cost| left.checked_sub(cost)) {
            self.budget.set(left);
            return shown;
        }
        xref.key.to_string()
    }
}

fn derived_budget(source: &Tree) -> usize {
    let claimed = usize::try_from(source.document().src_byte_length.unwrap_or(0)).unwrap_or(0);
    let bytes = source
        .json_source_len
        .map_or(claimed, |json| claimed.min(json));
    crate::tables::DERIVED_TEXT_BYTES.max(bytes.saturating_mul(crate::tables::DERIVED_TEXT_FACTOR))
}

impl Carve {
    /// Puts `tree`, the value of `source`, into the form its profile writes (C2-H-165).
    pub(super) fn profile_view(
        &self,
        tree: &mut Value,
        source: &Tree,
        opts: &RenderOptions,
        facts: Option<&Rc<Facts>>,
        internal_positions: bool,
    ) -> Result<Profiled, Error> {
        if opts.profile == crate::options::Profile::Full {
            return Ok(Profiled::default());
        }
        let hidden: HashSet<String> = facts
            .filter(|_| !profile::admits_block(opts.profile, "heading"))
            .map(|facts| facts.heading_ids().cloned().collect())
            .unwrap_or_default();
        let labels = Labels {
            facts: facts.map(Rc::as_ref),
            display: opts.xref_display,
            budget: Cell::new(derived_budget(source)),
        };
        let quotes = opts
            .smart_typography
            .then_some(self.quote_glyphs.as_ref())
            .flatten();
        let text = profile::Text {
            xrefs: &HashMap::new(),
            smart: opts.smart_typography,
            quotes,
            heading_shift: opts.heading_shift,
        };
        let defined = super::children(tree)
            .iter()
            .filter(|node| super::kind(node) == "link_reference_definition")
            .filter_map(|node| Some(node.get("key")?.as_str()?.to_string()))
            .collect();
        let scope = profile::Scope::View(profile::View {
            label: &|xref| labels.text(xref),
        });
        let targets = profile::Targets { hidden, defined };
        let tasks = holds(tree, is_task);
        let lost =
            profile::apply(tree, opts.profile, text, &opts.url_policy, scope, &&targets).lost;
        let hidden = Some(Rc::new(targets.hidden));
        let labels = if tasks {
            self.task_labels(tree, source, opts, hidden.as_ref(), internal_positions)?
        } else {
            TaskLabels::default()
        };
        Ok(Profiled {
            labels,
            hidden,
            lost,
        })
    }

    fn task_labels(
        &self,
        tree: &Value,
        source: &Tree,
        opts: &RenderOptions,
        hidden: Option<&Rc<HashSet<String>>>,
        internal_positions: bool,
    ) -> Result<TaskLabels, Error> {
        let authored = task_labels(&self.render_tree(source, opts)?);
        let mut view = tree.clone();
        crate::snippet::expand::fragment::strip(&mut view);
        let view = Tree::trusted_view(view, None)?;
        let rendered = Facts::scope(None, internal_positions, || {
            crate::resolve::fragment::profiled_scope(hidden, || self.render_tree(&view, opts))
        });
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
        let first = if labels.0.is_empty() {
            HashMap::new()
        } else {
            index_tasks(tree)
        };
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

/// Each object of `tree`, with the number of task items in front of it.
fn index_tasks(tree: &Value) -> HashMap<*const Value, usize> {
    let mut first = HashMap::new();
    let mut seen = 0;
    let mut pending = vec![tree];
    while let Some(node) = pending.pop() {
        if node.is_object() {
            first.insert(std::ptr::from_ref(node), seen);
            seen += usize::from(is_task(node));
        }
        push_below(node, &mut pending);
    }
    first
}

/// Puts what `node` holds on `pending` so that the first value comes off first.
fn push_below<'r, T: JsonTree>(node: &'r T, pending: &mut Vec<&'r T>) {
    let at = pending.len();
    pending.extend(node.items().unwrap_or_default());
    let entries = node.entries().into_iter().flatten();
    pending.extend(
        entries
            .filter(|(key, _)| *key != "pos")
            .map(|(_, value)| value),
    );
    reverse_from(pending, at);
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
fn is_task<T: JsonTree>(node: &T) -> bool {
    node.field("type").and_then(T::string) == Some("list_item")
        && node
            .field("task")
            .is_some_and(|task| !task.view().is_null())
}

/// Whether an object at or below `node` satisfies `found`.
fn holds<T: JsonTree>(node: &T, found: fn(&T) -> bool) -> bool {
    let mut pending = vec![node];
    while let Some(node) = pending.pop() {
        if found(node) {
            return true;
        }
        push_below(node, &mut pending);
    }
    false
}
