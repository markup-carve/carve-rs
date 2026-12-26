//! C2-W-088, C2-W-112: where the writer joins, drops or moves a node, the text behind it can read back as a construct
//! that the tree does not hold. Such a construct takes a backslash. Only a write with a loss is read here.

use super::extension::source_spelling;
use super::node::{attrs, classes, for_each_slot, key_values, pointer, s, text, ty};
use super::pairs::source_form;
use crate::api::Entry;
use crate::ast::ExtensionForm;
use crate::view::{Arr, V};
use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

#[path = "live_text_letters.rs"]
mod letters;
#[path = "live_text_places.rs"]
mod places;
use letters::{Letters, runs_of};
use places::{Finder, LinkMark, spelled_keys};

const DIV_FENCE: &str = ":::";
const CODE_FENCE: &str = "```";

/// Each round reads the whole source once, so the cost stays linear.
const ROUNDS: usize = 8;

/// How many letters tell two equal constructs apart.
const CONTEXT: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Attribute,
    Raw,
    Code,
    Target,
    /// The target of a reference, which its definition gives.
    Reference,
    Node,
}

/// The start and the end of a node in the source.
type Range = (usize, usize);

/// One thing the parse gave a meaning: an attribute, a raw value, a target, or a node of a type.
#[derive(Debug, Clone)]
struct Construct {
    key: String,
    part: Part,
    active: bool,
    ty: String,
    /// The nearest range around the node: its own, or that of a node above it (C2-A-158).
    range: Option<Range>,
    own_range: bool,
    /// The index of the node in document order.
    place: usize,
    /// The attributes of the node, one key each.
    attributes: Rc<[String]>,
    in_cell: bool,
    /// The first letters at and behind the node, which tell equal constructs apart.
    context: String,
    /// The last letters up to where the attributes of the node stand. They lead to the same place in the tree.
    trail: Rc<str>,
}

/// The constructs of a tree.
#[derive(Debug, Default)]
struct Constructs {
    found: Vec<Construct>,
    /// For each node whether a cell holds it and a break below it can split it over two lines of the row (C2-W-098).
    split: Vec<bool>,
    /// The sources that the writer copies, where no node above has one.
    sources: Vec<String>,
    /// The index of the node above the inline node that gave the last source, if no other node follows it.
    last_source: Option<usize>,
}

/// Types that give no construct of their own: text, breaks, the parts of a construct, and what the parse derives.
fn is_plain(ty: &str) -> bool {
    matches!(
        ty,
        "document"
            | "paragraph"
            | "text"
            | "soft_break"
            | "hard_break"
            | "non_breaking_space"
            | "smart_punctuation"
            | "comment"
            | "abbreviation"
            | "cell_paragraph"
            | "line"
            | "list"
            | "definition_list"
            | "table_head"
            | "table_body"
            | "table_foot"
            | "table_row"
            | "table_cell"
            | "table_column"
            | "caption"
            | "caption_number"
            | "citation"
            | "ruby_pair"
            | "section"
            | "small_caps"
            | "ruby"
    )
}

/// Types that act on the page or take content over: they weigh more than an element that only shows text.
fn is_active(ty: &str) -> bool {
    matches!(
        ty,
        "raw_block"
            | "include"
            | "directive"
            | "snippet_use"
            | "snippet_definition"
            | "frontmatter"
            | "link_reference_definition"
            | "admonition"
            | "div"
            | "footnote"
            | "abbreviation_def"
    ) || ty.ends_with("_extension")
}

/// The attributes of `node`, one key each.
fn attribute_keys(node: V<'_>) -> Vec<String> {
    let id = attrs(node).and_then(|attrs| s(attrs, "id"));
    let classes = classes(node)
        .into_iter()
        .flat_map(|name| {
            name.split(char::is_whitespace)
                .filter(|part| !part.is_empty())
        })
        .map(|name| format!(".{name}"));
    let values = key_values(node)
        .into_iter()
        .map(|(key, value)| verbatim_key(&format!("{key}="), value));
    let lang = s(node, "lang").map(|lang| format!(":{lang}"));
    classes
        // C2-W-050: a line feed in an id is written as a space.
        .chain(id.map(|id| format!("#{}", id.replace('\n', " "))))
        .chain(values)
        .chain(lang)
        .collect()
}

/// A verbatim value without what a line end or a blank line changes in it.
fn verbatim_key(kind: &str, value: &str) -> String {
    let value: String = value.chars().filter(|c| !c.is_whitespace()).collect();
    format!("{kind} {value}")
}

/// The key of a target. A reference that is not resolved has none, an image without a source an empty one.
fn target_key(node: V<'_>, ty: &str) -> Option<String> {
    let (kind, target) = match ty {
        "image" => {
            let source = s(node, "src").or_else(|| s(node, "key").is_none().then_some(""));
            ("image", source)
        }
        "link" | "autolink" | "link_reference_definition" => ("target", s(node, "href")),
        _ => return None,
    };
    target.map(|target| verbatim_key(kind, target))
}

/// What tells an active node from another one of its type.
fn name_of(node: V<'_>) -> String {
    ["name", "path", "kind", "href", "key"]
        .into_iter()
        .find_map(|field| s(node, field))
        .unwrap_or_default()
        .to_lowercase()
}

/// The authored source that the writer copies for `node`: it can hold constructs that no node of the tree stands for.
fn copied_source(node: V<'_>, ty: &str) -> Option<String> {
    if ty == "citation_group" {
        return s(node, "raw").map(str::to_string);
    }
    let source = node.get("source").filter(|_| ty.ends_with("_extension"))?;
    if source_form(source)? != ExtensionForm::Inline {
        return source_spelling(source);
    }
    let name = s(source, "name").unwrap_or_default();
    let body = s(source, "body").unwrap_or_default();
    Some(format!(":{name}[{body}]"))
}

/// What a walk shows on its way.
trait Watch {
    /// Sees each list of nodes.
    fn list(&mut self, _nodes: Arr<'_>) {}

    /// Sees each text, joined with those next to it, and each value, with the letters before it.
    fn value(&mut self, value: &str, before: &str);
}

/// How often texts spell each attribute, raw format and target.
#[derive(Debug, Default)]
struct Spelled(HashMap<String, usize>);

impl Spelled {
    fn count(&self, key: &str) -> usize {
        self.0.get(key).copied().unwrap_or_default()
    }
}

impl Watch for Spelled {
    fn value(&mut self, value: &str, _before: &str) {
        for (key, _) in spelled_keys(value) {
            *self.0.entry(key).or_default() += 1;
        }
    }
}

/// A node on the walk.
#[derive(Clone, Copy)]
struct Place<'t> {
    node: V<'t>,
    range: Option<Range>,
    /// The index of the node above.
    above: usize,
    /// Whether the writer copies the source of a node above.
    is_copied: bool,
    in_cell: bool,
    /// The index of the run of texts that the node starts.
    run: Option<usize>,
}

impl Constructs {
    /// The constructs below `root`.
    fn of(root: V<'_>, watch: &mut dyn Watch) -> Self {
        let mut constructs = Self::default();
        let mut above: Vec<Option<usize>> = Vec::new();
        let (mut letters, mut starts) = (Letters::default(), Vec::new());
        let mut runs: Vec<String> = Vec::new();
        let mut pending = vec![Place {
            node: root,
            range: None,
            above: 0,
            is_copied: false,
            in_cell: false,
            run: None,
        }];
        while let Some(place) = pending.pop() {
            let node = place.node;
            let index = above.len();
            above.push(place.in_cell.then_some(place.above));
            constructs.split.push(false);
            if matches!(ty(node), "hard_break" | "soft_break") {
                constructs.split_above(index, &above);
            }
            let range = node.offsets().or(place.range);
            let is_copied = place.is_copied || constructs.add_source(node, place.above);
            let in_cell = place.in_cell || ty(node) == "table_cell";
            letters.leave(Some(place.above), &mut constructs.found);
            let from = constructs.found.len();
            constructs.add(node, range, index, place.in_cell);
            let start = letters.len();
            starts.resize(constructs.found.len(), start);
            letters.enter(node, index, from..constructs.found.len());
            let run = place.run.and_then(|run| runs.get(run));
            let value = s(node, "value").filter(|_| ty(node) != "text");
            if let Some(value) = value.or(run.map(String::as_str)) {
                watch.value(value, &letters.before(start));
            }
            let first = pending.len();
            for_each_slot(node, false, &mut |nodes, _, _| {
                watch.list(nodes);
                let first_runs = runs_of(nodes, &mut runs);
                pending.extend(nodes.iter().zip(first_runs).map(|(node, run)| Place {
                    node,
                    range,
                    above: index,
                    is_copied,
                    in_cell,
                    run,
                }));
            });
            if let Some(below) = pending.get_mut(first..) {
                below.reverse();
            }
        }
        letters.leave(None, &mut constructs.found);
        for (construct, start) in constructs.found.iter_mut().zip(starts) {
            construct.context = letters.behind(start);
        }
        constructs
    }

    /// Adds the source that the writer copies for `node`, if it has one. Those of inline neighbors read as one.
    fn add_source(&mut self, node: V<'_>, above: usize) -> bool {
        let is_inline = ty(node) != "block_extension";
        let last = self.last_source.take();
        let Some(source) = copied_source(node, ty(node)) else {
            return false;
        };
        match self.sources.last_mut() {
            Some(joined) if is_inline && last == Some(above) => joined.push_str(&source),
            _ => self.sources.push(source),
        }
        self.last_source = is_inline.then_some(above);
        true
    }

    /// Marks the nodes of the cell above the break at `index`. `above` gives the node above each node in a cell.
    fn split_above(&mut self, index: usize, above: &[Option<usize>]) {
        let parent = |index: usize| above.get(index).copied().flatten();
        let mut next = parent(index);
        while let Some(at) = next
            && parent(at).is_some()
            && let Some(split) = self.split.get_mut(at)
            && !*split
        {
            *split = true;
            next = parent(at);
        }
    }

    /// Adds the constructs of `node` alone, which has the nearest range `range`.
    fn add(&mut self, node: V<'_>, range: Option<Range>, place: usize, in_cell: bool) {
        let ty = ty(node);
        let attributes: Rc<[String]> = attribute_keys(node).into();
        let mut add = |key: String, part: Part, active: bool| {
            self.found.push(Construct {
                key,
                part,
                active,
                ty: ty.to_string(),
                range,
                own_range: node.offsets().is_some(),
                place,
                attributes: Rc::clone(&attributes),
                in_cell,
                context: String::new(),
                trail: Rc::from(""),
            });
        };
        for key in attributes.iter() {
            add(key.clone(), Part::Attribute, true);
        }
        if let Some(key) = target_key(node, ty) {
            let is_reference = matches!(ty, "link" | "image") && s(node, "key").is_some();
            let part = if is_reference {
                Part::Reference
            } else {
                Part::Target
            };
            add(key, part, true);
        }
        if matches!(ty, "raw_inline" | "raw_block") {
            let kind = format!("raw {}", s(node, "format").unwrap_or_default());
            add(verbatim_key(&kind, text(node)), Part::Raw, true);
        }
        match ty {
            "raw_inline" => {}
            "code" => add(verbatim_key("code", text(node)), Part::Code, false),
            _ if is_plain(ty) => {}
            _ => {
                let active = is_active(ty);
                let key = if active {
                    verbatim_key(ty, &name_of(node))
                } else {
                    ty.to_string()
                };
                add(key, Part::Node, active);
            }
        }
    }
}

/// The constructs that `source` gives, or `None` where it does not parse.
fn read(source: &str, watch: &mut dyn Watch) -> Option<Constructs> {
    let arena = crate::Arena::for_input(source);
    let options = crate::RenderOptions::default();
    let (doc, _, _) = crate::prepare(source, &options, &arena, &mut Vec::new()).ok()?;
    Some(Constructs::of(V::Doc(arena.alloc(doc)), watch))
}

/// A mark that the texts and values of the tree hold.
#[derive(Debug, PartialEq, Eq, Hash)]
enum Mark {
    DivFence,
    CodeFenceInText,
    /// In a value of several lines, as a math span or a data cell.
    CodeFenceInValue,
    Footnote,
}

/// What the tree holds.
#[derive(Debug, Default)]
struct Expected {
    /// How often it holds each construct.
    counts: HashMap<String, usize>,
    /// The type of the node at each construct.
    typed: HashSet<(String, String)>,
    /// The letters at each construct.
    contexts: HashSet<(String, String)>,
    /// How often the texts spell each attribute, raw format and target.
    spelled: Spelled,
    /// The last letters before each construct.
    node_trails: HashSet<(Rc<str>, String)>,
    /// The last letters before each attribute, raw format and target that a text spells.
    text_trails: HashSet<(Rc<str>, String)>,
    /// The last letters up to the end of each code span of the tree.
    code_ends: HashSet<Rc<str>>,
    /// The last brackets of each copied source that ends in brackets.
    copied_tails: HashSet<String>,
    /// The code spans that the texts would read as.
    quoted: HashSet<String>,
    /// The constructs that the writer can write twice.
    split: HashSet<String>,
    marks: HashSet<Mark>,
    has_footnote: bool,
    /// How many code blocks the first source reads as.
    code_blocks: OnceCell<usize>,
    /// The values of the tree that the write reports. What they read as is part of that report.
    lost: String,
    reported: RefCell<HashMap<String, bool>>,
}

impl Watch for Expected {
    fn list(&mut self, nodes: Arr<'_>) {
        self.quote(nodes);
    }

    fn value(&mut self, value: &str, before: &str) {
        self.spelled.value(value, before);
        let (mut trail, mut from) = (before.to_string(), 0);
        for (key, at) in spelled_keys(value) {
            trail.push_str(value.get(from..at).unwrap_or_default());
            trail = letters::last(&trail);
            from = at;
            self.text_trails.insert((Rc::from(trail.as_str()), key));
        }
    }
}

impl Expected {
    fn of(doc: V<'_>, entries: &[Entry]) -> Self {
        let lost = entries
            .iter()
            .filter_map(|entry| lost_text(doc, entry.path.as_deref()?));
        let mut expected = Self {
            lost: lost.collect::<Vec<_>>().join("\n"),
            ..Self::default()
        };
        let mut found = Constructs::of(doc, &mut expected);
        let copied = std::mem::take(&mut found.sources);
        expected.add(found);
        for source in copied {
            if let Some(found) = read(&source, &mut expected) {
                expected.add(found);
            }
            if source.ends_with(']')
                && let Some(tail) = source.rfind('[').and_then(|at| source.get(at..))
            {
                expected.copied_tails.insert(tail.to_string());
            }
        }
        expected
    }

    fn add(&mut self, Constructs { found, split, .. }: Constructs) {
        for Construct {
            key,
            part,
            ty,
            place,
            context,
            trail,
            ..
        } in found
        {
            if split.get(place) == Some(&true) {
                self.split.insert(key.clone());
            }
            self.has_footnote |= ty == "footnote";
            self.typed.insert((ty, key.clone()));
            self.contexts.insert((context, key.clone()));
            if part == Part::Code {
                self.code_ends.insert(Rc::clone(&trail));
            }
            self.node_trails.insert((trail, key.clone()));
            *self.counts.entry(key).or_default() += 1;
        }
    }

    /// Notes what stands between two backtick runs of one length in the texts of `nodes`, and which marks they hold.
    fn quote(&mut self, nodes: Arr<'_>) {
        let mut joined = String::new();
        for node in nodes {
            let value = s(node, "value").unwrap_or_default();
            self.mark(Mark::DivFence, value.contains(DIV_FENCE));
            if ty(node) == "text" {
                joined.push_str(value);
            } else {
                self.mark(Mark::CodeFenceInValue, value.contains(CODE_FENCE));
            }
        }
        self.mark(Mark::DivFence, joined.contains(DIV_FENCE));
        self.mark(Mark::CodeFenceInText, joined.contains(CODE_FENCE));
        self.mark(Mark::Footnote, joined.contains('^'));
        let runs = places::backtick_runs(&joined);
        for pair in runs.windows(2) {
            if let [(at, length), (close, other)] = *pair
                && length == other
                && let Some(value) = joined.get(at + length..close)
            {
                self.quoted.insert(verbatim_key("code", value));
            }
        }
    }

    fn mark(&mut self, mark: Mark, is_there: bool) {
        if is_there {
            self.marks.insert(mark);
        }
    }

    fn count(&self, key: &str) -> usize {
        self.counts.get(key).copied().unwrap_or_default()
    }

    /// Whether a backslash can take `construct` back. A code span with another value is mostly one that the writer
    /// joined, a div can stand at a fence of the writer, a term where the writer splits a list, and a reference where a
    /// footnote lost its body.
    fn comes_from_text(&self, construct: &Construct) -> bool {
        if construct.in_cell && self.split.contains(&construct.key) {
            return false;
        }
        match construct.part {
            // A span that ends where one of the tree ends is that one, or one that the writer joined.
            Part::Code => {
                self.quoted.contains(&construct.key) && !self.code_ends.contains(&construct.trail)
            }
            Part::Node => match construct.ty.as_str() {
                "definition_term" => self.count(&construct.key) == 0,
                "div" => self.marks.contains(&Mark::DivFence),
                "footnote_ref" => self.marks.contains(&Mark::Footnote) || !self.has_footnote,
                _ => true,
            },
            Part::Attribute | Part::Raw | Part::Target | Part::Reference => true,
        }
    }

    /// Whether the element `construct` of `source` is known: it stands in a reported value, or in the place of a node
    /// with its attributes.
    fn is_reported(&self, construct: &Construct, source: &str) -> bool {
        if construct
            .attributes
            .iter()
            .any(|key| self.counts.contains_key(key))
        {
            return true;
        }
        let spelling = construct
            .range
            .and_then(|(start, end)| source.get(start..end));
        spelling.map(unescaped).is_some_and(|text| {
            let mut reported = self.reported.borrow_mut();
            *reported
                .entry(text)
                .or_insert_with_key(|text| self.lost.contains(text.as_str()))
        })
    }

    /// The constructs of `found` that the tree does not hold, and how many of the tree `found` lacks.
    fn compare(
        &self,
        found: Vec<Construct>,
        in_texts: &Spelled,
        source: &str,
    ) -> (Vec<Construct>, usize) {
        let mut by_key: HashMap<String, Vec<Construct>> = HashMap::new();
        for construct in found.into_iter().filter(|c| c.part != Part::Reference) {
            by_key
                .entry(construct.key.clone())
                .or_default()
                .push(construct);
        }
        self.code_blocks
            .get_or_init(|| by_key.get("code_block").map_or(0, Vec::len));
        let lacks = |(key, &wanted): (&String, &usize)| {
            wanted.saturating_sub(by_key.get(key).map_or(0, Vec::len))
        };
        let missing = self.counts.iter().map(lacks).sum();
        let live = by_key
            .into_iter()
            .flat_map(|(key, same)| self.surplus(&key, same, in_texts));
        let is_live =
            |c: &Construct| self.comes_from_text(c) && (c.active || !self.is_reported(c, source));
        (live.filter(is_live).collect(), missing)
    }

    /// How many constructs of `key` can stay. A fence in a math span gives a code block that stays; an escape gives none.
    fn allowed(&self, key: &str) -> usize {
        let is_fenced = key == "code_block"
            && self.marks.contains(&Mark::CodeFenceInValue)
            && !self.marks.contains(&Mark::CodeFenceInText);
        let first = self.code_blocks.get().copied().filter(|_| is_fenced);
        self.count(key).max(first.unwrap_or_default())
    }

    /// The constructs of `same` that a text of the tree spells, where the texts of the source spell fewer: the node of
    /// the tree that holds the same one can be lost. The letters before a construct tell which it is.
    fn spelled_of(&self, key: &str, same: &[Construct], in_texts: &Spelled) -> Vec<Construct> {
        let is_raw = same.first().is_some_and(|c| c.part == Part::Raw);
        let spelling = if is_raw { raw_spelling(key) } else { key };
        let lacking = self
            .spelled
            .count(spelling)
            .saturating_sub(in_texts.count(spelling));
        if lacking == 0 {
            return Vec::new();
        }
        let is_at = |trails: &HashSet<(Rc<str>, String)>, c: &Construct, key: &str| {
            trails.contains(&(Rc::clone(&c.trail), key.to_string()))
        };
        let mut unknown: Vec<Construct> = same
            .iter()
            .filter(|c| !is_at(&self.node_trails, c, key))
            .cloned()
            .collect();
        let is_spelled = |c: &Construct| is_at(&self.text_trails, c, spelling);
        if !is_raw || unknown.iter().any(is_spelled) {
            unknown.retain(is_spelled);
            return unknown;
        }
        // A lost raw node leaves its format in the text, so other letters lead to the next one.
        unknown.split_off(unknown.len().saturating_sub(lacking))
    }

    fn surplus(&self, key: &str, mut same: Vec<Construct>, in_texts: &Spelled) -> Vec<Construct> {
        let wanted = self.allowed(key);
        if wanted == 0 {
            return same;
        }
        let spelled = self.spelled_of(key, &same, in_texts);
        if same.len() <= wanted || !spelled.is_empty() {
            return spelled;
        }
        // The same construct stands in the tree too: the one at another type of node is the new one, else the one
        // before other letters, else the last one.
        let is_elsewhere = |c: &Construct| !self.typed.contains(&(c.ty.clone(), c.key.clone()));
        if same.iter().any(is_elsewhere) {
            same.retain(is_elsewhere);
            return same;
        }
        same.sort_by_key(|c| !self.contexts.contains(&(c.context.clone(), c.key.clone())));
        same.split_off(wanted)
    }
}

/// A source with the constructs it gives that the tree does not hold.
#[derive(Debug, Clone)]
struct Reading {
    source: String,
    live: Vec<Construct>,
    /// How many of them act on the page.
    active: usize,
    /// How many constructs of the tree it does not give.
    missing: usize,
}

impl Reading {
    fn of(source: String, expected: &Expected) -> Option<Self> {
        let mut in_texts = Spelled::default();
        let found = read(&source, &mut in_texts)?.found;
        let (live, missing) = expected.compare(found, &in_texts, &source);
        let active = live.iter().filter(|c| c.active).count();
        Some(Self {
            source,
            live,
            active,
            missing,
        })
    }

    fn is_safer_than(&self, other: &Self) -> bool {
        let rank = |r: &Self| (r.active, r.live.len(), r.missing);
        rank(self) < rank(other)
    }

    /// The reading with a backslash at the constructs that `chosen` takes, or `None` where none of them takes one.
    fn escaped(&self, expected: &Expected, only_active: bool, mark: LinkMark) -> Option<Self> {
        let mut finder = Finder::new(&self.source, mark, &expected.copied_tails);
        let chosen = self.live.iter().filter(|c| c.active || !only_active);
        let places = chosen
            .flat_map(|c| finder.places(c, expected.count(&c.key)))
            .collect();
        Self::of(places::with_backslashes(&self.source, places)?, expected)
    }

    /// The reading with a backslash at each opener in the paragraphs of its active constructs: brackets that nest deeper
    /// than a parse reads only show once those above them are escaped.
    fn blanket(&self, expected: &Expected) -> Option<Self> {
        let active = self.live.iter().filter(|c| c.active);
        let starts = active.filter_map(|c| Some(c.range?.0)).collect();
        let places = places::openers(&self.source, starts);
        Self::of(places::with_backslashes(&self.source, places)?, expected)
    }

    /// The safest of the ways to escape the reading.
    fn next(&self, expected: &Expected) -> Option<Self> {
        let marks: &[LinkMark] = if self.live.iter().any(|c| c.ty == "image") {
            &[LinkMark::Open, LinkMark::Close, LinkMark::Bang]
        } else {
            &[LinkMark::Open, LinkMark::Close]
        };
        let mut best: Option<Self> = None;
        for only_active in [false, true] {
            if only_active && self.active == self.live.len() {
                break;
            }
            for mark in marks {
                if let Some(next) = self.escaped(expected, only_active, *mark)
                    && best.as_ref().is_none_or(|best| next.is_safer_than(best))
                {
                    best = Some(next);
                }
            }
        }
        best
    }
}

/// `value` without the backslashes and blanks that its spelling can add.
pub(super) fn unescaped(value: &str) -> String {
    value
        .chars()
        .filter(|c| *c != '\\' && !c.is_whitespace())
        .collect()
}

/// `raw html` of the key `raw html <b>`.
fn raw_spelling(key: &str) -> &str {
    let format = key.match_indices(' ').nth(1);
    format.map_or(key, |(end, _)| key.get(..end).unwrap_or(key))
}

/// The value or the key of a node that a loss at `path` reports. A text that lost a line feed keeps its escapes.
fn lost_text(doc: V<'_>, path: &str) -> Option<String> {
    let lost = pointer(doc, path)?;
    let text = match path.strip_suffix("/value") {
        Some(host) => lost.as_str().filter(|value| {
            !value.contains('\n') || pointer(doc, host).is_some_and(|host| ty(host) != "text")
        }),
        None => s(lost, "key").filter(|_| s(lost, "type").is_some()),
    };
    text.map(unescaped)
}

/// `source`, written from `doc` with the losses `entries`, where no text or value reads back as a construct that `doc`
/// does not hold. A write without a loss reads back as its tree and stays as it is.
pub(crate) fn without_live_text(doc: V<'_>, source: String, entries: &[Entry]) -> String {
    if entries.is_empty() {
        return source;
    }
    let expected = Expected::of(doc, entries);
    let Some(mut reading) = Reading::of(source.clone(), &expected) else {
        return source;
    };
    let mut best = reading.clone();
    // An escaped construct can uncover another one, so a round that gains nothing is followed by one more.
    let mut idle = 0;
    for _ in 0..ROUNDS {
        if idle == 2 || best.live.is_empty() {
            break;
        }
        let Some(next) = reading.next(&expected) else {
            break;
        };
        idle += 1;
        if next.is_safer_than(&best) {
            best = next.clone();
            idle = 0;
        }
        reading = next;
    }
    if best.active > 0
        && let Some(blanket) = best.blanket(&expected)
        && blanket.is_safer_than(&best)
    {
        best = blanket;
    }
    best.source
}
