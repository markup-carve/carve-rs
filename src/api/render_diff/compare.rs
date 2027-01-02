//! What two nodes compare as (C2-A-161, C2-H-220), and anchored steps whose renders still differ:
//! a reference link whose definition changed stays the same only while its renders agree.

use super::{Diff, Error, Kind, Step, Value, inert, marker};
use crate::resolve::files::COPY_FILE;
use crate::view::JsonTree;
use std::cell::{Cell, OnceCell};
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::LazyLock;

/// Fields considered when matching authored nodes and their rendered form.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Compared {
    Authored,
    /// As authored, and each copy from the same file.
    Scoped,
    Shape,
    Resolved,
}

/// Whether `data` holds only the numbers of files, which count the includes of one side.
fn only_files<T: JsonTree>(data: &T) -> bool {
    let mut keys = data.entries().into_iter().flatten().map(|(key, _)| key);
    keys.next() == Some(COPY_FILE) && keys.next().is_none()
}

fn included<T: JsonTree>(node: &T, key: &str, compared: Compared) -> bool {
    if matches!(key, "pos" | "segments" | "srcByteLength" | "generatedId") {
        return false;
    }
    // Another number can mean another file, so the renders of the two decide then.
    if !matches!(compared, Compared::Resolved | Compared::Scoped)
        && (key == COPY_FILE || key == "data" && node.field(key).is_some_and(only_files))
    {
        return false;
    }
    let view = node.view();
    let results = crate::write::node::result_fields(view);
    if compared != Compared::Resolved && crate::write::node::skipped_in(view, results, key, false) {
        return false;
    }
    if compared == Compared::Shape {
        if matches!(
            key,
            "children" | "fallback" | "title" | "short" | "prefix" | "suffix"
        ) {
            return false;
        }
        if key == "value" && node.field("type").and_then(T::string) == Some("text") {
            return false;
        }
    }
    true
}

pub(super) fn is_text<T: JsonTree>(node: &T) -> bool {
    node.field("type").and_then(T::string) == Some("text")
}

/// The nodes of a list, adjacent texts together: they are one text (C2-A-040).
fn runs<T: JsonTree>(nodes: &[T]) -> impl Iterator<Item = &[T]> {
    nodes.chunk_by(|a, b| is_text(a) && is_text(b))
}

fn run_text<T: JsonTree>(run: &[T]) -> impl Iterator<Item = &str> {
    run.iter()
        .filter_map(|node| node.field("value").and_then(T::string))
}

fn runs_equal<T: JsonTree + PartialEq>(a: &[T], b: &[T], compared: Compared) -> bool {
    match (a, b) {
        ([x], [y]) => compared_equal(x, y, compared),
        ([x, ..], [y, ..]) => {
            is_text(x)
                && is_text(y)
                && run_text(a)
                    .flat_map(str::bytes)
                    .eq(run_text(b).flat_map(str::bytes))
        }
        _ => false,
    }
}

/// Whether two texts stand side by side at `at`, or directly before or behind it.
fn joined_at<T: JsonTree>(nodes: &[T], at: usize) -> bool {
    let near = &nodes[at.saturating_sub(1).min(nodes.len())..(at + 2).min(nodes.len())];
    near.windows(2).any(|pair| pair.iter().all(is_text))
}

fn lists_equal<T: JsonTree + PartialEq>(left: &[T], right: &[T], compared: Compared) -> bool {
    let same = left
        .iter()
        .zip(right)
        .take_while(|(x, y)| compared_equal(*x, *y, compared))
        .count();
    if same == left.len() && same == right.len() {
        return true;
    }
    // Up to here the runs of both lists end at the same places, so only the run at the difference can still be equal.
    if !joined_at(left, same) && !joined_at(right, same) {
        return false;
    }
    // Nodes before that run are not compared again, which would double the work at each level of nesting.
    let texts = left[..same].iter().rev().take_while(|node| is_text(*node));
    let start = same - texts.count();
    let (mut left, mut right) = (runs(&left[start..]), runs(&right[start..]));
    loop {
        match (left.next(), right.next()) {
            (None, None) => return true,
            (Some(x), Some(y)) if runs_equal(x, y, compared) => {}
            _ => return false,
        }
    }
}

fn compared_equal<T: JsonTree + PartialEq>(a: &T, b: &T, compared: Compared) -> bool {
    if let (Some(left), Some(right)) = (a.items(), b.items()) {
        return lists_equal(left, right, compared);
    }
    if let (Some(left), Some(right)) = (a.entries(), b.entries()) {
        let mut left = left.filter(|(key, _)| included(a, key, compared));
        let mut right = right.filter(|(key, _)| included(b, key, compared));
        loop {
            match (left.next(), right.next()) {
                (None, None) => return true,
                (Some((lk, lv)), Some((rk, rv)))
                    if lk == rk && compared_equal(lv, rv, compared) => {}
                _ => return false,
            }
        }
    }
    a == b
}

/// A node as a key of the alignment, which compares it with many others: from its second difference on, by fingerprint.
pub(super) struct Authored<'a, T> {
    node: &'a T,
    differed: Cell<bool>,
    fingerprint: OnceCell<u64>,
}

impl<'a, T: JsonTree> Authored<'a, T> {
    /// `known` holds the fingerprints of nodes that were hashed with one around them.
    pub(super) fn new(node: &'a T, known: &Fingerprints) -> Self {
        let known = known.get(&address(node)).copied();
        Self {
            node,
            differed: Cell::new(known.is_some()),
            fingerprint: known.map_or_else(OnceCell::new, OnceCell::from),
        }
    }

    pub(super) fn fingerprint(&self) -> u64 {
        *self
            .fingerprint
            .get_or_init(|| authored_fingerprint(self.node, &mut |_, _| ()))
    }
}

/// The fingerprints of nodes by address, valid while the nodes are borrowed.
pub(super) type Fingerprints = HashMap<usize, u64>;

fn address<T>(node: &T) -> usize {
    std::ptr::from_ref(node) as usize
}

/// The fingerprints of all nodes in `nodes`, each read once.
pub(super) fn fingerprints<T: JsonTree>(nodes: [&T; 2]) -> Fingerprints {
    let mut found = Fingerprints::new();
    for node in nodes {
        let whole = authored_fingerprint(node, &mut |inner, fingerprint| {
            found.insert(address(inner), fingerprint);
        });
        found.insert(address(node), whole);
    }
    found
}

/// Equal for equal nodes. Nodes with the same one are still compared. `seen` gets that of each object below `node`.
fn authored_fingerprint<T: JsonTree>(node: &T, seen: &mut dyn FnMut(&T, u64)) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    hash_authored(node, &mut hasher, seen);
    hasher.finish()
}

fn hash_authored<T: JsonTree>(node: &T, hasher: &mut impl Hasher, seen: &mut dyn FnMut(&T, u64)) {
    if let Some(items) = node.items() {
        4u8.hash(hasher);
        for run in runs(items) {
            8u8.hash(hasher);
            match run {
                [one] if !is_text(one) => {
                    let fingerprint = authored_fingerprint(one, seen);
                    seen(one, fingerprint);
                    fingerprint.hash(hasher);
                }
                [text] => run_text(std::slice::from_ref(text)).for_each(|value| value.hash(hasher)),
                texts => run_text(texts).collect::<String>().hash(hasher),
            }
        }
        9u8.hash(hasher);
    } else if let Some(entries) = node.entries() {
        5u8.hash(hasher);
        for (key, value) in entries {
            if included(node, key, Compared::Authored) {
                key.hash(hasher);
                hash_authored(value, hasher, seen);
            }
        }
    } else if let Some(value) = node.string() {
        3u8.hash(hasher);
        value.hash(hasher);
    } else if let Some(value) = node.boolean() {
        1u8.hash(hasher);
        value.hash(hasher);
    } else if let Some(value) = node.view().as_i64() {
        2u8.hash(hasher);
        value.hash(hasher);
    } else if let Some(value) = node.view().as_u64() {
        6u8.hash(hasher);
        value.hash(hasher);
    } else if let Some(value) = node.view().as_f64() {
        7u8.hash(hasher);
        (if value == 0.0 { 0.0 } else { value })
            .to_bits()
            .hash(hasher);
    } else {
        0u8.hash(hasher);
    }
}

impl<T: JsonTree + PartialEq> PartialEq for Authored<'_, T> {
    fn eq(&self, other: &Self) -> bool {
        if (self.differed.get() || other.differed.get())
            && self.fingerprint() != other.fingerprint()
        {
            return false;
        }
        let same = compared_equal(self.node, other.node, Compared::Authored);
        if !same {
            self.differed.set(true);
            other.differed.set(true);
        }
        same
    }
}

/// Whether two trees show the same (C2-H-219). The file of a copy tells what it looks up, and no render decides here.
pub(super) fn equal<T: JsonTree + PartialEq>(a: &T, b: &T) -> bool {
    compared_equal(a, b, Compared::Scoped)
}

pub(super) fn compatible<T: JsonTree + PartialEq>(a: &T, b: &T) -> bool {
    a.field("type").and_then(T::string) == b.field("type").and_then(T::string)
        && compared_equal(a, b, Compared::Shape)
}

/// The definitions of one side, by type and key.
fn definitions<T: JsonTree + PartialEq>(base: &T) -> HashMap<(&str, &str), &T> {
    let mut found = HashMap::new();
    for node in base.field("children").and_then(T::items).unwrap_or(&[]) {
        let key = node.field("key").and_then(T::string).unwrap_or("");
        let ty = node.field("type").and_then(T::string).unwrap_or("");
        found.entry((ty, key)).or_insert(node);
    }
    found
}

/// Whether only a node with its key uses a definition of this type.
fn named(ty: &str) -> bool {
    matches!(ty, "link_reference_definition" | "footnote")
}

/// The definitions that differ between the two sides, by key; `None` when a definition that
/// applies without a key, such as an abbreviation, differs.
pub(super) struct ChangedDefinitions(Option<HashSet<String>>);

impl ChangedDefinitions {
    /// `included` are those of the included files.
    pub(super) fn between<T: JsonTree + PartialEq>(
        old_base: &T,
        next_base: &T,
        included: Self,
    ) -> Self {
        let (old, next) = (definitions(old_base), definitions(next_base));
        let Some(mut keys) = included.0 else {
            return included;
        };
        for &(ty, key) in old.keys().chain(next.keys()) {
            if old
                .get(&(ty, key))
                .zip(next.get(&(ty, key)))
                .is_some_and(|(a, b)| compared_equal(*a, *b, Compared::Resolved))
            {
                continue;
            }
            if !named(ty) {
                return Self(None);
            }
            keys.insert(key.to_string());
        }
        Self(Some(keys))
    }

    /// Those with a type and key in `changed`.
    pub(super) fn of<'k>(changed: impl Iterator<Item = (&'k str, &'k str)>) -> Self {
        let key = |(ty, key): (&str, &str)| named(ty).then(|| key.to_string());
        Self(changed.map(key).collect())
    }

    /// Whether an anchored pair may render differently through a changed definition.
    pub(super) fn used_by<T: JsonTree>(&self, old: &T, next: &T) -> bool {
        self.0
            .as_ref()
            .is_none_or(|keys| !keys.is_empty() && (names_key(old, keys) || names_key(next, keys)))
    }
}

fn names_key<T: JsonTree>(node: &T, keys: &HashSet<String>) -> bool {
    if node
        .field("key")
        .and_then(T::string)
        .is_some_and(|key| keys.contains(key))
    {
        return true;
    }
    if let Some(items) = node.items() {
        return items.iter().any(|item| names_key(item, keys));
    }
    node.entries()
        .is_some_and(|mut entries| entries.any(|(_, value)| names_key(value, keys)))
}

/// The `number` of each note reference below `node`, in document order; the content of an inline
/// note renders in the note list, not in place.
fn note_numbers<T: JsonTree>(node: &T, numbers: &mut Vec<i64>) {
    if let Some(items) = node.items() {
        for item in items {
            note_numbers(item, numbers);
        }
        return;
    }
    if matches!(
        node.field("type").and_then(T::string),
        Some("footnote_ref" | "inline_footnote")
    ) {
        numbers.extend(node.field("number").and_then(|v| v.view().as_i64()));
        return;
    }
    // A table writes its caption before rows; other captioned blocks write their body first.
    let table = node.field("type").and_then(T::string) == Some("table");
    if table && let Some(caption) = node.field("caption") {
        note_numbers(caption, numbers);
    }
    if let Some(body) = node.field("children") {
        note_numbers(body, numbers);
    }
    if let Some(entries) = node.entries() {
        for (key, value) in entries {
            if key != "children" && (!table || key != "caption") {
                note_numbers(value, numbers);
            }
        }
    }
}

/// A fragment numbers its note references from 1; each takes the number it has in the document
/// of `node` instead.
pub(super) fn number_notes<T: JsonTree>(node: &T, html: String) -> String {
    static NOTE_REF: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r##"<a ([^>]*?)href="#fn(\d+)"([^>]*\brole="doc-noteref"[^>]*)><sup>(\d+)</sup></a>"##,
        )
        .expect("fixed note reference regex")
    });
    if !html.contains("role=\"doc-noteref\"") {
        return html;
    }
    let mut numbers = Vec::new();
    note_numbers(node, &mut numbers);
    if numbers.is_empty() {
        return html;
    }
    let mut at = 0;
    NOTE_REF
        .replace_all(&html, |caps: &regex::Captures<'_>| {
            let number = numbers.get(at);
            at += 1;
            match number {
                Some(n) if caps[2] == caps[4] => format!(
                    r##"<a {}href="#fn{n}"{}><sup>{n}</sup></a>"##,
                    &caps[1], &caps[3]
                ),
                _ => caps[0].to_string(),
            }
        })
        .into_owned()
}

/// The tree a fragment renders from: the after tree, the old tree as render writes it, or the old
/// tree as a deleted region.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Source {
    Next,
    LiveOld,
    Deleted,
}

/// Whether two nodes differ in a result field, which C2-A-161 does not compare.
pub(super) fn results_differ<T: JsonTree + PartialEq>(a: &T, b: &T) -> bool {
    !compared_equal(a, b, Compared::Resolved)
}

fn same_rendered(before: &str, after: &str) -> bool {
    inert(before) == inert(after)
}

impl Diff<'_> {
    pub(super) fn source_fragment(&self, source: Source, node: &Value) -> Result<String, Error> {
        let doc = if source == Source::Next {
            self.next
        } else {
            self.old
        };
        self.fragment(doc, node, source == Source::Deleted)
    }

    /// `step` as a pair when it is anchored but `render` writes its two sides differently. Under a profile a pair that
    /// `render` writes the same is no change (C2-H-219).
    pub(super) fn settled<'s>(
        &self,
        step: Step<'s>,
        render: impl Fn(Source, &Value) -> Result<String, Error>,
    ) -> Result<Step<'s>, Error> {
        let (Some(old), Some(next)) = (step.old, step.next) else {
            return Ok(step);
        };
        if step.kind == Kind::Pair && self.next_hidden.is_none() {
            return Ok(step);
        }
        let same = step.kind == Kind::Same;
        let unchanged = same && !(results_differ(old, next) || self.changed.used_by(old, next))
            || same_rendered(
                &number_notes(old, render(Source::LiveOld, old)?),
                &number_notes(next, render(Source::Next, next)?),
            );
        let kind = if unchanged { Kind::Same } else { Kind::Pair };
        Ok(Step { kind, ..step })
    }

    /// An anchored inline: reuse the after render that tests an anchored pair.
    pub(super) fn same_inline(&self, step: Step<'_>) -> Result<String, Error> {
        let (Some(old), Some(next)) = (step.old, step.next) else {
            return Ok(String::new());
        };
        let after = self.inline_html(Source::Next, next)?;
        if !results_differ(old, next) && !self.changed.used_by(old, next) {
            self.add_notes(Kind::Same, &after.notes);
            return Ok(after.html);
        }
        let before = self.inline_html(Source::LiveOld, old)?;
        let same = |a: String, b: &str| {
            same_rendered(&number_notes(old, a), &number_notes(next, b.to_string()))
        };
        let same_html = same(before.html, &after.html);
        let same_notes = same(before.notes, &after.notes);
        if same_notes {
            self.add_notes(Kind::Same, &after.notes);
            if same_html {
                return Ok(after.html);
            }
        }
        let deleted = self.inline_html(Source::Deleted, old)?;
        if !same_notes {
            self.add_notes(Kind::Old, &deleted.notes);
            self.add_notes(Kind::New, &after.notes);
        }
        Ok(if same_html {
            after.html
        } else {
            marker(Kind::Old, &deleted.html) + &marker(Kind::New, &after.html)
        })
    }
}
