//! C2-W-117: beside another loss the writer can leave a link as text without a report. The nodes that point at
//! something are compared with those of the parse of the source, and each lost one that no report covers gets its own.
//! `lost_names` does the same for mentions and tags.

use super::cited_links::FreedLinks;
use super::code_runs::{JoinedCode, is_spelled_slot};
use super::code_value::holds_blank_line;
use super::copied_links::Origins;
use super::independent_losses::{ancestors, lost_field, lost_node};
use super::inline::is_inline_node;
use super::lost_names::{LostNames, Names, holds_compared};
use super::name_spots::{TreeLetters, holds_others};
use super::node::{for_each_slot, id, is_pointer, kind, name_field, pointer, s, title};
use super::read_back::parse;
use super::respelling::Respelling;
use super::stray_code::Written;
use super::written_letters::{Filled, letters_before, letters_behind};
use super::{Entry, ReadBack, in_document_order};
use crate::Arena;
use crate::ast::NodeKind;
use crate::chars::fold_label;
use crate::view::{Arr, V};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::ops::Range;

/// How many letters beside a node tell it from an equal one: `FAR` where equal ones have the same words around them,
/// `NEAR` and `CLOSE` where a loss stands closer than that.
const FAR: usize = 64;
const NEAR: usize = 8;
const CLOSE: usize = 2;

/// The fields whose loss takes the target of a node.
const TARGETS: [&str; 3] = ["href", "src", "key"];

const STRUCTURE: &str = "structure-unspellable";

/// What a node points at.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Target {
    Address(String),
    Label(String),
}

type Key = (NodeKind, Target);

/// A node that points at something, or defines what others point at.
struct Pointer<'t> {
    node: V<'t>,
    /// Where it is in the tree. Empty for a node of a read source.
    path: String,
    /// The identity of the node, or that of the one of the tree which it is known to come from.
    owner: usize,
    /// What it shows, or `None` where an extension writes its own source for a part of it.
    text: Option<String>,
    /// The form of a reference (`full`, `collapsed` or `shortcut`).
    form: Option<&'t str>,
    /// The letters of the tree in it.
    letters: Range<usize>,
}

impl Pointer<'_> {
    /// Whether `found`, which has the same key, shows the same and is written in the same form.
    fn is_like(&self, found: &Pointer<'_>) -> bool {
        self.text.is_none() || (self.text == found.text && self.form == found.form)
    }

    /// Whether some source can hold its target.
    fn is_spellable(&self) -> bool {
        let is_blank = |target: &str| target.contains([' ', '\t', '\r', '\n']);
        s(self.node, "key").is_some() || !address_of(self.node).is_some_and(is_blank)
    }

    /// Whether it is an image whose alt text ends the block, so that the report of a lost node around it stands for
    /// both (C2-W-124).
    fn ends_block(&self) -> bool {
        kind(self.node) == NodeKind::Image && s(self.node, "alt").is_some_and(holds_blank_line)
    }
}

fn address_of(node: V<'_>) -> Option<&str> {
    match kind(node) {
        NodeKind::Link | NodeKind::Autolink => s(node, "href"),
        NodeKind::Image => s(node, "src"),
        _ => None,
    }
}

fn key_of(node: V<'_>) -> Option<Key> {
    let target = || match s(node, "key") {
        Some(key) => Target::Label(fold_label(key)),
        None => Target::Address(address_of(node).unwrap_or_default().to_string()),
    };
    is_pointer(node).then(|| (kind(node), target()))
}

/// What `node` shows by itself.
fn shown_of(node: V<'_>) -> &str {
    let shown = match kind(node) {
        NodeKind::Comment => None,
        NodeKind::SoftBreak | NodeKind::HardBreak | NodeKind::NonBreakingSpace => Some(" "),
        NodeKind::CitationGroup => s(node, "raw"),
        NodeKind::Image => s(node, "alt"),
        NodeKind::Mention => s(node, "target"),
        NodeKind::Tag | NodeKind::Symbol => s(node, "name"),
        NodeKind::Abbreviation => s(node, "key"),
        _ => s(node, "value"),
    };
    shown.unwrap_or_default()
}

fn writes_source(node: V<'_>) -> bool {
    let is_extension = matches!(
        kind(node),
        NodeKind::InlineExtension | NodeKind::BlockExtension
    );
    is_extension && node.get("source").is_some()
}

/// The pointers of a tree, and the letters that it shows.
#[derive(Default)]
struct Pointers<'t> {
    letters: String,
    names: Names<'t>,
    by_key: HashMap<Key, Vec<Pointer<'t>>>,
    /// The sources of the citations.
    cited: HashSet<&'t str>,
    /// The letters and signs of its source, where they are read.
    written: Option<TreeLetters<'t>>,
}

impl<'t> Pointers<'t> {
    fn of_key(&self, key: &Key) -> &[Pointer<'t>] {
        self.by_key.get(key).map_or(&[][..], Vec::as_slice)
    }

    /// Whether `found` holds the same ones, in the order of each key.
    fn are_in(&self, found: &Pointers<'_>) -> bool {
        let mut keys = self.by_key.iter();
        self.names.stand_in(&found.names)
            && keys.all(|(key, pointers)| is_same(pointers, found.of_key(key)))
    }
}

/// Reads the [`Pointers`] of a tree.
#[derive(Default)]
struct Reader<'t, 'l> {
    /// The reports for the tree, if it is not that of a source.
    coverage: Option<&'l Coverage<'l>>,
    /// Where the nodes of a read source come from. The pointers of a copied source are left out.
    origins: Option<&'l Origins>,
    /// Whether it reads the letters. They take the most time, and only a lost pointer needs them.
    with_letters: bool,
    /// Whether it reads the names. Those of a source count only beside one of the tree.
    with_names: bool,
    found: Pointers<'t>,
    /// Where it is in the tree. A read source has no reports, so its paths stay empty.
    path: String,
    /// How many steps lead to that place.
    steps: usize,
    filled: Filled,
    /// What the pointers show, in one string, so that the text of a nested one is a part of it.
    shown: String,
    /// How many pointers are open.
    depth: usize,
    /// How many extensions write their own source.
    sources: usize,
    /// Whether it is in a title that the source leaves out.
    is_left_out: bool,
}

impl<'t, 'l> Reader<'t, 'l> {
    /// The pointers of the tree `root`, whose reports are in `coverage`.
    fn of_tree(root: V<'t>, coverage: &'l Coverage<'l>) -> Pointers<'t> {
        let reader = Self {
            coverage: Some(coverage),
            with_names: true,
            ..Self::default()
        };
        reader.read(root)
    }

    /// The same with the letters, and with those that the source holds where `is_hiding`.
    fn of_tree_with_letters(
        root: V<'t>,
        coverage: &'l Coverage<'l>,
        is_hiding: bool,
    ) -> Pointers<'t> {
        let mut reader = Self {
            coverage: Some(coverage),
            with_letters: true,
            with_names: true,
            ..Self::default()
        };
        reader.found.written = is_hiding.then(TreeLetters::default);
        reader.read(root)
    }

    /// The pointers of the parse `root` of a write of the tree with the pointers `wanted`.
    fn of_source(
        root: V<'t>,
        origins: &'l Origins,
        with_letters: bool,
        wanted: &Pointers<'_>,
    ) -> Pointers<'t> {
        let reader = Self {
            origins: Some(origins),
            with_letters,
            with_names: !wanted.names.is_empty(),
            ..Self::default()
        };
        reader.read(root)
    }

    fn read(mut self, root: V<'t>) -> Pointers<'t> {
        self.enter_slots(root);
        self.found
    }

    fn enter_slots(&mut self, node: V<'t>) {
        let is_lost = writes_source(node)
            && self
                .coverage
                .is_some_and(|coverage| coverage.lost.contains(self.path.as_str()));
        for_each_slot(node, true, &mut |nodes, step, single| {
            if nodes.is_empty() || !is_spelled_slot(node, step, is_lost) {
                return;
            }
            let above = (self.path.len(), self.steps);
            self.step(step);
            let slot = (self.path.len(), self.steps);
            let is_left_out = self.is_left_out;
            self.is_left_out |= step == "title" && self.is_reported();
            for (at, child) in nodes.iter().enumerate() {
                if !single {
                    self.step_to(at);
                }
                self.enter(child);
                self.go_back(slot);
            }
            self.go_back(above);
            self.is_left_out = is_left_out;
            if step == "title" && self.counts_letters(node) {
                self.count_label(node);
            }
        });
    }

    /// Enters the slot at `step`, which can lead through more than one field.
    fn step(&mut self, step: &str) {
        self.steps += 1 + step.matches('/').count();
        if self.coverage.is_some() {
            self.path.push('/');
            self.path.push_str(step);
        }
    }

    /// Enters the node `at` of a slot.
    fn step_to(&mut self, at: usize) {
        self.steps += 1;
        if self.coverage.is_some() {
            // A write into a string does not fail.
            let _ = write!(self.path, "/{at}");
        }
    }

    fn go_back(&mut self, (path, steps): (usize, usize)) {
        self.path.truncate(path);
        self.steps = steps;
    }

    fn is_reported(&self) -> bool {
        let coverage = self.coverage;
        coverage.is_some_and(|coverage| coverage.reported.contains(self.path.as_str()))
    }

    /// Whether a report is at the `field` of the node, where the letters of its source are read.
    fn is_field_reported(&self, field: &str) -> bool {
        let coverage = self.coverage.filter(|_| self.found.written.is_some());
        let path = || format!("{}/{field}", self.path);
        coverage.is_some_and(|coverage| coverage.reported.contains(path().as_str()))
    }

    /// Whether the source holds the letters of `node`. Only the fallback stands for a lost extension with a source.
    fn counts_letters(&self, node: V<'t>) -> bool {
        self.with_names && !self.is_left_out && !(writes_source(node) && self.is_reported())
    }

    /// Counts the letters that the source holds in front of the nodes in `node`.
    fn count_before(&mut self, node: V<'t>) {
        self.found.names.letters += letters_before(node);
        if self.found.written.is_none() {
            return;
        }
        let is_code = kind(node) == NodeKind::CodeBlock;
        let leaves_out = match kind(node) {
            NodeKind::CodeBlock => self.is_field_reported("syntax"),
            NodeKind::Comment => s(node, "form") != Some("braced") && self.is_reported(),
            _ => false,
        };
        if let Some(written) = &mut self.found.written {
            written.add_before(node, leaves_out);
        }
        // The title of a code block is no slot.
        if !is_inline_node(kind(node)) && (is_code || title(node).is_none_or(Arr::is_empty)) {
            self.count_label(node);
        }
    }

    /// Counts the label of a group, which stands behind its title.
    fn count_label(&mut self, node: V<'t>) {
        if s(node, "groupLabel").is_some()
            && !self.is_field_reported("groupLabel")
            && let Some(written) = &mut self.found.written
        {
            written.add_label(node);
        }
    }

    /// Enters the content of `node`, which shows the letters from `letters` on by itself.
    fn enter_content(&mut self, node: V<'t>, letters: usize) {
        if self.with_names && !self.is_left_out && name_field(node).is_some() {
            let shown = (letters, self.found.letters.len());
            let at = (self.path.as_str(), self.steps);
            let start = if self.coverage.is_none() {
                node.offsets().map(|(start, _)| start)
            } else {
                self.found.written.as_ref().and_then(TreeLetters::place)
            };
            self.found.names.add(node, at, shown, start);
        }
        let is_counted = self.counts_letters(node);
        if is_counted {
            self.count_before(node);
        }
        let entered = self.filled.enter(node);
        self.enter_slots(node);
        if is_counted {
            let is_empty_pair = || self.filled.is_empty_pair(node, entered);
            self.found.names.letters += letters_behind(node, is_empty_pair);
            if let Some(written) = &mut self.found.written {
                written.add_behind(node, is_empty_pair());
            }
        }
    }

    fn enter(&mut self, node: V<'t>) {
        let shown = shown_of(node);
        let letters = self.found.letters.len();
        if self.with_letters {
            let visible = shown.chars().filter(|c| c.is_alphanumeric());
            self.found.letters.extend(visible);
        }
        if kind(node) == NodeKind::Text && self.depth == 0 {
            self.filled.enter(node);
            if self.counts_letters(node) {
                self.count_before(node);
            }
            return;
        }
        if kind(node) == NodeKind::CitationGroup {
            self.found.cited.insert(shown);
        }
        let key = key_of(node);
        let (from, sources) = (self.shown.len(), self.sources);
        self.depth += usize::from(key.is_some());
        if self.depth > 0 {
            self.show(shown);
        }
        self.sources += usize::from(writes_source(node));
        self.enter_content(node, letters);
        let Some(key) = key else {
            return;
        };
        self.depth -= 1;
        if self.origins.is_none_or(|origins| !origins.is_copied(node)) {
            self.add_pointer(node, key, (from, letters), self.sources == sources);
        }
        if self.depth == 0 {
            self.shown.clear();
        }
    }

    /// Adds the pointer `node`. What it shows and its letters start at the places `from`.
    fn add_pointer(&mut self, node: V<'t>, key: Key, from: (usize, usize), is_known: bool) {
        let (shown, letters) = from;
        let text = self.shown.get(shown..).unwrap_or_default().trim();
        let owner = self.origins.and_then(|origins| origins.owner_of(node));
        let pointer = Pointer {
            node,
            path: self.path.clone(),
            owner: owner.unwrap_or_else(|| id(node)),
            text: is_known.then(|| text.to_string()),
            form: s(node, "refForm"),
            letters: letters..self.found.letters.len(),
        };
        self.found.by_key.entry(key).or_default().push(pointer);
    }

    /// Adds `value` with one space for each run of blanks.
    fn show(&mut self, value: &str) {
        for c in value.chars() {
            if !matches!(c, ' ' | '\t' | '\r' | '\n' | '\u{A0}') {
                self.shown.push(c);
            } else if !self.shown.ends_with(' ') {
                self.shown.push(' ');
            }
        }
    }
}

/// What tells which node of a source is that of the tree.
#[derive(Clone, Copy)]
struct Beside {
    before: usize,
    behind: usize,
    text: bool,
}

/// The letters around a node, its text and its form, as far as they are compared.
type Context<'p> = (&'p str, &'p str, Option<&'p str>, Option<&'p str>);

impl Beside {
    /// The surest first.
    const SIDES: [(usize, usize); 10] = [
        (FAR, FAR),
        (FAR, 0),
        (0, FAR),
        (NEAR, NEAR),
        (NEAR, 0),
        (0, NEAR),
        (CLOSE, CLOSE),
        (CLOSE, 0),
        (0, CLOSE),
        (0, 0),
    ];

    fn with_text(text: bool) -> [Self; 10] {
        Self::SIDES.map(|(before, behind)| Self {
            before,
            behind,
            text,
        })
    }

    fn context<'p>(self, letters: &'p str, pointer: &'p Pointer<'_>) -> Context<'p> {
        let Range { start, end } = pointer.letters;
        let before = letters.get(..start).unwrap_or_default();
        let behind = letters.get(end..).unwrap_or_default();
        let text = pointer.text.as_deref().filter(|_| self.text);
        (
            last_letters(before, self.before),
            first_letters(behind, self.behind),
            text,
            pointer.form.filter(|_| text.is_some()),
        )
    }
}

pub(super) fn last_letters(letters: &str, count: usize) -> &str {
    let Some(skipped) = count.checked_sub(1) else {
        return "";
    };
    let start = letters.char_indices().rev().nth(skipped);
    letters
        .get(start.map_or(0, |(at, _)| at)..)
        .unwrap_or_default()
}

pub(super) fn first_letters(letters: &str, count: usize) -> &str {
    let end = letters.char_indices().nth(count);
    letters
        .get(..end.map_or(letters.len(), |(at, _)| at))
        .unwrap_or_default()
}

type Refs<'p, 't> = Vec<&'p Pointer<'t>>;

/// The pointers of one key, those of the tree against those of the source.
struct Match<'p, 'w, 'f> {
    /// Those of the tree without one of the source.
    left: Refs<'p, 'w>,
    /// Those of the source that are none of the tree.
    rest: Refs<'p, 'f>,
    /// Those of the tree with another text or form in the source.
    changed: Refs<'p, 'w>,
}

impl<'p, 'w, 'f> Match<'p, 'w, 'f> {
    /// Matches each of `found` whose place gives its node of the tree with that one. The others stay.
    fn by_place(wanted: &'p [Pointer<'w>], found: &'p [Pointer<'f>]) -> Self {
        let nodes: HashSet<usize> = wanted.iter().map(|pointer| pointer.owner).collect();
        let (placed, rest): (Vec<_>, Vec<_>) =
            (found.iter()).partition(|pointer| nodes.contains(&pointer.owner));
        let back: HashMap<usize, _> = placed.iter().map(|p| (p.owner, *p)).collect();
        let (kept, left): (Vec<_>, Vec<_>) =
            (wanted.iter()).partition(|pointer| back.contains_key(&pointer.owner));
        let is_unlike = |pointer: &&Pointer<'_>| {
            let read = back.get(&pointer.owner);
            read.is_some_and(|read| !pointer.is_like(read))
        };
        Self {
            left,
            rest,
            changed: kept.into_iter().filter(is_unlike).collect(),
        }
    }

    fn of(left: Refs<'p, 'w>, rest: Refs<'p, 'f>, tree: &'p str, source: &'p str) -> Self {
        let mut matched = Self {
            left,
            rest,
            changed: Vec::new(),
        };
        for beside in Beside::with_text(true) {
            matched.pair(beside, tree, source);
        }
        let unlike: Vec<_> = matched
            .left
            .iter()
            .copied()
            .filter(|pointer| pointer.text.is_some())
            .collect();
        for beside in Beside::with_text(false) {
            matched.pair(beside, tree, source);
        }
        let lost: HashSet<&str> = matched.left.iter().map(|p| p.path.as_str()).collect();
        matched.changed = unlike;
        matched
            .changed
            .retain(|pointer| !lost.contains(pointer.path.as_str()));
        matched
    }

    /// Takes out each pointer that has one with the same context on the other side.
    fn pair(&mut self, beside: Beside, tree: &'p str, source: &'p str) {
        if self.left.is_empty() || self.rest.is_empty() {
            return;
        }
        let mut found: HashMap<Context<'p>, usize> = HashMap::new();
        for pointer in &self.rest {
            *found.entry(beside.context(source, pointer)).or_default() += 1;
        }
        let mut taken: HashMap<Context<'p>, usize> = HashMap::new();
        self.left.retain(|pointer| {
            let context = beside.context(tree, pointer);
            let is_found = take(&mut found, &context);
            if is_found {
                *taken.entry(context).or_default() += 1;
            }
            !is_found
        });
        self.rest
            .retain(|pointer| !take(&mut taken, &beside.context(source, pointer)));
    }
}

/// Counts one of `context` down, if there is one.
fn take<'p>(counts: &mut HashMap<Context<'p>, usize>, context: &Context<'p>) -> bool {
    let count = counts.get_mut(context).filter(|count| **count > 0);
    count.map(|count| *count -= 1).is_some()
}

/// The paths that a report covers.
pub(super) struct Coverage<'e> {
    reported: HashSet<&'e str>,
    /// The nodes that are lost as a whole.
    pub(super) lost: HashSet<&'e str>,
    /// The table cells whose content is lost as a whole, so that its report stands for all of it.
    cells: HashSet<&'e str>,
    /// The nodes above a report.
    above: HashSet<&'e str>,
    /// The nodes above a lost verbatim value with a blank line. That line ends the block, so they are lost with it
    /// (C2-W-124).
    around: HashSet<&'e str>,
}

impl<'e> Coverage<'e> {
    pub(super) fn of(doc: V<'_>, entries: &'e [Entry]) -> Self {
        let mut coverage = Self {
            reported: HashSet::new(),
            lost: HashSet::new(),
            cells: HashSet::new(),
            above: HashSet::new(),
            around: HashSet::new(),
        };
        for entry in entries {
            // An image without a known alt text is written, so that report covers no loss of it.
            let Some(path) = entry
                .path
                .as_deref()
                .filter(|_| entry.code != "image-alt-unknown")
            else {
                continue;
            };
            coverage.reported.insert(path);
            add_above(&mut coverage.above, path);
            if entry.code == STRUCTURE
                && let Some(node) = pointer(doc, path)
            {
                coverage.lost.insert(path);
                if kind(node) == NodeKind::CellParagraph {
                    coverage.cells.insert(path);
                }
                if is_verbatim(node) && s(node, "value").is_some_and(holds_blank_line) {
                    add_above(&mut coverage.around, path);
                }
            }
        }
        coverage
    }

    /// Whether a report is at `pointer` or its target, or stands for it at a node above.
    fn covers(&self, pointer: &Pointer<'_>) -> bool {
        let path = pointer.path.as_str();
        let is_target = |field: &&str| self.reported.contains(format!("{path}/{field}").as_str());
        self.reported.contains(path)
            || self.around.contains(path)
            || TARGETS.iter().any(is_target)
            || ancestors(path).any(|up| self.cells.contains(up))
            || pointer.ends_block() && ancestors(path).any(|up| self.lost.contains(up))
    }
}

fn is_verbatim(node: V<'_>) -> bool {
    matches!(
        kind(node),
        NodeKind::RawInline | NodeKind::LiteralInline | NodeKind::Math
    )
}

fn add_above<'e>(above: &mut HashSet<&'e str>, path: &'e str) {
    for up in ancestors(path) {
        if !above.insert(up) {
            break;
        }
    }
}

/// What the source of a write lacks of the nodes that point at something.
#[derive(Default)]
pub(super) struct LostLinks {
    /// The paths of those that are lost, or have another text or form, and that some source can hold.
    pub(super) paths: HashSet<String>,
    /// The paths of those that no report covers.
    silent: HashSet<String>,
    names: LostNames,
}

impl LostLinks {
    /// What `written`, a write of `doc`, lacks.
    pub(super) fn of(doc: V<'_>, written: &Written) -> Self {
        if !holds_compared(doc) {
            return Self::default();
        }
        let arena = Arena::for_input(&written.0);
        let read = parse(&written.0, &arena);
        read.map_or_else(Self::default, |read| Self::in_read(doc, written, read))
    }

    /// [`Self::of`] with the parse that `read_back` keeps, if that is the one of the source.
    fn of_first(doc: V<'_>, written: &Written, read_back: &ReadBack<'_>) -> Self {
        if !holds_compared(doc) {
            return Self::default();
        }
        match read_back.of(&written.0) {
            Some(read) => Self::in_read(doc, written, read),
            None => Self::of(doc, written),
        }
    }

    /// What `read`, the parse of `written`, lacks of `doc`.
    fn in_read(doc: V<'_>, (source, entries): &Written, read: V<'_>) -> Self {
        let coverage = Coverage::of(doc, entries);
        let wanted = Reader::of_tree(doc, &coverage);
        if wanted.by_key.is_empty() && wanted.names.is_empty() {
            return Self::default();
        }
        // Only a link is told from one of a copied source.
        let origins = if wanted.by_key.is_empty() {
            Origins::default()
        } else {
            Origins::of(doc, &wanted.cited, source)
        };
        let found = Reader::of_source(read, &origins, false, &wanted);
        if wanted.are_in(&found) {
            let names = LostNames {
                wrong: (wanted.names).wrong_in(&found.names, &coverage.reported),
                ..LostNames::default()
            };
            return Self {
                names,
                ..Self::default()
            };
        }
        // The places tell the names apart, so only a link or an unequal count needs the letters.
        if wanted.by_key.is_empty() && wanted.names.letters == found.names.letters {
            return Self::between(&wanted, &found, &coverage);
        }
        // An equal name that another node gives would hide a lost one.
        let is_hiding = !wanted.names.is_empty()
            && !found.names.is_empty()
            && wanted.names.letters != found.names.letters
            && holds_others(&wanted.names, source);
        let mut wanted = Reader::of_tree_with_letters(doc, &coverage, is_hiding);
        let mut found = Reader::of_source(read, &origins, true, &wanted);
        if let Some(written) = wanted.written.take() {
            written.align(&mut wanted.names, (&mut found.names, source));
        }
        Self::between(&wanted, &found, &coverage)
    }

    fn between(wanted: &Pointers<'_>, found: &Pointers<'_>, coverage: &Coverage<'_>) -> Self {
        let mut names = (wanted.names).lost_in(&wanted.letters, (&found.names, &found.letters));
        names.wrong = (wanted.names).wrong_in(&found.names, &coverage.reported);
        let mut lost = Self {
            names,
            ..Self::default()
        };
        if wanted.by_key.is_empty() {
            lost.names.leave_out_reported(&coverage.reported);
            return lost;
        }
        let mut above = coverage.above.clone();
        (lost.names.paths.iter()).for_each(|path| add_above(&mut above, path));
        let mut unlike = Vec::new();
        for (key, pointers) in &wanted.by_key {
            let back = found.of_key(key);
            if is_same(pointers, back) {
                continue;
            }
            let placed = Match::by_place(pointers, back);
            // A node with a report is the lost one, so the others come first.
            let is_covered = |pointer: &&Pointer<'_>| coverage.covers(pointer);
            let (covered, open): (Vec<_>, Vec<_>) = placed.left.into_iter().partition(is_covered);
            let (tree, source) = (&wanted.letters, &found.letters);
            let open = Match::of(open, placed.rest, tree, source);
            let covered = Match::of(covered, open.rest, tree, source);
            let gone = open.left.iter().chain(&covered.left);
            let changed = open.changed.iter().chain(&covered.changed);
            let all = gone.clone().chain(changed).chain(&placed.changed);
            let all = all.filter(|pointer| pointer.is_spellable());
            lost.paths.extend(all.map(|pointer| pointer.path.clone()));
            gone.for_each(|pointer| add_above(&mut above, &pointer.path));
            let silent = open.left.iter().map(|pointer| pointer.path.clone());
            lost.silent.extend(silent);
            unlike.extend(open.changed);
            unlike.extend(placed.changed.into_iter().filter(|p| !coverage.covers(p)));
        }
        // A node with another text because a node in it is lost is no loss of its own.
        let unlike = unlike.iter().map(|pointer| pointer.path.as_str());
        let changed = unlike.filter(|path| !above.contains(path));
        lost.silent.extend(changed.map(str::to_string));
        lost.names.leave_out_reported(&coverage.reported);
        lost
    }

    /// `written` with a report for each silent loss.
    fn report(&self, doc: V<'_>, (source, mut entries): Written) -> Written {
        let LostNames { paths, wrong, .. } = &self.names;
        if self.silent.is_empty() && paths.is_empty() && wrong.is_empty() {
            return (source, entries);
        }
        let is_changed = self.report_names(doc, &mut entries);
        if !is_changed && self.silent.is_empty() {
            return (source, entries);
        }
        // C2-W-117: a node that is lost as a whole has no report for its fields.
        entries.retain(|entry| !self.has_field(entry));
        let silent = self.silent.iter();
        entries.extend(silent.filter_map(|path| Some(lost_node(pointer(doc, path)?, path))));
        (source, in_document_order(doc, entries))
    }

    /// Adds a report for each lost name without one, and takes out that of a name that stands. One that the source holds
    /// with more behind it loses only its field. Gives whether the reports have changed.
    fn report_names(&self, doc: V<'_>, entries: &mut Vec<Entry>) -> bool {
        let before = entries.len();
        let is_wrong = |entry: &Entry| {
            let path = entry.path.as_deref().unwrap_or_default();
            self.names.wrong.contains(path)
                || entry.code == STRUCTURE && self.names.longer.contains(path)
        };
        entries.retain(|entry| !is_wrong(entry));
        let kept = entries.len();
        let reported: HashSet<_> = entries.iter().filter_map(|x| x.path.as_deref()).collect();
        let lost = self.names.paths.iter().filter_map(|path| {
            let node = pointer(doc, path)?;
            let field = name_field(node)?;
            let is_reported = [path, &format!("{path}/{field}")]
                .iter()
                .any(|at| reported.contains(at.as_str()));
            let is_longer = self.names.longer.contains(path);
            (!is_reported).then(|| {
                if is_longer {
                    lost_field(node, path, field)
                } else {
                    lost_node(node, path)
                }
            })
        });
        let lost: Vec<_> = lost.collect();
        entries.extend(lost);
        kept < before || kept < entries.len()
    }

    /// Whether `entry` is about a field of one of the silent nodes. All of these have their nodes in `children`.
    fn has_field(&self, entry: &Entry) -> bool {
        let path = entry.path.as_deref().unwrap_or_default();
        entry.code == "field-unspellable"
            && ancestors(path)
                .take_while(|up| !is_child(path, up))
                .any(|up| self.silent.contains(up))
    }
}

/// Whether the rest of `path` behind `above` starts with a child of it.
fn is_child(path: &str, above: &str) -> bool {
    let rest = path.get(above.len()..).unwrap_or_default();
    rest.starts_with("/children/")
}

/// Whether the pointers of one key are the same ones, in their order.
fn is_same(wanted: &[Pointer<'_>], found: &[Pointer<'_>]) -> bool {
    let mut pairs = wanted.iter().zip(found);
    wanted.len() == found.len() && pairs.all(|(a, b)| a.is_like(b))
}

/// `written`, a write of `doc`, or that of `doc` with joined code spans or escaped citations by `again` where it keeps
/// more links. Each link, image, reference and definition of `doc` that is lost has a report. `read_back` can hold the
/// parse of the source.
pub(crate) fn with_kept_links(
    doc: V<'_>,
    written: Written,
    read_back: &ReadBack<'_>,
    again: impl Fn(&Respelling<'_>) -> Option<Written>,
) -> Written {
    if written.1.is_empty() {
        return written;
    }
    let mut best = written;
    let mut lost = LostLinks::of_first(doc, &best, read_back);
    let mut code = JoinedCode::default();
    for with_breaks in [false, true] {
        if !lost.paths.is_empty()
            && let Some(joined) = JoinedCode::of(doc, &best, with_breaks)
            && let Some(written) = again(&Respelling {
                citations: None,
                code: &joined,
            })
            && let Some(written) = joined.with_losses(doc, &best, written)
        {
            let left = LostLinks::of(doc, &written);
            if left.paths.len() < lost.paths.len() {
                (best, lost, code) = (written, left, joined);
            }
        }
    }
    if !lost.paths.is_empty() {
        (best, lost) = FreedLinks::new(doc, &code, &again).find(best, lost);
    }
    lost.report(doc, best)
}
