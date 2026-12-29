//! C2-W-117: a source that the writer copies, a text or an attribute can give a name that is none of the tree. The signs
//! of the names in the tree and in its source tell for each name of the source what of the tree gave it: by their order
//! where both hold as many equal ones, else by the letters that the two share.

use super::blocks::{claimed_fence, has_caption, is_code_title_spelled};
use super::code_runs::is_spelled_slot;
use super::inline::is_inline_node;
use super::live_text::SharedLetters;
use super::lost_names::{Names, sign_of};
use super::node::{
    attrs, caption as caption_of, children, classes, for_each_slot, id, key_values, kind, list,
    name_field, plain_text, s, title,
};
use super::written_letters::{parts_before, parts_behind};
use crate::ast::NodeKind;
use crate::hash::{AddrMap, AddrSet};
use crate::view::{Arr, V};
use std::collections::{HashMap, HashSet};

/// What a mention and a tag start with.
const SIGNS: [char; 2] = ['@', '#'];

/// How many characters behind a sign tell it from another one.
const BESIDE: usize = 16;

/// How many letters tell a sign from an equal name beside it.
const SEEN: usize = 64;

fn is_kept(c: char) -> bool {
    c.is_alphanumeric() || SIGNS.contains(&c)
}

fn id_of(node: V<'_>) -> Option<&str> {
    s(attrs(node)?, "id")
}

/// What the writer copies of the source of a block extension.
fn copied_parts(node: V<'_>) -> impl Iterator<Item = &str> {
    let is_block = kind(node) == NodeKind::BlockExtension;
    let source = node.get("source").filter(|_| is_block);
    let fields = ["title", "groupLabel", "body"].into_iter();
    fields.filter_map(move |field| s(source?, field))
}

/// The attributes of a comment, which only a block has.
fn comment_attributes(comment: V<'_>) -> Vec<&str> {
    let pairs = key_values(comment).into_iter();
    let others = id_of(comment).into_iter().chain(classes(comment));
    others.chain(pairs.flat_map(<[&str; 2]>::from)).collect()
}

/// What a block writes in front of its content but for its attributes. The source has a name there only where it does not
/// hold the block.
fn block_parts(node: V<'_>) -> impl Iterator<Item = &str> {
    let fields: &[&str] = match kind(node) {
        NodeKind::Admonition => &["kind"],
        NodeKind::AbbreviationDef => &["key", "expansion"],
        NodeKind::Footnote => &["key"],
        NodeKind::Frontmatter => &["value"],
        NodeKind::Include => &["path"],
        NodeKind::LinkReferenceDefinition => &["key", "href", "tooltip"],
        NodeKind::SnippetDefinition => &["name"],
        _ => &[],
    };
    fields.iter().filter_map(move |field| s(node, field))
}

/// Whether the writer leaves out `node` with its content and attributes.
fn is_unwritten(node: V<'_>) -> bool {
    match kind(node) {
        NodeKind::CitationDefinition => true,
        NodeKind::Paragraph | NodeKind::Heading => list(node, "children").is_none_or(Arr::is_empty),
        _ => false,
    }
}

/// Whether `node` is an inline one that holds others.
fn is_wrapper(node: V<'_>) -> bool {
    is_inline_node(kind(node)) && list(node, "children").is_some()
}

/// What stands in front of a sign.
#[derive(Clone, Copy)]
enum Before {
    /// It is not known.
    Any,
    /// The part that holds the sign.
    Char(char),
    /// The start of an attribute or a target.
    Opener,
}

/// A sign of the tree.
struct Sign<'t> {
    is_name: bool,
    /// Whether the source can read a name of the same letters there. It never does in code, a comment or an attribute.
    gives_name: bool,
    mark: char,
    /// Where it stands in the letters and signs of the tree.
    at: usize,
    /// Where the source has it: the start and the line of its table row, or else its own place or that of the caption
    /// that it stands in front of, and 1 in a caption.
    order: (usize, usize),
    before: Before,
    /// What the part that holds it has behind it.
    behind: &'t str,
    /// Whether a letter of the next part can make a name longer in the source.
    is_longer: bool,
}

impl<'t> Sign<'t> {
    /// What the equal signs have in common: the sign and the word behind it.
    fn key(&self) -> (char, &'t str) {
        (self.mark, word_of(self.behind))
    }

    /// Whether the sign at the byte `at` of `source` can be this one, by what stands beside both. The writer can leave out
    /// an attribute, and then an equal name must not stand for it.
    fn is_at(&self, source: &str, at: usize) -> bool {
        let (front, rest) = source.split_at_checked(at).unwrap_or_default();
        let last = front.chars().next_back();
        let is_before = match self.before {
            _ if last == Some('\\') => true,
            Before::Any => true,
            Before::Char(c) if c.is_whitespace() => last.is_none_or(char::is_whitespace),
            Before::Char(c) => last == Some(c),
            Before::Opener => last.is_some_and(|last| "\"'=.{(<[".contains(last)),
        };
        // An escape or a line end can make the rest of the two differ.
        let is_open = |(a, b): &(char, char)| !a.is_whitespace() && *b != '\\';
        let mut pairs = self.behind.chars().zip(rest.chars().skip(1)).take(BESIDE);
        // Only what follows the part can make its last word longer.
        let (word, there) = (
            word_of(self.behind),
            word_of(rest.get(1..).unwrap_or_default()),
        );
        let is_word = word == there || word == self.behind && there.starts_with(word);
        is_before && is_word && pairs.by_ref().take_while(is_open).all(|(a, b)| a == b)
    }
}

/// Where a walk stands to a caption.
#[derive(Clone, Copy, Default)]
enum CaptionPlace {
    #[default]
    None,
    /// In the one that starts there.
    In(usize),
    /// Behind the one of a code block that starts there, with only line comments between. The source has these in front
    /// of it.
    Behind(usize),
}

/// The letters and signs that the source holds for a tree, in its order.
#[derive(Default)]
pub(super) struct TreeLetters<'t> {
    letters: Vec<char>,
    signs: Vec<Sign<'t>>,
    /// Where the last name ends.
    name_end: usize,
    /// How many nodes that the writer leaves out are open.
    unwritten: usize,
    /// Whether it is in a line of a line block.
    in_line: bool,
    /// Where the open table row starts, and the line of it that the next part stands in. The source has the first line of
    /// all cells in front of what stands behind their hard breaks.
    row: Option<(usize, usize)>,
    caption: CaptionPlace,
    /// The last blocks of the figure groups with a caption but for the comments, which the source has behind the group.
    group_ends: AddrSet<usize>,
    /// How many inline nodes with content are open in a cell.
    wrappers: usize,
    /// Whether the order of the source is not known. It splits a link, a note or the like with a hard break in a cell.
    is_unordered: bool,
    /// Whether the source can read the signs of the next part as names.
    gives_name: bool,
}

impl<'t> TreeLetters<'t> {
    /// Where the next letter stands, if the source holds it.
    pub(super) fn place(&self) -> Option<usize> {
        (self.unwritten == 0).then_some(self.letters.len())
    }

    /// Adds those in front of the nodes in `node`. The attributes of a block stand there too.
    /// `has_syntax` tells whether the source holds the syntax of a code block, which is its first part.
    pub(super) fn add_before(&mut self, node: V<'t>, has_syntax: bool) {
        self.enter_caption(node);
        self.unwritten += usize::from(is_unwritten(node));
        self.in_line |= kind(node) == NodeKind::Line;
        self.row = match (kind(node), self.row) {
            (NodeKind::TableRow, _) => Some((self.letters.len(), 0)),
            (NodeKind::TableCell, Some((row, _))) => {
                self.wrappers = 0;
                Some((row, 0))
            }
            (NodeKind::HardBreak, Some((row, line))) => {
                self.is_unordered |= self.wrappers > 0;
                Some((row, line + 1))
            }
            (_, row) => row,
        };
        self.wrappers += usize::from(is_wrapper(node));
        // A line keeps only a braced comment.
        let is_left_out = self.in_line && kind(node) == NodeKind::Comment;
        if self.unwritten > 0 || is_left_out && s(node, "form") != Some("braced") {
            return;
        }
        if let Some(field) = name_field(node) {
            let value = s(node, field).unwrap_or_default();
            self.add_sign(sign_of(field), Before::Any, value);
            if let Some(name) = self.signs.last_mut() {
                name.is_name = true;
            }
            self.letters.extend(value.chars().filter(|c| is_kept(*c)));
            self.name_end = self.letters.len();
            return;
        }
        if !is_inline_node(kind(node)) {
            self.add_block(node);
        }
        self.add_parts(node, has_syntax);
    }

    fn enter_caption(&mut self, node: V<'t>) {
        if kind(node) == NodeKind::FigureGroup && has_caption(node) {
            let mut blocks = children(node).iter().rev();
            let end = blocks.find(|block| kind(block) != NodeKind::Comment);
            self.group_ends.extend(end.map(id));
        }
        let is_line_comment = || kind(node) == NodeKind::Comment && s(node, "form") == Some("line");
        self.caption = match self.caption {
            _ if kind(node) == NodeKind::Caption => CaptionPlace::In(self.letters.len()),
            CaptionPlace::Behind(_) if !is_line_comment() => CaptionPlace::None,
            place => place,
        };
    }

    fn leave_caption(&mut self, node: V<'t>) {
        self.caption = match self.caption {
            CaptionPlace::In(start) if kind(node) == NodeKind::Caption => {
                CaptionPlace::Behind(start)
            }
            CaptionPlace::Behind(_) if !self.is_captioned_code(node) => CaptionPlace::None,
            place => place,
        };
    }

    /// Whether the source has the line comments behind `node` in front of the caption that ends in it.
    fn is_captioned_code(&self, node: V<'t>) -> bool {
        let is_code = match kind(node) {
            NodeKind::CodeBlock | NodeKind::Comment => true,
            // One with a source is written with its caption right behind it.
            _ => claimed_fence(node).is_some() && node.get("source").is_none(),
        };
        is_code && !self.group_ends.contains(&id(node))
    }

    /// Adds what a node writes by itself in front of the nodes in it.
    fn add_parts(&mut self, node: V<'t>, has_syntax: bool) {
        if kind(node) == NodeKind::Comment {
            self.add_attributes(node, comment_attributes(node));
        }
        let mut parts = parts_before(node);
        if kind(node) == NodeKind::RawBlock {
            parts.reverse();
        }
        if !has_syntax && kind(node) == NodeKind::CodeBlock && s(node, "syntax").is_some() {
            parts.remove(0);
        }
        // The marks of these have a sign too.
        if matches!(
            kind(node),
            NodeKind::CriticComment | NodeKind::CaptionNumber
        ) {
            self.add_sign('#', Before::Any, "");
        }
        if kind(node) == NodeKind::Xref {
            self.add_sign(
                '#',
                Before::Char('/'),
                parts.first().copied().unwrap_or_default(),
            );
        }
        if matches!(
            kind(node),
            NodeKind::Text | NodeKind::CitationGroup | NodeKind::Abbreviation
        ) {
            self.lengthen_name(node, parts.first().copied().unwrap_or_default());
        }
        if kind(node) == NodeKind::CodeBlock {
            parts.pop();
            let title = title(node).filter(|title| is_code_title_spelled(&plain_text(*title)));
            let texts = title.into_iter().flatten();
            parts.extend(texts.filter_map(|text| s(text, "value")));
        }
        self.gives_name = !matches!(
            kind(node),
            NodeKind::Code
                | NodeKind::CodeBlock
                | NodeKind::Comment
                | NodeKind::CriticComment
                | NodeKind::Math
                | NodeKind::RawInline
                | NodeKind::RawBlock
                | NodeKind::Xref
        );
        for part in parts.into_iter().chain(copied_parts(node)) {
            self.add(part, Before::Any);
        }
        self.gives_name = false;
        if kind(node) == NodeKind::CriticComment {
            self.add_sign('#', Before::Any, "");
        }
    }

    /// Adds the label of a group, and the content of a code block, which stands behind it.
    pub(super) fn add_label(&mut self, node: V<'t>, label: Option<&'t str>) {
        if self.unwritten > 0 {
            return;
        }
        self.add(label.unwrap_or_default(), Before::Any);
        if kind(node) == NodeKind::CodeBlock {
            self.add(s(node, "value").unwrap_or_default(), Before::Any);
        }
    }

    fn add_block(&mut self, node: V<'t>) {
        // No letter of a new block makes the last name longer.
        self.name_end = usize::MAX;
        let mut attributes = parts_behind(node, || false);
        // The language stands behind the other ones.
        if s(node, "lang").is_some() && !attributes.is_empty() {
            attributes.rotate_left(1);
        }
        // Those of a row stand behind its cells.
        if kind(node) != NodeKind::TableRow {
            self.add_attributes(node, attributes);
        }
        self.gives_name = true;
        for part in block_parts(node) {
            self.add(part, Before::Any);
        }
        self.gives_name = false;
        if kind(node) == NodeKind::Include {
            self.add_include_parts(node);
        }
    }

    /// Adds what an include writes behind its path.
    fn add_include_parts(&mut self, node: V<'t>) {
        if let Some(section) = s(node, "section") {
            self.add_sign('#', Before::Char(' '), section);
            self.add(section, Before::Char('#'));
        }
        // An include that does not read back gives a name there.
        self.gives_name = true;
        let options = node.get("options");
        for (_, name, _, _) in crate::tables::INCLUDE_OPTIONS {
            if let Some(value) = options.and_then(|options| options.get(name)) {
                self.add_sign('@', Before::Char(' '), name);
                self.add(name, Before::Char('@'));
                self.add_option_value(value);
            }
        }
        for entry in list(node, "invalid").into_iter().flatten() {
            self.add(entry.as_str().unwrap_or_default(), Before::Any);
        }
        self.gives_name = false;
    }

    fn add_option_value(&mut self, value: V<'t>) {
        if let Some(text) = value.as_str() {
            self.add(text, Before::Any);
        } else if let Some(items) = value.as_array() {
            for item in items {
                self.add(item.as_str().unwrap_or_default(), Before::Any);
            }
        } else if value.as_bool() != Some(true) {
            let digits = value.to_string();
            self.letters
                .extend(digits.chars().filter(|c| c.is_alphanumeric()));
        }
    }

    /// Looks at the lost extension `node`. A fence whose source and fallback differ can be written as either one, so the
    /// order is not known.
    pub(super) fn add_lost_extension(&mut self, node: V<'t>) {
        let source = node.get("source");
        let source = source.filter(|source| s(*source, "form") == Some("fence"));
        let fallback = list(node, "fallback").and_then(|blocks| blocks.get(0));
        if let (Some(source), Some(code)) = (source, fallback)
            && kind(code) == NodeKind::CodeBlock
            && s(source, "body") != s(code, "value")
        {
            self.is_unordered = true;
        }
    }

    /// Adds `node` with the nodes in it, whose names are none of the tree.
    fn add_copied(&mut self, node: V<'t>) {
        self.add_before(node, true);
        if name_field(node).is_some()
            && let Some(name) = self.signs.last_mut()
        {
            (name.is_name, name.gives_name) = (false, true);
        }
        for_each_slot(node, true, &mut |nodes, step, _| {
            if is_spelled_slot(node, step, false) {
                nodes.iter().for_each(|child| self.add_copied(child));
            }
        });
        self.add_behind(node, false);
    }

    pub(super) fn add_behind(&mut self, node: V<'t>, is_empty_pair: bool) {
        // An extension with a source writes the caption of its fallback behind that source.
        let caption = claimed_fence(node).filter(|_| node.get("source").is_some());
        if let Some(caption) = caption.and_then(caption_of) {
            self.add_copied(caption);
        }
        self.leave_caption(node);
        self.in_line &= kind(node) != NodeKind::Line;
        self.wrappers = self.wrappers.saturating_sub(usize::from(is_wrapper(node)));
        // The attributes of a row stand behind its first line.
        if kind(node) == NodeKind::TableRow {
            self.row = self.row.map(|(row, _)| (row, 0));
        }
        if self.unwritten > 0 {
            self.unwritten -= usize::from(is_unwritten(node));
        } else if is_inline_node(kind(node)) || kind(node) == NodeKind::TableRow {
            let attributes = parts_behind(node, || is_empty_pair);
            self.add_attributes(node, attributes);
        }
        if kind(node) == NodeKind::TableRow {
            self.row = None;
        }
    }

    /// Marks the name in front of the bare text `part` where that one makes it longer.
    fn lengthen_name(&mut self, node: V<'t>, part: &str) {
        // The writer escapes a hyphen or an underscore of a text.
        let is_escaped = kind(node) == NodeKind::Text && part.starts_with(['-', '_']);
        if !is_escaped
            && !word_of(part).is_empty()
            && self.name_end == self.letters.len()
            && let Some(name) = self.signs.last_mut()
        {
            name.is_longer = true;
        }
    }

    fn add_attributes(&mut self, node: V<'t>, attributes: impl IntoIterator<Item = &'t str>) {
        let id = id_of(node);
        for part in attributes {
            if Some(part) == id {
                self.add_sign('#', Before::Opener, part);
            }
            self.add(part, Before::Opener);
        }
    }

    /// Where the source has the next sign.
    fn order(&self) -> (usize, usize) {
        let at = self.letters.len();
        match (self.row, self.caption) {
            (Some(row), _) => row,
            (_, CaptionPlace::In(_)) => (at, 1),
            (_, CaptionPlace::Behind(caption)) => (caption, 0),
            _ => (at, 0),
        }
    }

    fn add_sign(&mut self, sign: char, before: Before, behind: &'t str) {
        self.signs.push(Sign {
            is_name: false,
            gives_name: self.gives_name,
            mark: sign,
            at: self.letters.len(),
            order: self.order(),
            before,
            behind,
            is_longer: false,
        });
        self.letters.push(sign);
    }

    /// Adds a part that starts behind `before`.
    fn add(&mut self, part: &'t str, mut before: Before) {
        for (at, c) in part.char_indices() {
            if SIGNS.contains(&c) {
                let behind = part.get(at + 1..).unwrap_or_default();
                self.add_sign(c, before, behind);
            } else if c.is_alphanumeric() {
                self.letters.push(c);
            }
            before = Before::Char(c);
        }
    }

    /// Gives each name of the tree and of its source `text` its spot, where it is known, and takes out those of the source
    /// that something else gave.
    pub(super) fn align(&self, tree: &mut Names<'_>, (found, text): (&mut Names<'_>, &str)) {
        if self.is_unordered {
            return;
        }
        let names: AddrSet<usize> = found.starts().collect();
        let mut spots = self.spots_by_order((text, &names));
        let is_known = |spots: &Spots| {
            let mut starts = tree.starts();
            let mut found_starts = found.starts();
            starts.all(|start| spots.of_tree.contains_key(&start))
                && found_starts.all(|start| spots.of_source.contains_key(&start))
        };
        if !is_known(&spots) {
            self.add_others_by_letters(&mut spots, (text, &names));
        }
        tree.set_spots(|name| spots.of_tree.get(&name.start?).copied());
        found.set_spots(|name| spots.of_source.get(&name.start_in(text)?).copied());
        found.leave_out_others(|spot| spots.others.contains(&spot));
    }

    /// The spots of the signs with the same word behind them that the tree and `text` hold equally often.
    fn spots_by_order(&self, (text, names_there): (&str, &AddrSet<usize>)) -> Spots {
        let mut equal: HashMap<(char, &str), Equal<'_>> = HashMap::new();
        for sign in &self.signs {
            equal.entry(sign.key()).or_default().0.push(sign);
        }
        for (at, key) in signs_of(text) {
            if let Some((_, places)) = equal.get_mut(&key) {
                places.push(at);
            }
        }
        let mut spots = Spots::default();
        for ((_, word), mut equal) in equal {
            // Most are in order, and then this only looks at each one.
            equal.0.sort_by_key(|sign| sign.order);
            if word.is_empty() || !are_same(&equal, text) {
                continue;
            }
            put_right(&mut equal, text, names_there);
            let (signs, places) = equal;
            let pairs = signs.into_iter().zip(places);
            pairs.for_each(|pair| spots.add(pair));
        }
        spots
    }

    /// Adds the spots of the signs that give one of the `names` of `text` but are none, by the letters that the two share.
    fn add_others_by_letters(
        &self,
        spots: &mut Spots,
        (text, names_there): (&str, &AddrSet<usize>),
    ) {
        let kept = text.char_indices().filter(|(_, c)| is_kept(*c));
        let (places, letters): (Vec<usize>, Vec<char>) = kept.unzip();
        let shared = SharedLetters::of(&self.letters, &letters);
        // The spots by the order are smaller.
        let known =
            |(spot, is_shared): (usize, bool)| is_shared.then_some(self.letters.len() + spot);
        let is_sign = |(_, (_, c)): &(usize, (usize, &char))| SIGNS.contains(*c);
        let signs = places.into_iter().zip(&letters).enumerate();
        let found: AddrMap<usize, (usize, usize)> = signs
            .filter(is_sign)
            .filter_map(|(index, (at, _))| Some((known(shared.right_place(index))?, (index, at))))
            .collect();
        let mut placed = Vec::new();
        // The places of the equal names, and whether the source has none for one.
        let mut names: HashMap<_, (Vec<usize>, bool)> = HashMap::new();
        for sign in &self.signs {
            if spots.of_tree.contains_key(&sign.at) {
                continue;
            }
            let spot = known(shared.left_place(sign.at));
            let place = spot.and_then(|spot| Some((spot, *found.get(&spot)?)));
            let place =
                place.filter(|(_, (_, at))| names_there.contains(at) && sign.is_at(text, *at));
            if sign.is_name {
                let equal = names.entry(sign.key()).or_default();
                equal.0.push(sign.at);
                equal.1 |= place.is_none();
            }
            placed.extend(place.map(|place| (sign, place)));
        }
        // Only where the source has a name of something else, the letters tell more than the places of the names.
        placed.sort_by_key(|(sign, _)| sign.is_name);
        let mut left_out = HashSet::new();
        for (sign, (spot, (index, at))) in placed {
            let equal = names.get(&sign.key());
            let equal = equal.filter(|(_, is_open)| *is_open);
            let beside = Beside::of(equal.map_or(&[], |(names, _)| names), sign.at);
            let fit = Fit {
                tree: &self.letters,
                source: &letters,
                index,
            };
            if sign.is_name {
                if left_out.contains(&sign.key()) && !beside.has_better(sign.at, &fit) {
                    spots.of_source.entry(at).or_insert(spot);
                    spots.of_tree.insert(sign.at, spot);
                }
            } else if sign.gives_name && !beside.stands_for(sign.at, &fit) {
                spots.of_source.entry(at).or_insert(spot);
                spots.others.insert(spot);
                left_out.insert(sign.key());
            }
        }
    }
}

/// The equal names of the tree next to a sign.
struct Beside {
    front: Option<usize>,
    behind: Option<usize>,
}

impl Beside {
    fn of(names: &[usize], at: usize) -> Self {
        let (front, behind) = names.split_at(names.partition_point(|name| *name < at));
        Self {
            front: front.last().copied(),
            behind: behind.iter().find(|name| **name != at).copied(),
        }
    }

    /// Whether one of them can stand where the source seems to have the sign at `at`, which it can lack. Then it has the
    /// same letters on its other side.
    fn stands_for(&self, at: usize, fit: &Fit<'_>) -> bool {
        let is_front = |name| fit.in_front(name) >= fit.in_front(at);
        let is_behind = |name| fit.from(name) >= fit.from(at);
        self.front.is_some_and(is_front) || self.behind.is_some_and(is_behind)
    }

    /// Whether the source has more of the letters beside one of them than beside the name at `at`.
    fn has_better(&self, at: usize, fit: &Fit<'_>) -> bool {
        let all = |name| fit.in_front(name) + fit.from(name);
        let mut names = self.front.into_iter().chain(self.behind);
        names.any(|name| all(name) > all(at))
    }
}

/// Compares the letters beside signs of a tree with those beside the one at `index` of its source.
struct Fit<'l> {
    tree: &'l [char],
    source: &'l [char],
    index: usize,
}

impl Fit<'_> {
    /// How many letters in front of the two are the same.
    fn in_front(&self, at: usize) -> usize {
        let tree = self.tree.iter().take(at).rev();
        let source = self.source.iter().take(self.index).rev();
        let pairs = tree.zip(source).take(SEEN);
        pairs.take_while(|(a, b)| a == b).count()
    }

    /// How many letters from the two on are the same.
    fn from(&self, at: usize) -> usize {
        let source = self.source.iter().skip(self.index);
        let pairs = self.tree.iter().skip(at).zip(source).take(SEEN);
        pairs.take_while(|(a, b)| a == b).count()
    }
}

fn is_of_word(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-')
}

/// The word that `text` starts with.
fn word_of(text: &str) -> &str {
    let mut bytes = text.bytes();
    let ascii = bytes.position(|b| !b.is_ascii_alphanumeric());
    let ascii = ascii.unwrap_or(text.len());
    let rest = text.get(ascii..).unwrap_or_default();
    let end = rest.find(|c| !is_of_word(c)).unwrap_or(rest.len()) + ascii;
    // One of these at its end is no part of a name.
    text.get(..end)
        .unwrap_or_default()
        .trim_end_matches(['_', '-'])
}

/// The equal signs of a tree, and the places of those in its source.
type Equal<'t> = (Vec<&'t Sign<'t>>, Vec<usize>);

/// The places of the signs in a source, each with the word behind it.
fn signs_of(text: &str) -> impl Iterator<Item = (usize, (char, &str))> {
    text.match_indices(SIGNS).map(|(at, sign)| {
        let behind = text.get(at + sign.len()..).unwrap_or_default();
        (
            at,
            (sign.chars().next().unwrap_or_default(), word_of(behind)),
        )
    })
}

/// Whether something else than the names of the tree can give an equal one in its source `text`. A letter behind a name makes
/// it a longer one, so only the first one is compared.
pub(super) fn holds_others(names: &Names<'_>, text: &str) -> bool {
    let mut open: HashMap<_, usize> = HashMap::new();
    for (sign, value) in names.spelled() {
        *open.entry((sign, value.chars().next())).or_default() += 1;
    }
    for (at, sign) in text.match_indices(SIGNS) {
        let behind = text.get(at + sign.len()..).unwrap_or_default();
        let key = (
            sign.chars().next().unwrap_or_default(),
            behind.chars().next(),
        );
        if let Some(count) = open.get_mut(&key) {
            let Some(left) = count.checked_sub(1) else {
                return true;
            };
            *count = left;
        }
    }
    open.into_values().any(|count| count > 0)
}

/// Exchanges the places of a name and of another sign where the source holds the two in another order than the tree, such
/// as behind a hard break in a cell. Then it has a name at the other one, which gives none, or an escape at the name, and
/// each one fits at the place of the other.
fn put_right((signs, places): &mut Equal<'_>, text: &str, names_there: &AddrSet<usize>) {
    let is_escaped = |at: usize| text.get(..at).is_some_and(|front| front.ends_with('\\'));
    let mut open: Vec<(usize, &Sign<'_>, usize)> = Vec::new();
    for (index, sign) in signs.iter().enumerate() {
        let Some(at) = places.get(index).copied() else {
            return;
        };
        if names_there.contains(&at) == sign.is_name {
            continue;
        }
        let exchanged = open.pop_if(|(_, other, other_at)| {
            let (name_at, giver) = if sign.is_name {
                (at, *other)
            } else {
                (*other_at, *sign)
            };
            other.is_name != sign.is_name
                && (!giver.gives_name || is_escaped(name_at))
                && sign.is_at(text, *other_at)
                && other.is_at(text, at)
        });
        if let Some((other, ..)) = exchanged {
            places.swap(index, other);
        } else {
            open.push((index, sign, at));
        }
    }
}

/// Whether each of the signs can be the one at its place of `text`. A block can write two of its parts in another order.
fn are_same((signs, places): &Equal<'_>, text: &str) -> bool {
    let is_name = |at: usize| signs.get(at).is_none_or(|sign| sign.is_name);
    let is_there = |(at, sign): (usize, &&Sign<'_>)| {
        let beside = [at.wrapping_sub(1), at + 1].into_iter();
        let beside = beside.filter(|other| !sign.is_name && !is_name(*other));
        let mut there = std::iter::once(at).chain(beside);
        there.any(|at| places.get(at).is_some_and(|place| sign.is_at(text, *place)))
    };
    signs.len() == places.len()
        && signs.iter().all(|sign| !sign.is_longer)
        && signs.iter().enumerate().all(is_there)
}

/// Where the signs of a tree and of its source stand.
#[derive(Default)]
struct Spots {
    /// Those of the names of the tree by their places in its letters.
    of_tree: AddrMap<usize, usize>,
    /// Those of the source by their places in it.
    of_source: AddrMap<usize, usize>,
    /// The spots of the signs that are none of a name of the tree.
    others: AddrSet<usize>,
}

impl Spots {
    /// Adds a sign with its place in the source.
    fn add(&mut self, (sign, at): (&Sign<'_>, usize)) {
        self.of_source.insert(at, sign.at);
        if sign.is_name {
            self.of_tree.insert(sign.at, sign.at);
        } else {
            self.others.insert(sign.at);
        }
    }
}
