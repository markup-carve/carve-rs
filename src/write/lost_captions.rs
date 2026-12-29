//! C2-W-117: the comparison of a group with its parse ends at a lost section or extension, so a caption below one is
//! written once more in a small document of its own, and gets the reports that it has there.

use super::Settings;
use super::hard_break_div::{HARD_BREAKS_CLASS, uses_hard_break_opener};
use super::independent_losses::ancestors;
use super::node::{caption, children, classes, kind, list, pointer, text};
use super::state::Writer;
use super::stray_code::Written;
use super::{Pool, blocks, entry, for_each_owned_node, in_document_order};
use crate::api::Entry;
use crate::ast::NodeKind;
use crate::ast::owned::{Document, Node};
use crate::view::V;
use std::collections::{HashMap, HashSet};

#[path = "lost_captions_alone.rs"]
mod alone;
use alone::Definitions;

const STRUCTURE: &str = "structure-unspellable";

/// What closes the block around a caption.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Holder {
    Quote,
    /// The block ends with its last line.
    Item,
    /// The block has a closing line.
    Fenced,
}

/// The form of a `hardbreaks` div. Its opener makes each line end below it a hard break.
#[derive(Clone, Copy, PartialEq, Eq)]
enum HardBreaks {
    Opener,
    Class,
}

/// Where a block stands.
#[derive(Clone, Copy, Default)]
struct Place {
    holder: Option<Holder>,
    hard_breaks: Option<HardBreaks>,
}

impl Place {
    /// The place of the content of `node`, which is written and stands here.
    fn below(self, w: &Writer<'_>, node: V<'_>) -> Self {
        let holder = match kind(node) {
            NodeKind::BlockQuote => Holder::Quote,
            NodeKind::ListItem | NodeKind::Footnote | NodeKind::DefinitionDescription => {
                Holder::Item
            }
            _ => Holder::Fenced,
        };
        let is_hard = kind(node) == NodeKind::Div && classes(node).contains(&HARD_BREAKS_CLASS);
        let hard_breaks = match self.hard_breaks {
            Some(HardBreaks::Opener) => self.hard_breaks,
            _ if !is_hard => self.hard_breaks,
            _ if uses_hard_break_opener(w, node) => Some(HardBreaks::Opener),
            _ => Some(HardBreaks::Class),
        };
        Self {
            holder: Some(holder),
            hard_breaks,
        }
    }
}

/// A caption below a lost block.
struct LostCaption<'t> {
    path: String,
    caption: V<'t>,
    /// The kind of the block that it stands below.
    host: NodeKind,
    place: Place,
}

/// Finds the captions of a tree below its lost sections and extensions.
struct Finder<'e, 't, 'p> {
    w: Writer<'p>,
    doc: V<'t>,
    /// The paths of the lost nodes.
    lost: HashSet<&'e str>,
    definitions: &'e Definitions<'e>,
}

impl<'e, 't, 'p> Finder<'e, 't, 'p> {
    fn new(
        doc: V<'t>,
        entries: &'e [Entry],
        definitions: &'e Definitions<'e>,
        settings: &Settings,
        pool: &'p Pool,
    ) -> Self {
        let mut w = Writer::new(pool, false);
        entry::configure_extensions(&mut w, settings);
        let lost = entries.iter().filter(|entry| entry.code == STRUCTURE);
        Self {
            w,
            doc,
            lost: lost.filter_map(|entry| entry.path.as_deref()).collect(),
            definitions,
        }
    }

    /// The slot that is written in the place of `node`, which is lost.
    fn slot_in_place(&self, node: V<'_>, path: &str) -> Option<&'static str> {
        match kind(node) {
            NodeKind::Section => Some("children"),
            NodeKind::BlockExtension if self.lost.contains(path) => Some("fallback"),
            _ => None,
        }
    }

    /// The place of the block at `path`, or `None` where it is written as text or not at all.
    fn place_of(&self, path: &str) -> Option<Place> {
        let mut above: Vec<_> = ancestors(path).filter(|path| !path.is_empty()).collect();
        above.reverse();
        let mut place = Place::default();
        for path in above {
            let node = pointer(self.doc, path)?;
            if node.as_array().is_some() || self.slot_in_place(node, path).is_some() {
                continue;
            }
            if !holds_blocks(node) {
                return None;
            }
            place = place.below(&self.w, node);
        }
        Some(place)
    }

    /// The captions below the lost blocks that can lose something.
    fn captions(&self) -> Vec<LostCaption<'t>> {
        let wrappers: HashMap<&str, V<'t>> = self
            .lost
            .iter()
            .filter_map(|path| Some((*path, pointer(self.doc, path)?)))
            .filter(|(path, node)| self.slot_in_place(*node, path).is_some())
            .collect();
        let mut found = Vec::new();
        for (path, node) in &wrappers {
            if !ancestors(path).any(|above| wrappers.contains_key(above))
                && let Some(place) = self.place_of(path)
            {
                self.below(*node, path, place, &mut found);
            }
        }
        found
    }

    /// Adds the captions below the lost block `root` at `path`.
    fn below(&self, root: V<'t>, path: &str, place: Place, found: &mut Vec<LostCaption<'t>>) {
        let mut pending = vec![(root, path.to_string(), place)];
        while let Some((node, path, place)) = pending.pop() {
            let in_place = self.slot_in_place(node, &path);
            if in_place.is_none() {
                found.extend(self.lost_caption(node, &path, place));
                if !holds_blocks(node) {
                    continue;
                }
            }
            let inside = match in_place {
                Some(_) => place,
                None => place.below(&self.w, node),
            };
            let slot = in_place.unwrap_or("children");
            for (at, child) in list(node, slot).into_iter().flatten().enumerate() {
                pending.push((child, format!("{path}/{slot}/{at}"), inside));
            }
        }
    }

    /// The caption of the block `node` at `path`, if it can lose something.
    fn lost_caption(&self, node: V<'t>, path: &str, place: Place) -> Option<LostCaption<'t>> {
        let (caption, path) = caption_at(node, path)?;
        let is_kept = |caption| {
            plain_text(caption).is_some_and(|text| self.definitions.terms_in(text).is_empty())
        };
        (!children(caption).is_empty() && !is_kept(caption)).then(|| LostCaption {
            path,
            caption,
            host: kind(node),
            place,
        })
    }
}

/// The caption that the block `node` at `path` is written with, and its path.
pub(super) fn caption_at<'t>(node: V<'t>, path: &str) -> Option<(V<'t>, String)> {
    let found = blocks::written_caption(node)?;
    let path = match caption(node) {
        Some(_) => format!("{path}/caption"),
        None => format!("{path}/fallback/0/caption"),
    };
    Some((found, path))
}

/// Whether the blocks in `node` are written as blocks.
fn holds_blocks(node: V<'_>) -> bool {
    matches!(
        kind(node),
        NodeKind::BlockQuote
            | NodeKind::List
            | NodeKind::ListItem
            | NodeKind::DefinitionList
            | NodeKind::DefinitionDescription
            | NodeKind::Div
            | NodeKind::Admonition
            | NodeKind::Directive
            | NodeKind::FigureGroup
            | NodeKind::Footnote
    )
}

/// The text of a caption that is one text of plain words, which a source without abbreviations gives back.
fn plain_text(caption: V<'_>) -> Option<&str> {
    let only_child = |node: V<'_>, content: &str| {
        let mut is_bare = true;
        node.each(&mut |field, _| {
            is_bare &= field == content || matches!(field, "type" | "pos" | "segments");
        });
        is_bare
    };
    let block = children(caption).single()?;
    let inline = children(block).single()?;
    let is_plain = kind(block) == NodeKind::Paragraph
        && kind(inline) == NodeKind::Text
        && only_child(caption, "children")
        && only_child(block, "children")
        && only_child(inline, "value")
        && text(inline)
            .split(' ')
            .all(|word| !word.is_empty() && word.bytes().all(|byte| byte.is_ascii_alphanumeric()));
    is_plain.then(|| text(inline))
}

/// The lines of a source without indent and quote marks, by what they are without their escapes.
struct Lines<'s>(HashMap<String, HashSet<&'s str>>);

impl<'s> Lines<'s> {
    fn of(source: &'s str) -> Self {
        let mut lines: HashMap<_, HashSet<_>> = HashMap::new();
        for line in source.split('\n').map(content) {
            lines
                .entry(line.replace('\\', ""))
                .or_default()
                .insert(line);
        }
        Self(lines)
    }

    /// `None` where `line` is not among them, and else whether it has all its escapes there and maybe more. Nothing says
    /// which of the same lines is the one of the caption, so that holds for each of them.
    fn have_escapes(&self, line: &str) -> Option<bool> {
        let same = self.0.get(&line.replace('\\', ""))?;
        Some(same.iter().all(|own| has_escapes(own, line)))
    }

    /// The same for the lines of the only caption of `source`.
    fn have_caption(&self, source: &str, place: Place) -> Option<bool> {
        let is_closer = |line: &str| line.len() > 2 && line.bytes().all(|byte| byte == b':');
        let mut own = source.split('\n').map(content);
        let first = own.find(|line| line.starts_with('^'))?;
        std::iter::once(first)
            .chain(own.filter(|line| place.holder.is_none() || !is_closer(line)))
            .try_fold(true, |all, line| Some(self.have_escapes(line)? && all))
    }
}

/// The content of a line behind its indent and quote marks.
fn content(line: &str) -> &str {
    line.trim_start_matches([' ', '\t', '>'])
}

/// Whether `line` has each escape of `other`, which differs from it only in escapes.
fn has_escapes(line: &str, other: &str) -> bool {
    let mut rest = line.bytes();
    other
        .bytes()
        .all(|byte| rest.by_ref().find(|own| *own == byte || *own != b'\\') == Some(byte))
}

/// The reports of the write of a caption alone, at their places in the whole tree.
struct Alone {
    entries: Vec<Entry>,
    /// The nodes whose reports of the whole write these ones replace, or `None` for all below the caption. A report on
    /// what is around the caption stands for losses in it that have none of their own.
    replaced: Option<HashSet<String>>,
}

impl Alone {
    /// `entries` are those of a write where the caption stands below `host`, and `path` is its place in `doc`. With
    /// `is_added` they replace nothing.
    fn new(doc: V<'_>, path: &str, host: &str, entries: Vec<Entry>, is_added: bool) -> Self {
        let count = entries.len();
        let own: Vec<_> = entries
            .into_iter()
            .filter_map(|mut entry| {
                let below = entry.path.as_deref()?.strip_prefix(host)?;
                let below = below.strip_prefix("/caption")?;
                let is_below = below.is_empty() || below.starts_with('/');
                let moved = is_below.then(|| format!("{path}{below}"))?;
                entry.path = Some(moved);
                Some(entry)
            })
            .collect();
        let is_lost =
            |entry: &Entry| entry.code == STRUCTURE && entry.path.as_deref() == Some(path);
        let is_whole = own.len() == count || own.iter().any(is_lost);
        let replaced = (is_added || !is_whole).then(|| {
            let own = own.iter().filter(|_| !is_added);
            let paths = own.filter_map(|entry| entry.path.as_deref());
            paths.map(|path| node_path(doc, path).to_string()).collect()
        });
        Self {
            entries: own,
            replaced,
        }
    }

    fn replaces(&self, doc: V<'_>, path: &str) -> bool {
        let nodes = self.replaced.as_ref();
        nodes.is_none_or(|nodes| nodes.contains(node_path(doc, path)))
    }
}

/// The path of the node that a report at `path` names, itself or with one of its fields.
fn node_path<'p>(doc: V<'_>, path: &'p str) -> &'p str {
    let is_node =
        |path: &&str| pointer(doc, path).is_some_and(|value| kind(value) != NodeKind::Unknown);
    std::iter::once(path)
        .chain(ancestors(path))
        .find(is_node)
        .unwrap_or_default()
}

/// The captions at the paths of `captions`, from the owned tree.
fn owned_captions(document: &Document, captions: &[LostCaption<'_>]) -> HashMap<String, Node> {
    let mut wanted: HashSet<&str> = captions.iter().map(|lost| lost.path.as_str()).collect();
    let mut found = HashMap::new();
    for_each_owned_node(document, &mut |node, path| {
        if wanted.remove(path) {
            found.insert(path.to_string(), node.clone());
        }
        wanted.is_empty()
    });
    found
}

/// `written`, the write of `document` with the view `doc`, where each caption below a lost block has the reports that it
/// has outside of that block. `write` writes a small document.
pub(crate) fn with_lost_captions(
    document: &Document,
    doc: V<'_>,
    settings: &Settings,
    written: Written,
    write: impl Fn(Document) -> Option<Written>,
) -> Written {
    let pool = Pool::new();
    let definitions = Definitions::of(document);
    let captions = Finder::new(doc, &written.1, &definitions, settings, &pool).captions();
    if captions.is_empty() {
        return written;
    }
    let (source, mut entries) = written;
    let lines = Lines::of(&source);
    let mut owned = owned_captions(document, &captions);
    let mut found = HashMap::new();
    for lost in &captions {
        let Some(caption) = owned.remove(&lost.path) else {
            continue;
        };
        let small = definitions.document_of(document, lost, caption);
        // What is lost with more escapes than in the whole write is lost there too.
        if let Some((own, reports)) = write(small.document)
            && let Some(is_whole) = lines.have_caption(&own, lost.place)
        {
            let alone = Alone::new(doc, &lost.path, &small.host, reports, !is_whole);
            found.insert(lost.path.as_str(), alone);
        }
    }
    entries.retain(|entry| {
        let path = entry.path.as_deref().unwrap_or("");
        let mut above = std::iter::once(path).chain(ancestors(path));
        let alone = above.find_map(|at| found.get(at));
        alone.is_none_or(|alone| !alone.replaces(doc, path))
    });
    let mut added: Vec<_> = found
        .into_values()
        .flat_map(|alone| alone.entries)
        .collect();
    let mut named: HashSet<_> = entries
        .iter()
        .filter_map(|entry| entry.path.as_deref())
        .collect();
    let is_new: Vec<_> = added
        .iter()
        .map(|entry| entry.path.as_deref().is_none_or(|path| named.insert(path)))
        .collect();
    let mut is_new = is_new.into_iter();
    added.retain(|_| is_new.next().unwrap_or(true));
    entries.extend(added);
    (source, in_document_order(doc, entries))
}
