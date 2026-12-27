//! A private, resolved export view for the render profiles. The caller's tree
//! and the resolved original stay untouched.

use crate::api::{ByteRange, Entry};
use crate::options::{Profile, UrlPolicy};
use crate::tables::{PROFILES, ProfileRow};
use crate::view::JsonTree;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

use super::Target;
use super::common::{children, each_node, list, sv, ty};
use super::kinds::{is_block_type, is_container_kind, is_structural, is_unwritten};
use super::list_table::list_table_title;
use super::notes::{written_losses, written_notes};
use super::order::{Kind, Order, Reached};
use super::places::Around;

mod leaf;
mod text;
mod walk;
pub(crate) use leaf::{TargetSource, Targets, View};
pub use text::Xref;

enum Step {
    /// Stays as it is, unvisited.
    Keep,
    /// Leaves the view without a report.
    Drop,
    /// Leaves the view with a report.
    Report,
    /// Stays with a report: a comment writes nothing, and its neighbors stay as they are.
    Flag,
    Degrade,
    /// Its lists are filtered.
    Walk,
    /// An unwritten node kept and filtered, a note definition owning its references.
    Note,
}

#[derive(Clone, Copy)]
enum Axis {
    Block,
    Inline(Place),
    Member,
}

/// Where an inline list stands.
#[derive(Clone, Copy)]
enum Place {
    Paragraph,
    /// Another leaf of its own, as a heading or a title.
    Leaf,
    /// In an inline node.
    Nested,
}

struct Filter<'a> {
    row: &'static ProfileRow,
    text: Text<'a>,
    /// The URL policy under `comment`, whose denied links are written as text.
    denied: Option<&'a UrlPolicy>,
    /// Each loss, with the index in `notes` of the definition that holds it.
    losses: Vec<(Option<usize>, Reached)>,
    origins: Origins,
    target: Target,
    /// Whether the notes have the labels of the export; then a reference is one of a note only with a number.
    labeled: bool,
    /// What the nodes around the list or node being filtered are.
    kinds: Vec<Kind>,
    /// The JSON pointer of the list or node being filtered.
    path: String,
    around: Around,
    /// The keys the references outside every note name (C2-H-094).
    live: HashSet<String>,
    /// Each note definition the profile keeps: its key and the keys its references name.
    notes: Vec<(String, Vec<String>)>,
    /// The key of each reference that the profile removes, with the index in `notes` of the definition that holds it.
    gone: Vec<(Option<usize>, String)>,
    /// The index in `notes` of the definition being filtered.
    owner: Option<usize>,
    /// Set for the tree that `render_diff` compares.
    view: Option<View<'a>>,
    /// Inside a link that writes its anchor, set only where that link holds one that can be refused.
    in_link: bool,
    targets: TargetSource<'a>,
    /// The inline nodes that text stands for in the view.
    lost: Vec<Value>,
}

/// The degraded text of inline nodes (C2-H-165).
#[derive(Clone, Copy)]
pub(crate) struct Text<'a> {
    pub xrefs: &'a HashMap<String, String>,
    pub smart: bool,
    /// The quote glyphs of a registered `carve.smartQuotes`, as the exporter writes them.
    pub quotes: Option<&'a crate::resolve::plain::QuoteGlyphs>,
    /// Added to the level a degraded heading writes, when the tree is unshifted.
    pub heading_shift: u8,
}

/// What the profile pass gives an export: its losses and the keys of the
/// notes it still writes.
#[non_exhaustive]
pub struct Applied {
    /// In the order of the export.
    pub(super) losses: Vec<Reached>,
    pub live_notes: Option<HashSet<String>>,
    pub origins: Origins,
    /// The inline nodes that text stands for in a view.
    pub lost: Vec<Value>,
}

/// The source index of each item of a list the pass changed, by the list's
/// address, so a later loss keeps the path of the source tree. The lists sit
/// in object maps, whose entries do not move when their node does.
pub type Origins = HashMap<*const Vec<Value>, Vec<usize>>;

/// What the pass degrades a tree for.
#[derive(Clone, Copy)]
#[non_exhaustive]
pub enum Scope<'a> {
    /// The form in which the HTML render writes the tree, for `render_diff`.
    View(View<'a>),
    Export {
        target: Target,
        labeled: bool,
    },
}

/// Degrades, in place, every node of the export's own resolved copy that is
/// outside `profile`.
pub fn apply(
    document: &mut Value,
    profile: Profile,
    text: Text<'_>,
    url_policy: &UrlPolicy,
    scope: Scope<'_>,
    targets: TargetSource<'_>,
) -> Applied {
    let none = || Applied {
        losses: Vec::new(),
        live_notes: None,
        origins: Origins::new(),
        lost: Vec::new(),
    };
    if profile == Profile::Full {
        return none();
    }
    let Some(row) = row_of(profile) else {
        return none();
    };
    let mut filter = Filter {
        row,
        text,
        denied: (profile == Profile::Comment).then_some(url_policy),
        losses: Vec::new(),
        origins: Origins::new(),
        target: match scope {
            Scope::View(_) => Target::Markdown,
            Scope::Export { target, .. } => target,
        },
        labeled: matches!(scope, Scope::Export { labeled: true, .. }),
        kinds: Vec::new(),
        path: String::new(),
        around: Around::default(),
        live: HashSet::new(),
        notes: Vec::new(),
        gone: Vec::new(),
        owner: None,
        view: match scope {
            Scope::View(view) => Some(view),
            Scope::Export { .. } => None,
        },
        in_link: false,
        targets,
        lost: Vec::new(),
    };
    filter.node(document, 0);
    let keys = filter.notes.iter().map(|(key, _)| key.clone()).collect();
    let mut live = written_notes(filter.live, filter.notes, filter.gone);
    if filter.labeled {
        // A definition without a label is not written.
        live.remove("");
    }
    Applied {
        losses: written_losses(filter.losses, keys, &live),
        live_notes: Some(live),
        origins: filter.origins,
        lost: filter.lost,
    }
}

/// Whether `profile` admits the block type `kind`, for a definition that stays in the filtered tree.
pub fn admits_block(profile: Profile, kind: &str) -> bool {
    row_of(profile).is_none_or(|row| row_admits(row, kind, true))
}

/// Whether `profile` admits the inline type `kind` (C2-H-163).
pub fn admits_inline(profile: Profile, kind: &str) -> bool {
    row_of(profile).is_none_or(|row| row_admits(row, kind, false))
}

fn row_of(profile: Profile) -> Option<&'static ProfileRow> {
    PROFILES.iter().find(|row| row.name == profile.as_str())
}

fn row_admits(row: &ProfileRow, kind: &str, block: bool) -> bool {
    let (denied, allowed) = if block {
        (row.denied_block, row.allowed_block)
    } else {
        (row.denied_inline, row.allowed_inline)
    };
    !denied.contains(&kind) && allowed.is_none_or(|names| names.contains(&kind))
}

pub fn comment_denied_link<T: JsonTree>(node: &T, policy: &UrlPolicy) -> bool {
    let text = |key| node.field(key).and_then(T::string);
    text("type") == Some("link")
        && !(node.field("key").is_some() && node.field("href").is_none())
        && !crate::html::url::allowed(text("href").unwrap_or(""), policy)
}

impl Filter<'_> {
    fn node(&mut self, node: &mut Value, depth: usize) {
        let parent = Parent::of(ty(node));
        self.walk(node, parent, depth);
    }

    /// Filters a list in place; it is rebuilt only when a node leaves or degrades.
    fn nodes(&mut self, items: &mut Vec<Value>, depth: usize, axis: Axis) {
        let empties = matches!(axis, Axis::Inline(place) if self.leaf(items, place));
        let block = matches!(axis, Axis::Block);
        let mut replaced: Vec<(usize, Vec<Value>)> = Vec::new();
        for (index, node) in items.iter_mut().enumerate() {
            let kind = ty(node);
            let step = self.step(node, kind, axis, depth);
            if matches!(step, Step::Keep) {
                continue;
            }
            let parent = Parent::of(kind);
            let len = self.path.len();
            push_index(&mut self.path, index);
            match step {
                Step::Keep => {}
                Step::Drop => replaced.push((index, Vec::new())),
                Step::Walk => self.walk_admitted(node, parent, depth),
                Step::Note => self.note_body(node, depth),
                Step::Flag => self.report(node, block, depth),
                Step::Report => {
                    self.report(node, block, depth);
                    self.remove_references(node);
                    replaced.push((index, Vec::new()));
                }
                Step::Degrade => {
                    self.report(node, block, depth);
                    self.remove_references(node);
                    replaced.push((index, self.degraded(node, block)));
                }
            }
            self.path.truncate(len);
        }
        if !replaced.is_empty() {
            self.replace(items, replaced, block);
        }
        if empties && items.iter().all(leaf::is_break) {
            *items = vec![leaf::nothing()];
        }
    }

    fn replace(&mut self, items: &mut Vec<Value>, replaced: Vec<(usize, Vec<Value>)>, block: bool) {
        let view = self.view.is_some() && !block;
        let mut out = Vec::with_capacity(items.len());
        let mut origin = Vec::with_capacity(items.len());
        let mut changes = replaced.into_iter().peekable();
        for (index, node) in std::mem::take(items).into_iter().enumerate() {
            if let Some((_, nodes)) = changes.next_if(|(at, _)| *at == index) {
                origin.extend(std::iter::repeat_n(index, nodes.len()));
                out.extend(nodes);
                if view {
                    self.lost.push(node);
                }
            } else {
                origin.push(index);
                out.push(node);
            }
        }
        if view && out.is_empty() {
            out.push(leaf::nothing());
        }
        *items = out;
        self.origins.insert(std::ptr::from_ref(items), origin);
    }

    /// What the filter does with one node of a list, from its type read once.
    fn step(&mut self, node: &Value, kind: &str, axis: Axis, depth: usize) -> Step {
        if matches!(axis, Axis::Member) || is_structural(kind) {
            return Step::Walk;
        }
        let outside = self.outside_kind(node, kind, matches!(axis, Axis::Block), depth);
        if is_unwritten(kind) {
            // The diff renders definitions as they are, and notes from the whole trees.
            if self.view.is_some() {
                return Step::Keep;
            }
            return match (outside, kind) {
                (false, _) => Step::Note,
                (true, "abbreviation_def") => Step::Drop,
                // The links of an export that name a definition still read its title.
                (true, "comment" | "link_reference_definition") => Step::Flag,
                (true, _) => Step::Report,
            };
        }
        if outside {
            return Step::Degrade;
        }
        match kind {
            "text" => Step::Keep,
            "footnote_ref" => {
                if let Some(key) = self.note_key(node) {
                    self.reference(key);
                }
                Step::Keep
            }
            // A refused link is written as text, so nothing inside it degrades. In a view it is text by now.
            "link" if self.is_text_link(node) => {
                self.remove_references(node);
                Step::Keep
            }
            _ => Step::Walk,
        }
    }

    /// Filters a kept unwritten node; a note definition owns the references in it.
    fn note_body(&mut self, node: &mut Value, depth: usize) {
        if ty(node) != "footnote" {
            self.node(node, depth);
            return;
        }
        let outer = self.owner.replace(self.notes.len());
        self.notes
            .push((sv(node, "key").unwrap_or("").to_string(), Vec::new()));
        self.node(node, depth);
        self.owner = outer;
    }

    /// The key of the note that `node` refers to.
    fn note_key<T: JsonTree>(&self, node: &T) -> Option<String> {
        let text = |key| node.field(key).and_then(T::string);
        let refers = text("type") == Some("footnote_ref")
            && !(self.labeled && node.field("number").is_none());
        refers.then(|| text("key").unwrap_or("").to_string())
    }

    fn remove_references(&mut self, node: &Value) {
        let mut keys = Vec::new();
        each_node(node, &mut |inner| keys.extend(self.note_key(inner)));
        self.gone
            .extend(keys.into_iter().map(|key| (self.owner, key)));
    }

    fn reference(&mut self, key: String) {
        match self.owner.and_then(|at| self.notes.get_mut(at)) {
            Some((_, refs)) => refs.push(key),
            None => {
                self.live.insert(key);
            }
        }
    }

    fn outside_kind(&self, node: &Value, kind: &str, block: bool, depth: usize) -> bool {
        let container = is_container_kind(kind);
        let kind = profile_kind(node, kind, block);
        !row_admits(self.row, kind, block)
            || self
                .row
                .max_nesting
                .is_some_and(|bound| depth + usize::from(container) > bound)
    }

    fn report(&mut self, node: &Value, block: bool, depth: usize) {
        let kind = profile_type(node, block);
        let message = if row_admits(self.row, kind, block) {
            format!(
                "Degraded {kind} because it exceeds the nesting limit of profile \"{}\" at depth {depth}.",
                self.row.name
            )
        } else {
            format!(
                "Degraded a construct the profile \"{}\" does not allow: {kind}.",
                self.row.name
            )
        };
        let range = node.get("pos").and_then(|pos| {
            Some(ByteRange {
                start_offset: usize::try_from(pos.get("startOffset")?.as_u64()?).ok()?,
                end_offset: usize::try_from(pos.get("endOffset")?.as_u64()?).ok()?,
            })
        });
        let entry = Entry {
            code: "profile-construct-degraded".into(),
            severity: "warning".into(),
            channel: "render-loss".into(),
            message,
            path: Some(self.path.clone()),
            range,
            file: self.around.files.last().cloned(),
            foreign_type: None,
            assessment: None,
            included_by: self.around.chain.clone(),
            holds_fallback: false,
        };
        let order = Order::read(self.target, &self.kinds, &self.path);
        self.losses.push((self.owner, Reached { entry, order }));
    }

    fn degraded(&self, node: &Value, block: bool) -> Vec<Value> {
        if block {
            return self.degraded_blocks(node);
        }
        if let Some(view) = self.view {
            let parts = self.text.parts(node, view.label);
            return parts.into_iter().map(leaf::part).collect();
        }
        let text = self.text.inlines(std::slice::from_ref(node), false);
        if text.is_empty() {
            Vec::new()
        } else {
            vec![leaf::part(text::Part::Text(text))]
        }
    }

    fn block_inlines<T: JsonTree>(&self, nodes: &[T]) -> String {
        self.text
            .text(nodes, true, self.view.map(|view| view.label))
    }

    fn degraded_blocks(&self, node: &Value) -> Vec<Value> {
        let mut out = self.degraded_body(node);
        if let Some(caption) = node.get("caption") {
            for block in children(caption) {
                out.extend(self.degraded_blocks(block));
            }
        }
        out
    }

    fn degraded_body(&self, node: &Value) -> Vec<Value> {
        let text = match ty(node) {
            "heading" => format!(
                "{} {}",
                "#".repeat(
                    usize::try_from(node.get("level").and_then(Value::as_u64).unwrap_or(1))
                        .unwrap_or(1)
                        + usize::from(self.text.heading_shift)
                ),
                self.block_inlines(children(node))
            ),
            // A quote or list item whose blocks leave no text leaves none either.
            "block_quote" => {
                let text = self.block_text(children(node));
                if text.is_empty() {
                    text
                } else {
                    format!("> {text}")
                }
            }
            "list" => children(node)
                .iter()
                .map(|item| self.block_text(children(item)))
                .filter(|text| !text.is_empty())
                .map(|text| format!("- {text}"))
                .collect::<Vec<_>>()
                .join(" "),
            "thematic_break" => "---".into(),
            "code_block" | "raw_block" => sv(node, "value")
                .unwrap_or("")
                .trim_end_matches('\n')
                .into(),
            "paragraph" | "cell_paragraph" | "line" | "definition_term" | "leaf_extension" => {
                self.block_inlines(children(node))
            }
            "div" | "admonition" | "directive" => titled_text(
                self.block_inlines(list(node, "title")),
                self.block_text(children(node)),
            ),
            "include" => crate::write::include_spelling(node),
            "line_block" => self.block_text(children(node)),
            "table" => return self.degraded_table(node),
            "block_extension" => return self.degraded_extension(node),
            _ => {
                return children(node)
                    .iter()
                    .flat_map(|child| self.degraded_blocks(child))
                    .collect();
            }
        };
        paragraph(&text)
    }

    /// One line per row with a hard break between rows; a table that leaves
    /// no text is dropped (C2-H-165).
    fn degraded_table(&self, node: &Value) -> Vec<Value> {
        let mut out = Vec::new();
        let mut text = false;
        for group in children(node) {
            for row in children(group) {
                if ty(row) != "table_row" {
                    continue;
                }
                let line = children(row)
                    .iter()
                    .filter(|cell| cell.get("span").is_none())
                    .map(|cell| self.block_text(children(cell)))
                    .collect::<Vec<_>>()
                    .join(" | ");
                if !out.is_empty() {
                    out.push(json!({ "type": "hard_break" }));
                }
                text |= !line.is_empty();
                out.push(json!({ "type": "text", "value": line }));
            }
        }
        if text {
            vec![json!({ "type": "paragraph", "children": out })]
        } else {
            Vec::new()
        }
    }

    fn degraded_extension(&self, node: &Value) -> Vec<Value> {
        let fallback = list(node, "fallback");
        let blocks = if fallback.is_empty() {
            children(node)
        } else {
            fallback
        };
        if let Some((caption @ [_, ..], _)) = list_table_title(node) {
            return paragraph(&titled_text(
                self.block_inlines(caption),
                self.block_text(blocks),
            ));
        }
        blocks
            .iter()
            .flat_map(|child| self.degraded_blocks(child))
            .collect()
    }

    fn block_text(&self, nodes: &[Value]) -> String {
        nodes
            .iter()
            .flat_map(|node| self.degraded_blocks(node))
            .map(|paragraph| self.block_inlines(children(&paragraph)))
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// The text of a title and of the blocks below it, a space between them.
fn titled_text(title: String, blocks: String) -> String {
    let mut parts = vec![title, blocks];
    parts.retain(|part| !part.is_empty());
    parts.join(" ")
}

fn paragraph(text: &str) -> Vec<Value> {
    if text.is_empty() {
        Vec::new()
    } else {
        vec![json!({ "type": "paragraph", "children": [{ "type": "text", "value": text }] })]
    }
}

/// What the lists of a node need to know of it while they are filtered in place.
#[derive(Clone, Copy)]
struct Parent {
    children: Axis,
    kind: Kind,
    special: Option<Special>,
    container: bool,
}

/// A node whose lists the filter treats in a way of its own.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Special {
    BlockExtension,
    Include,
    Link,
}

impl Parent {
    fn of(kind: &str) -> Self {
        let container = is_container_kind(kind);
        Self {
            children: match kind {
                "paragraph" => Axis::Inline(Place::Paragraph),
                "cell_paragraph" | "heading" | "definition_term" | "line" => {
                    Axis::Inline(Place::Leaf)
                }
                "caption_number" | "emphasis" | "strong" | "underline" | "strike" | "highlight"
                | "insert" | "delete" | "subscript" | "superscript" | "small_caps" | "span"
                | "link" | "ruby_pair" | "inline_footnote" | "inline_extension" => {
                    Axis::Inline(Place::Nested)
                }
                "table" | "table_group" | "table_row" => Axis::Member,
                _ => Axis::Block,
            },
            kind: Kind::of(kind),
            special: match kind {
                "block_extension" => Some(Special::BlockExtension),
                "include" => Some(Special::Include),
                "link" => Some(Special::Link),
                _ => None,
            },
            container,
        }
    }

    fn axis(self, key: &str, items: &[Value]) -> Axis {
        if key == "children" {
            return self.children;
        }
        if matches!(key, "pairs" | "columns") {
            return Axis::Member;
        }
        if matches!(key, "fallback" | "longDescription")
            && self.special == Some(Special::BlockExtension)
        {
            return Axis::Block;
        }
        if items.first().is_some_and(|node| is_block_type(ty(node))) {
            Axis::Block
        } else {
            Axis::Inline(Place::Leaf)
        }
    }
}

/// Appends `/index` without the formatting machinery: the walk does it for every node it enters.
fn push_index(path: &mut String, index: usize) {
    path.push('/');
    let mut scale = 1;
    while scale <= index / 10 {
        scale *= 10;
    }
    while scale > 0 {
        path.push(char::from(
            b'0' + u8::try_from(index / scale % 10).unwrap_or(0),
        ));
        scale /= 10;
    }
}

fn profile_type(node: &Value, block: bool) -> &str {
    profile_kind(node, ty(node), block)
}

fn profile_kind<'k>(node: &Value, kind: &'k str, block: bool) -> &'k str {
    if block
        && matches!(kind, "paragraph" | "code_block" | "block_quote")
        && node.get("caption").is_some()
    {
        "figure"
    } else {
        kind
    }
}

#[cfg(test)]
mod tests {
    use super::{Scope, Target, Targets, Text, apply};
    use crate::api::ByteRange;
    use crate::options::Profile;
    use serde_json::json;
    use std::collections::{HashMap, HashSet};

    #[test]
    fn profile_loss_keeps_the_include_file_and_site() {
        let mut document = json!({
            "type": "document",
            "children": [{
                "type": "include",
                "file": "chapter.crv",
                "pos": { "startOffset": 0, "endOffset": 17 },
                "children": [{
                    "type": "paragraph",
                    "children": [{
                        "type": "raw_inline",
                        "format": "html",
                        "value": "<b>x</b>",
                        "pos": { "startOffset": 0, "endOffset": 14 }
                    }]
                }]
            }]
        });
        let losses = apply(
            &mut document,
            Profile::Article,
            Text {
                xrefs: &HashMap::new(),
                smart: true,
                quotes: None,
                heading_shift: 0,
            },
            &crate::options::UrlPolicy::default(),
            Scope::Export {
                target: Target::Markdown,
                labeled: false,
            },
            &&Targets {
                hidden: HashSet::new(),
                defined: HashSet::new(),
            },
        )
        .losses;
        let diagnostics: Vec<_> = losses.into_iter().map(|loss| loss.entry).collect();
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            diagnostics.first().and_then(|entry| entry.file.as_deref()),
            Some("chapter.crv")
        );
        assert_eq!(
            diagnostics
                .first()
                .and_then(|entry| entry.included_by.first())
                .map(|site| site.range),
            Some(ByteRange {
                start_offset: 0,
                end_offset: 17
            })
        );
    }
}
