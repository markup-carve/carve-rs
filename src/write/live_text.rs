//! C2-W-088, C2-W-112: where the writer joins, drops or moves a node, the text behind it can read back as a construct
//! that the tree does not hold. Such a construct takes a backslash. Only a write with a loss is read here.

use super::extension::source_spelling;
use super::node::{attrs, classes, for_each_slot, key_values, pointer, s, text, ty};
use super::pairs::source_form;
use super::written_letters::{LetterCount, OwnLetters};
use crate::api::Entry;
use crate::ast::ExtensionForm;
use crate::chars::fold_label;
use crate::view::{Arr, V};
use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

#[path = "live_text_copied.rs"]
mod copied;
#[path = "live_text_letters.rs"]
mod letters;
#[path = "live_text_losses.rs"]
mod losses;
#[path = "live_text_marks.rs"]
mod marks;
#[path = "live_text_order.rs"]
mod order;
#[path = "live_text_places.rs"]
mod places;
#[path = "live_text_raw.rs"]
mod raw;
#[path = "live_text_reading.rs"]
mod reading;
#[path = "live_text_surplus.rs"]
mod surplus;
#[path = "live_text_taken.rs"]
mod taken;
use copied::{Copied, CopiedSource, Core};
use letters::{Letters, Reads, add_runs};
use losses::{Host, Losses, is_flattened};
use marks::Spot;
use order::Order;
pub(super) use raw::all_text;
use reading::Reading;
use surplus::pointer_of;
use taken::TakenLines;

const DIV_FENCE: &str = ":::";
const CODE_FENCE: &str = "```";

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
    /// The key of a reference or a definition, at the node itself.
    label: Option<String>,
    /// The attributes of the node, one key each.
    attributes: Rc<[String]>,
    in_cell: bool,
    /// The first letters at and behind the node, which tell equal constructs apart.
    context: String,
    /// The last letters up to where the attributes of the node stand. They lead to the same place in the tree.
    trail: Rc<str>,
    /// The index of the nearest core extension above the node.
    core: Option<usize>,
    origin: Origin,
}

/// Where the source of a construct comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Origin {
    Written,
    /// The writer copied it, so it takes no backslash.
    Copied,
}

impl Construct {
    /// Whether it is a link or an image that names a definition.
    fn is_reference(&self) -> bool {
        self.label.is_some() && matches!(self.ty.as_str(), "link" | "image")
    }
}

/// `raw html` of the key `raw html <b>`, of which a text only spells the format.
fn spelling_of(construct: &Construct) -> &str {
    let key = construct.key.as_str();
    let format = (construct.part == Part::Raw).then(|| key.match_indices(' ').nth(1));
    let end = format.flatten().map_or(key.len(), |(end, _)| end);
    key.get(..end).unwrap_or(key)
}

/// The constructs of a tree.
#[derive(Debug, Default)]
struct Constructs {
    found: Vec<Construct>,
    spots: Vec<Spot>,
    /// For each node whether a cell holds it and a break below it can split it over two lines of the row (C2-W-098).
    split: Vec<bool>,
    /// The sources that the writer copies, where no node above has one.
    sources: Vec<CopiedSource>,
    core: Vec<Core>,
    /// The last one that the walk has not left.
    open_core: Option<usize>,
    /// The index of the node above the inline node that gave the last source, if no other node follows it.
    last_source: Option<usize>,
    order: Order,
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
}

/// A walk that shows nothing.
struct Unwatched;

impl Watch for Unwatched {}

/// A node on the walk.
#[derive(Clone, Copy)]
struct Place<'t> {
    node: V<'t>,
    range: Option<Range>,
    /// The index of the node above.
    above: usize,
    /// Whether the writer copies the source of a node above.
    is_copied: bool,
    host: Host,
    reads: Reads,
    /// The slot that the node stands in, unless it is one of the children.
    slot: Option<usize>,
    /// Whether the write names a loss of the node or of one above it.
    is_reported: bool,
    /// Where the first of the nodes beside it starts.
    slot_start: Option<usize>,
    /// The index of the nearest core extension above.
    core: Option<usize>,
    is_in_citation: bool,
}

impl<'t> Place<'t> {
    const fn root(node: V<'t>) -> Self {
        Self {
            node,
            range: None,
            above: 0,
            is_copied: false,
            host: Host::Block,
            reads: Reads::Node,
            slot: None,
            is_reported: false,
            slot_start: None,
            core: None,
            is_in_citation: false,
        }
    }

    /// Whether the writer copies the body of the node, and none of its slots, and how the node reads.
    fn reads_body(&self, is_source: bool, only: Option<&str>) -> (bool, Reads) {
        let is_body = is_source && ty(self.node) == "inline_extension" && only.is_none();
        (is_body, if is_body { Reads::Body } else { self.reads })
    }

    /// The letters that the source holds for the node. It holds none where the writer spells `only` one slot, and those of
    /// a citation stand in the source of its group.
    fn own_letters(&self, only: Option<&str>) -> OwnLetters {
        if self.is_in_citation || only.is_some() {
            return OwnLetters::default();
        }
        OwnLetters::of(self.node)
    }
}

impl Constructs {
    /// The constructs below `root`, whose write reports `losses`. The letters `behind` stand behind it.
    fn of(root: V<'_>, losses: &Losses, behind: &[char], watch: &mut dyn Watch) -> Self {
        let mut constructs = Self::default();
        let mut above: Vec<Option<usize>> = Vec::new();
        let (mut letters, mut starts) = (Letters::default(), Vec::new());
        let mut runs: Vec<String> = Vec::new();
        let (mut taken_lines, mut written) = (TakenLines::default(), LetterCount::default());
        let mut pending = vec![Place::root(root)];
        while let Some(place) = pending.pop() {
            let node = place.node;
            let index = above.len();
            constructs.end_cores(place.core, letters.order.len());
            let in_cell = place.host == Host::Cell;
            above.push(in_cell.then_some(place.above));
            constructs.split.push(false);
            if matches!(ty(node), "hard_break" | "soft_break") {
                constructs.split_above(index, &above);
            }
            let range = node.offsets().or(place.range);
            let mut spot = Spot::new(node, place.above, range, place.slot_start);
            let only = losses.only_slot(node);
            let written_place = written.enter(index, place.above, place.own_letters(only));
            let is_source = !place.is_copied && constructs.add_source(node, place.above, losses);
            let is_copied = place.is_copied || is_source;
            let (is_body, reads) = place.reads_body(is_source, only);
            letters.leave(Some(place.above), &mut constructs.found);
            let from = constructs.found.len();
            constructs.add(node, range, index, (in_cell, place.core));
            let start = letters.order.len();
            starts.resize(constructs.found.len(), start);
            let own = (from..constructs.found.len(), constructs.found.as_slice());
            let taken = taken_lines.read(&place, losses);
            letters.enter(node, (index, place.slot), (reads, &runs), own, taken);
            constructs.end_source(is_source, letters.order.len(), written_place);
            let first = pending.len();
            let is_reported = place.is_reported || losses.has(node);
            let is_inline = place.host != Host::Block;
            let host = place.host.below(ty(node));
            let core = Core::of(node, place.core, letters.order.len(), written_place);
            let core = constructs.add_core(core, place.core);
            let is_in_citation = place.is_in_citation || ty(node) == "citation_group";
            for_each_slot(node, is_inline, &mut |nodes, name, _| {
                if nodes.is_empty() || is_body || only.is_some_and(|only| only != name) {
                    return;
                }
                watch.list(nodes);
                let is_apart = name != "children" && !is_inline && !is_flattened(ty(node));
                let is_losable = is_reported || losses.has_field(node, name);
                let slot = is_apart.then(|| letters.order.add_slot(is_losable));
                let reads = add_runs(nodes, losses, &mut runs);
                let slot_start = nodes.first().and_then(V::offsets).map(|(start, _)| start);
                pending.extend(nodes.iter().zip(reads).map(|(node, reads)| Place {
                    node,
                    range,
                    above: index,
                    is_copied,
                    host,
                    reads,
                    slot,
                    is_reported,
                    slot_start,
                    core,
                    is_in_citation,
                }));
            });
            if let Some(below) = pending.get_mut(first..).filter(|below| !below.is_empty()) {
                below.reverse();
                spot.holds_nodes();
            }
            constructs.spots.push(spot);
        }
        constructs.end_cores(None, letters.order.len());
        letters.leave(None, &mut constructs.found);
        letters.order.add(behind.iter().copied());
        for (construct, start) in constructs.found.iter_mut().zip(starts) {
            construct.context = letters.behind(start);
        }
        constructs.order = letters.order;
        constructs
    }

    /// Adds the source that the writer copies for `node`, if it has one. Those of inline neighbors read as one.
    fn add_source(&mut self, node: V<'_>, above: usize, losses: &Losses) -> bool {
        let is_inline = ty(node) != "block_extension";
        let last = self.last_source.take();
        let Some(text) = copied_source(node, ty(node)) else {
            return false;
        };
        let is_lost = ty(node) == "inline_extension" && losses.has(node);
        match self.sources.last_mut() {
            Some(joined) if is_inline && last == Some(above) && joined.is_lost == is_lost => {
                joined.text.push_str(&text);
            }
            _ => self.sources.push(CopiedSource {
                text,
                is_inline,
                is_lost,
                end: 0,
                place: 0,
            }),
        }
        self.last_source = is_inline.then_some(above);
        true
    }

    /// Notes that `count` letters stand up to the end of the last source, if the node there `is_source`, and its `place`.
    fn end_source(&mut self, is_source: bool, count: usize, place: usize) {
        if let Some(source) = self.sources.last_mut().filter(|_| is_source) {
            source.end = count;
            source.place = place;
        }
    }

    /// Adds `core`, if the node is one, and gives the index of the nearest one for the nodes below it.
    fn add_core(&mut self, core: Option<Core>, above: Option<usize>) -> Option<usize> {
        let Some(core) = core else {
            return above;
        };
        self.core.push(core);
        self.open_core = Some(self.core.len() - 1);
        self.open_core
    }

    /// Ends the open core extensions up to `above`, the nearest one above the next node, behind `count` letters.
    fn end_cores(&mut self, above: Option<usize>, count: usize) {
        while self.open_core != above
            && let Some(core) = self.open_core.and_then(|at| self.core.get_mut(at))
        {
            core.letters.end = count;
            self.open_core = core.above;
        }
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
    fn add(
        &mut self,
        node: V<'_>,
        range: Option<Range>,
        place: usize,
        (in_cell, core): (bool, Option<usize>),
    ) {
        let ty = ty(node);
        let attributes: Rc<[String]> = attribute_keys(node).into();
        let labeled = matches!(ty, "link" | "image" | "link_reference_definition");
        let label = s(node, "key").filter(|_| labeled).map(fold_label);
        let mut add = |key: String, part: Part, active: bool| {
            self.found.push(Construct {
                label: label.clone().filter(|_| part == Part::Node),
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
                core,
                origin: Origin::Written,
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

/// The constructs that `source` gives in front of the letters `behind`, or `None` where it does not parse.
fn read(source: &str, behind: &[char], watch: &mut dyn Watch) -> Option<Constructs> {
    let arena = crate::Arena::for_input(source);
    let options = crate::RenderOptions::default();
    let (doc, _, _) = crate::prepare(source, &options, &arena, &mut Vec::new()).ok()?;
    Some(Constructs::of(
        V::Doc(arena.alloc(doc)),
        &Losses::default(),
        behind,
        watch,
    ))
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
    /// How often its nodes point at each thing.
    pointers: HashMap<String, usize>,
    /// The keys of its link definitions.
    definitions: HashSet<String>,
    order: Order,
    copied: Copied,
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
    reported: RefCell<HashMap<String, HashSet<Beside>>>,
}

impl Watch for Expected {
    fn list(&mut self, nodes: Arr<'_>) {
        self.quote(nodes);
    }
}

impl Expected {
    /// What `doc` holds, whose write gave `source` and reports `entries`.
    fn of(doc: V<'_>, source: &str, entries: &[Entry]) -> Self {
        let lost = entries
            .iter()
            .filter_map(|entry| lost_text(doc, entry.path.as_deref()?));
        let mut expected = Self {
            lost: lost.collect::<Vec<_>>().join("\n"),
            ..Self::default()
        };
        let mut found = Constructs::of(doc, &Losses::of(doc, entries), &[], &mut expected);
        let mut copied = std::mem::take(&mut found.sources);
        expected.copied = Copied::of(&copied, &found);
        expected.order = std::mem::take(&mut found.order);
        expected.add(found);
        if copied.iter().any(|copied| copied.is_lost) {
            let groups = expected.copied.groups_of(source);
            copied.retain(|copied| {
                !copied.is_lost || expected.copied.can_stand(&copied.text, &groups)
            });
        }
        for CopiedSource {
            text: source,
            is_inline,
            end,
            ..
        } in copied
        {
            let count = if is_inline { CONTEXT } else { 0 };
            let behind = expected.order.letters_behind(end, count).to_vec();
            if let Some(found) = read(&source, &behind, &mut expected) {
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
        for construct in found {
            if let Some(pointer) = pointer_of(&construct) {
                *self.pointers.entry(pointer).or_default() += 1;
            }
            let Construct {
                key,
                part,
                ty,
                place,
                label,
                context,
                trail,
                ..
            } = construct;
            if split.get(place) == Some(&true) {
                self.split.insert(key.clone());
            }
            if ty == "link_reference_definition" {
                self.definitions.extend(label);
            }
            self.has_footnote |= ty == "footnote";
            self.typed.insert((ty, key.clone()));
            self.add_context(context, key.clone());
            if part == Part::Code {
                self.code_ends.insert(trail);
            }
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
        let Some((start, end)) = construct.range else {
            return false;
        };
        let Some(spelling) = source.get(start..end).map(unescaped) else {
            return false;
        };
        let mut reported = self.reported.borrow_mut();
        let beside = reported
            .entry(spelling)
            .or_insert_with_key(|spelling| beside_each(&self.lost, spelling));
        let (before, behind) = beside_on_line(source, start, end);
        let is_same = |lost: Option<char>, read: Option<char>| {
            lost.is_none() || read.is_none() || lost == read
        };
        beside
            .iter()
            .any(|(first, last)| is_same(*first, before) && is_same(*last, behind))
    }
}

/// The characters before and behind a spelling. There is none where its text or its line ends, or where it is not known.
type Beside = (Option<char>, Option<char>);

/// What stands beside `spelling` in the values `lost`, one on each line.
fn beside_each(lost: &str, spelling: &str) -> HashSet<Beside> {
    let found = lost.match_indices(spelling);
    found
        .map(|(at, _)| beside_on_line(lost, at, at + spelling.len()))
        .collect()
}

/// What stands beside `start` to `end` on its line of `text`, without what [`unescaped`] drops. A private-use character
/// can stand for a mark while `stray_code` tries one.
fn beside_on_line(text: &str, start: usize, end: usize) -> Beside {
    let is_shown = |c: &char| *c == '\n' || (*c != '\\' && !c.is_whitespace());
    let before = text
        .get(..start)
        .and_then(|text| text.chars().rev().find(is_shown));
    let behind = text.get(end..).and_then(|text| text.chars().find(is_shown));
    let is_known = |c: &char| !matches!(c, '\n' | '\u{E000}'..='\u{F8FF}');
    (before.filter(is_known), behind.filter(is_known))
}

/// `value` without the backslashes and blanks that its spelling can add.
pub(super) fn unescaped(value: &str) -> String {
    value
        .chars()
        .filter(|c| *c != '\\' && !c.is_whitespace())
        .collect()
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
    let expected = Expected::of(doc, &source, entries);
    let Some(first) = Reading::of(source.clone(), &expected) else {
        return source;
    };
    first.repaired(&expected).source
}
