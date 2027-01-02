//! What two nodes compare as (C2-A-161, C2-H-220), and anchored steps whose renders still differ:
//! a reference link whose definition changed stays the same only while its renders agree.

use super::fragment_context::names_target;
use super::includes::{expanded_includes, in_place, included_blocks, is_include};
use super::{Diff, Error, Kind, Step, Value, inert, marker};
use crate::resolve::files::COPY_FILE;
use crate::resolve::fragment::Facts;
use crate::snippet::expand::fragment::{FIELD as CARRIER, is_host_field};
use crate::view::JsonTree;
use std::cell::{Cell, OnceCell};
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::sync::LazyLock;

/// Fields considered when matching authored nodes and their rendered form.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Compared {
    Authored,
    /// The authored fields, with the blocks of an expanded include apart from those around it.
    Apart,
    /// The authored fields, with an include as its directive.
    Directives,
    Shape,
    Resolved,
}

/// Whether `node` is an expanded include whose blocks stand in its place.
fn expands<T: JsonTree>(node: &T, compared: Compared) -> bool {
    !matches!(compared, Compared::Apart | Compared::Directives) && included_blocks(node).is_some()
}

/// Two block lists of which one holds an expanded include at its start.
fn blocks_equal<T: JsonTree + PartialEq>(left: &[T], right: &[T], compared: Compared) -> bool {
    let (mut left, mut right) = (in_place(left), in_place(right));
    loop {
        match (left.next(), right.next()) {
            (None, None) => return true,
            (Some(a), Some(b)) if compared_equal(a, b, compared) => {}
            _ => return false,
        }
    }
}

/// Whether `data` holds only the numbers of files, which count the includes of one side.
fn only_files<T: JsonTree>(data: &T) -> bool {
    let mut keys = data.entries().into_iter().flatten().map(|(key, _)| key);
    keys.next() == Some(COPY_FILE) && keys.next().is_none()
}

fn included<T: JsonTree>(node: &T, key: &str, compared: Compared) -> bool {
    if matches!(
        key,
        "pos" | "segments" | "srcByteLength" | "generatedId" | CARRIER
    ) {
        return false;
    }
    // Another number can mean another file, so the renders of the two decide then.
    if matches!(compared, Compared::Authored | Compared::Shape)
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
        .take_while(|(x, y)| {
            // An expanded include is compared below only: twice at each level would double the work per level.
            let include = is_include(*x);
            !(include && expands(*x, compared))
                && compared_equal(*x, *y, compared)
                && !(include && expands(*y, compared))
        })
        .count();
    if same == left.len() && same == right.len() {
        return true;
    }
    let includes = |nodes: &[T]| nodes.get(same).is_some_and(|node| expands(node, compared));
    if includes(left) || includes(right) {
        return blocks_equal(&left[same..], &right[same..], compared);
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
    if compared == Compared::Apart {
        match (included_blocks(a), included_blocks(b)) {
            (None, None) => {}
            (Some(left), Some(right)) => return lists_equal(left, right, compared),
            _ => return false,
        }
    }
    let node = a.field("type").and_then(T::string).is_some();
    let fields = entries_equal(a, b, compared, |key, left, right| {
        if !(node && is_host_field(key)) {
            return compared_equal(left, right, compared);
        }
        // A renderer can read every name in a host value. Only the files of `data` are not from the host.
        let files = |data: &T| key == "data" && data.field(COPY_FILE).is_some();
        if files(left) || files(right) {
            return entries_equal(left, right, compared, |_, x, y| x == y).unwrap_or(false);
        }
        left == right
    });
    fields.unwrap_or_else(|| a == b)
}

/// Whether the compared entries of two objects are equal by `same`; `None` where one is no object.
fn entries_equal<T: JsonTree>(
    a: &T,
    b: &T,
    compared: Compared,
    same: impl Fn(&str, &T, &T) -> bool,
) -> Option<bool> {
    let mut left = a.entries()?.filter(|(key, _)| included(a, key, compared));
    let mut right = b.entries()?.filter(|(key, _)| included(b, key, compared));
    loop {
        match (left.next(), right.next()) {
            (None, None) => return Some(true),
            (Some((lk, lv)), Some((rk, rv))) if lk == rk && same(lk, lv, rv) => {}
            _ => return Some(false),
        }
    }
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

pub(super) fn address<T: JsonTree>(node: &T) -> usize {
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

fn hash_list<T: JsonTree>(items: &[T], hasher: &mut impl Hasher, seen: &mut dyn FnMut(&T, u64)) {
    4u8.hash(hasher);
    if items.iter().any(|item| expands(item, Compared::Authored)) {
        for block in in_place(items) {
            8u8.hash(hasher);
            let fingerprint = authored_fingerprint(block, seen);
            seen(block, fingerprint);
            fingerprint.hash(hasher);
        }
        9u8.hash(hasher);
        return;
    }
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
}

fn hash_authored<T: JsonTree>(node: &T, hasher: &mut impl Hasher, seen: &mut dyn FnMut(&T, u64)) {
    if let Some(items) = node.items() {
        hash_list(items, hasher, seen);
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

/// Whether nothing differs that the render shows. `includes` tells whether the profile writes the blocks of an include.
pub(super) fn equal<T: JsonTree + PartialEq>(a: &T, b: &T, includes: bool) -> bool {
    let compared = if includes {
        Compared::Apart
    } else {
        Compared::Directives
    };
    compared_equal(a, b, compared)
}

pub(super) fn compatible<T: JsonTree + PartialEq>(a: &T, b: &T) -> bool {
    a.field("type").and_then(T::string) == b.field("type").and_then(T::string)
        && compared_equal(a, b, Compared::Shape)
}

/// A definition of one side: the place of its file among the files, its type and its key.
type Definition<'a> = (usize, &'a str, &'a str);

/// The definitions of one side, those of the document in file 0.
fn definitions<T: JsonTree>(tree: &T, has_files: bool) -> HashMap<Definition<'_>, &T> {
    let mut found = HashMap::new();
    let included = has_files.then(|| expanded_includes(tree));
    let holders = std::iter::once(tree).chain(included.into_iter().flatten());
    for (file, holder) in holders.enumerate() {
        let blocks = holder.field("children").and_then(T::items);
        for node in blocks
            .into_iter()
            .flatten()
            .filter(|node| names_target(*node))
        {
            let text = |key| node.field(key).and_then(T::string).unwrap_or("");
            found
                .entry((file, text("type"), text("key")))
                .or_insert(node);
        }
    }
    found
}

/// What a use reads from elsewhere in the document and what differs there between the two sides.
pub(super) struct ChangedDefinitions {
    /// The keys of the definitions; `None` when one that applies without a key, such as an abbreviation, differs.
    keys: Option<HashSet<String>>,
    /// The ids of the targets that a cross-reference writes another text for.
    targets: HashSet<String>,
}

impl ChangedDefinitions {
    pub(super) fn between<T: JsonTree + PartialEq>(
        trees: [&T; 2],
        has_files: bool,
        facts: [&Option<Rc<Facts>>; 2],
    ) -> Self {
        let targets = match facts {
            [Some(old), Some(next)] => old.other_texts(next),
            _ => HashSet::new(),
        };
        Self {
            keys: changed_keys(trees, has_files),
            targets,
        }
    }

    /// Whether an anchored pair may render differently through a changed definition or target.
    pub(super) fn used_by<T: JsonTree>(&self, old: &T, next: &T) -> bool {
        let Some(keys) = &self.keys else { return true };
        let any = !keys.is_empty() || !self.targets.is_empty();
        any && (self.named_in(old, keys) || self.named_in(next, keys))
    }

    fn named_in<T: JsonTree>(&self, node: &T, keys: &HashSet<String>) -> bool {
        let text = |field| node.field(field).and_then(T::string);
        let target = || text("href").and_then(|href| href.strip_prefix('#'));
        // A supplied tree can lack the result of the resolution.
        let other_text = || match target() {
            Some(id) => self.targets.contains(id),
            None => !self.targets.is_empty(),
        };
        if text("key").is_some_and(|key| keys.contains(key))
            || text("type") == Some("xref") && other_text()
        {
            return true;
        }
        if let Some(items) = node.items() {
            return items.iter().any(|item| self.named_in(item, keys));
        }
        node.entries()
            .is_some_and(|mut entries| entries.any(|(_, value)| self.named_in(value, keys)))
    }
}

fn changed_keys<T: JsonTree + PartialEq>(
    trees: [&T; 2],
    has_files: bool,
) -> Option<HashSet<String>> {
    let [old, next] = trees.map(|tree| definitions(tree, has_files));
    let mut keys = HashSet::new();
    for at @ (_, ty, key) in old.keys().chain(next.keys()) {
        if old
            .get(at)
            .zip(next.get(at))
            .is_some_and(|(a, b)| compared_equal(*a, *b, Compared::Resolved))
        {
            continue;
        }
        if !matches!(*ty, "link_reference_definition" | "footnote") {
            return None;
        }
        keys.insert(key.to_string());
    }
    Some(keys)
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

pub(super) fn same_rendered(before: &str, after: &str) -> bool {
    inert(before) == inert(after)
}

impl Diff<'_> {
    /// Whether an anchored pair may render differently: through a changed definition, in another file, or as a copy
    /// from a file at another place.
    pub(super) fn reads_change<T: JsonTree>(&self, old: &T, next: &T) -> bool {
        self.changed.used_by(old, next)
            || self
                .scopes
                .differ([&self.old_side.files, &self.next_side.files], [old, next])
            || self.old_side.places(old) != self.next_side.places(next)
    }

    /// Whether the renders of an anchored pair have to be compared.
    pub(super) fn may_differ<T: JsonTree + PartialEq>(&self, old: &T, next: &T) -> bool {
        results_differ(old, next) || self.reads_change(old, next)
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
        if step.kind == Kind::Pair && self.next_side.hidden.is_none() {
            return Ok(step);
        }
        if self.is_deep(next) {
            return Ok(Step {
                kind: Kind::Pair,
                ..step
            });
        }
        let same = step.kind == Kind::Same;
        let unchanged = same && !self.may_differ(old, next)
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
        if !self.may_differ(old, next) {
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
