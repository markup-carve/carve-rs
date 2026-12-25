//! A private, resolved export view for the render profiles. The caller's tree
//! and the resolved original stay untouched.

use crate::api::{ByteRange, Entry};
use crate::options::{Profile, UrlPolicy};
use crate::tables::{PROFILES, ProfileRow};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

use super::Target;
use super::common::{children, list, sv, ty};
use super::kinds::{
    is_block_type, is_container_kind, is_structural, is_unwritten, writes_fallback,
};
use super::list_table::list_table_rows;
use super::notes::{live_notes, written_losses};
use super::order::{Kind, Order, Reached};
use super::places::Around;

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
    Inline,
    Member,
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
    /// What the nodes around the list or node being filtered are.
    kinds: Vec<Kind>,
    /// The JSON pointer of the list or node being filtered.
    path: String,
    around: Around,
    /// The keys the references outside every note name (C2-H-094).
    live: HashSet<String>,
    /// Each note definition the profile keeps: its key and the keys its references name.
    notes: Vec<(String, Vec<String>)>,
    /// The index in `notes` of the definition being filtered.
    owner: Option<usize>,
    /// Leaves inline lists alone: only blocks are degraded.
    blocks_only: bool,
}

/// The degraded text of inline nodes (C2-H-165).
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
}

/// The source index of each item of a list the pass changed, by the list's
/// address, so a later loss keeps the path of the source tree. The lists sit
/// in object maps, whose entries do not move when their node does.
pub type Origins = HashMap<*const Vec<Value>, Vec<usize>>;

/// What the pass degrades a tree for.
#[derive(Clone, Copy)]
#[non_exhaustive]
pub enum Scope {
    /// The render, which degrades the inline lists itself.
    Blocks,
    Export(Target),
}

/// Degrades, in place, every node of the export's own resolved copy that is
/// outside `profile`.
pub fn apply(
    document: &mut Value,
    profile: Profile,
    text: Text<'_>,
    url_policy: &UrlPolicy,
    scope: Scope,
) -> Applied {
    let none = || Applied {
        losses: Vec::new(),
        live_notes: None,
        origins: Origins::new(),
    };
    if profile == Profile::Full {
        return none();
    }
    let Some(row) = PROFILES.iter().find(|row| row.name == profile.as_str()) else {
        return none();
    };
    let mut filter = Filter {
        row,
        text,
        denied: (profile == Profile::Comment).then_some(url_policy),
        losses: Vec::new(),
        origins: Origins::new(),
        target: match scope {
            Scope::Blocks => Target::Markdown,
            Scope::Export(target) => target,
        },
        kinds: Vec::new(),
        path: String::new(),
        around: Around::default(),
        live: HashSet::new(),
        notes: Vec::new(),
        owner: None,
        blocks_only: matches!(scope, Scope::Blocks),
    };
    let reached = matches!(scope, Scope::Export(_)).then(|| reached_notes(document));
    filter.node(document, 0);
    let keys: Vec<_> = filter.notes.iter().map(|(key, _)| key.clone()).collect();
    let mut live = live_notes(filter.live, filter.notes);
    // An export only drops a note whose references the profile removed.
    if let Some(reached) = reached {
        live.extend(keys.iter().filter(|key| !reached.contains(*key)).cloned());
    }
    Applied {
        losses: written_losses(filter.losses, keys, &live),
        live_notes: Some(live),
        origins: filter.origins,
    }
}

/// The keys of the notes that a reference in the body of `document` reaches (C2-H-094).
fn reached_notes(document: &Value) -> HashSet<String> {
    let mut body = HashSet::new();
    let mut notes: Vec<(String, Vec<String>)> = Vec::new();
    let mut pending = vec![(document, None)];
    while let Some((value, mut owner)) = pending.pop() {
        let key = || sv(value, "key").unwrap_or("").to_string();
        if ty(value) == "footnote" {
            owner = Some(notes.len());
            notes.push((key(), Vec::new()));
        } else if ty(value) == "footnote_ref" {
            match owner.and_then(|at: usize| notes.get_mut(at)) {
                Some((_, refs)) => refs.push(key()),
                None => {
                    body.insert(key());
                }
            }
        }
        let items = value.as_array().into_iter().flatten();
        // As the filter, this does not enter the named slots of an extension, which no export writes.
        let node = value.as_object().filter(|map| map.contains_key("type"));
        let fields = node.into_iter().flat_map(|map| map.values());
        let below = items
            .chain(fields)
            .filter(|v| v.is_array() || v.is_object());
        pending.extend(below.map(|child| (child, owner)));
    }
    // The stack gives the last definition first.
    notes.reverse();
    live_notes(body, notes)
}

/// Whether `profile` admits the block type `kind`, for a definition that stays in the filtered tree.
pub fn admits_block(profile: Profile, kind: &str) -> bool {
    PROFILES
        .iter()
        .find(|row| row.name == profile.as_str())
        .is_none_or(|row| {
            !row.denied_block.contains(&kind)
                && row.allowed_block.is_none_or(|names| names.contains(&kind))
        })
}

/// Whether `profile` admits the inline type `kind` (C2-H-163).
pub fn admits_inline(profile: Profile, kind: &str) -> bool {
    PROFILES
        .iter()
        .find(|row| row.name == profile.as_str())
        .is_none_or(|row| {
            !row.denied_inline.contains(&kind)
                && row.allowed_inline.is_none_or(|names| names.contains(&kind))
        })
}

pub fn comment_denied_link(node: &Value, policy: &UrlPolicy) -> bool {
    ty(node) == "link"
        && !(node.get("key").is_some() && node.get("href").is_none())
        && !crate::html::url::allowed(sv(node, "href").unwrap_or(""), policy)
}

impl Filter<'_> {
    fn node(&mut self, node: &mut Value, depth: usize) {
        let parent = Parent::of(ty(node));
        self.walk(node, parent, depth);
    }

    fn walk(&mut self, node: &mut Value, parent: Parent, depth: usize) {
        let include = parent.include.then(|| Around::include_site(node)).flatten();
        let mut in_children = 0..0;
        let kind = parent
            .kind
            .at(self.target, || list_table_rows(node).is_some());
        let Some(fields) = node.as_object_mut() else {
            return;
        };
        self.kinds.push(kind);
        for (key, value) in fields.iter_mut() {
            // The declarations in `extensions` are no nodes.
            if matches!(key.as_str(), "pos" | "attrs" | "extensions") {
                continue;
            }
            let holds_nodes = match value {
                Value::Array(items) => items.first().is_some_and(Value::is_object),
                Value::Object(_) => value.get("type").is_some(),
                _ => false,
            };
            if !holds_nodes {
                continue;
            }
            let len = self.path.len();
            self.path.push('/');
            self.path.push_str(key);
            let first = self.losses.len();
            let entered = include
                .as_ref()
                .filter(|_| key == "children")
                .map(|(site, file)| self.around.enter_site(*site, file));
            if let Value::Array(items) = value {
                let axis = parent.axis(key, items);
                self.nodes(items, depth + usize::from(parent.container), axis);
            } else {
                self.node(value, depth);
            }
            if let Some(sited) = entered {
                self.around.leave(sited);
            }
            if key == "children" {
                in_children = first..self.losses.len();
            }
            self.path.truncate(len);
        }
        self.kinds.pop();
        if in_children.is_empty() {
            return;
        }
        // C2-X-036: the profile may have emptied the fallback, so this reads what is left of it.
        let fallback = node.get("fallback").map(|_| list(node, "fallback").len());
        if writes_fallback(ty(node), sv(node, "name"), fallback) {
            self.losses.drain(in_children);
        }
    }

    /// Filters a list in place; it is rebuilt only when a node leaves or degrades.
    fn nodes(&mut self, items: &mut Vec<Value>, depth: usize, axis: Axis) {
        if self.blocks_only && matches!(axis, Axis::Inline) {
            return;
        }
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
                Step::Walk => self.walk(node, parent, depth),
                Step::Note => self.note_body(node, depth),
                Step::Flag => self.report(node, block, depth),
                Step::Report => {
                    self.report(node, block, depth);
                    replaced.push((index, Vec::new()));
                }
                Step::Degrade => {
                    self.report(node, block, depth);
                    let degraded = if block {
                        self.degraded_blocks(node)
                    } else {
                        self.degraded_inline(node).into_iter().collect()
                    };
                    replaced.push((index, degraded));
                }
            }
            self.path.truncate(len);
        }
        if replaced.is_empty() {
            return;
        }
        let mut out = Vec::with_capacity(items.len());
        let mut origin = Vec::with_capacity(items.len());
        let mut changes = replaced.into_iter().peekable();
        for (index, node) in std::mem::take(items).into_iter().enumerate() {
            if let Some((_, nodes)) = changes.next_if(|(at, _)| *at == index) {
                origin.extend(std::iter::repeat_n(index, nodes.len()));
                out.extend(nodes);
            } else {
                origin.push(index);
                out.push(node);
            }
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
            return match (outside, kind) {
                (false, _) => Step::Note,
                (true, "abbreviation_def") => Step::Drop,
                (true, "comment") => Step::Flag,
                // The links of an export that name a definition still read its title.
                (true, "link_reference_definition") if !self.blocks_only => Step::Flag,
                (true, _) => Step::Report,
            };
        }
        if outside {
            return Step::Degrade;
        }
        match kind {
            "text" => Step::Keep,
            "footnote_ref" => {
                self.reference(node);
                Step::Keep
            }
            // A denied link under `comment` is written as text, so nothing inside it degrades.
            "link"
                if self
                    .denied
                    .is_some_and(|policy| comment_denied_link(node, policy)) =>
            {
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

    fn reference(&mut self, node: &Value) {
        if ty(node) != "footnote_ref" {
            return;
        }
        let key = sv(node, "key").unwrap_or("").to_string();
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
        let (denied, allowed) = if block {
            (self.row.denied_block, self.row.allowed_block)
        } else {
            (self.row.denied_inline, self.row.allowed_inline)
        };
        denied.contains(&kind)
            || allowed.is_some_and(|names| !names.contains(&kind))
            || self
                .row
                .max_nesting
                .is_some_and(|bound| depth + usize::from(container) > bound)
    }

    fn report(&mut self, node: &Value, block: bool, depth: usize) {
        let kind = profile_type(node, block);
        let allowed = if block {
            self.row.allowed_block
        } else {
            self.row.allowed_inline
        };
        let denied = if block {
            self.row.denied_block
        } else {
            self.row.denied_inline
        };
        let message = if denied.contains(&kind) || allowed.is_some_and(|a| !a.contains(&kind)) {
            format!(
                "Degraded a construct the profile \"{}\" does not allow: {kind}.",
                self.row.name
            )
        } else {
            format!(
                "Degraded {kind} because it exceeds the nesting limit of profile \"{}\" at depth {depth}.",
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
        };
        let order = Order::read(self.target, &self.kinds, &self.path);
        self.losses.push((self.owner, Reached { entry, order }));
    }

    fn degraded_inline(&self, node: &Value) -> Option<Value> {
        let text = self.text.inline_text(node, false);
        (!text.is_empty()).then(|| json!({ "type": "text", "value": text }))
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
                self.text.inlines(children(node), true)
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
                self.text.inlines(children(node), true)
            }
            "div" | "admonition" | "directive" => {
                let title = self.text.inlines(list(node, "title"), true);
                [title, self.block_text(children(node))]
                    .into_iter()
                    .filter(|text| !text.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ")
            }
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
        blocks
            .iter()
            .flat_map(|child| self.degraded_blocks(child))
            .collect()
    }

    fn block_text(&self, nodes: &[Value]) -> String {
        nodes
            .iter()
            .flat_map(|node| self.degraded_blocks(node))
            .map(|paragraph| self.text.inlines(children(&paragraph), true))
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

impl Text<'_> {
    fn inline_text(&self, node: &Value, block: bool) -> String {
        // C2-H-165: inside a block degraded as a whole a note reference takes its C2-H-143 text, which is empty.
        if block && matches!(ty(node), "footnote_ref" | "inline_footnote") {
            return String::new();
        }
        if let Some(text) = inline_leaf(node).or_else(|| self.inline_named(node)) {
            return text;
        }
        if ty(node) == "ruby" {
            return self.ruby_text(node, block);
        }
        if ty(node) == "inline_extension" && sv(node, "name").is_some_and(|name| name.contains('.'))
        {
            return self.inlines(
                node.get("fallback")
                    .and_then(Value::as_array)
                    .map_or_else(|| children(node), Vec::as_slice),
                block,
            );
        }
        self.inlines(children(node), block)
    }

    fn inline_named(&self, node: &Value) -> Option<String> {
        match ty(node) {
            "smart_punctuation" => Some(if self.smart {
                let glyph = sv(node, "glyph")
                    .or_else(|| sv(node, "source"))
                    .unwrap_or("");
                sv(node, "kind")
                    .and_then(crate::ast::SmartPunctuationKind::from_name)
                    .map_or(glyph, |kind| {
                        crate::resolve::plain::quote_glyph(kind, glyph, self.quotes)
                    })
                    .into()
            } else {
                sv(node, "source").unwrap_or("").into()
            }),
            "symbol" => Some(format!(":{}:", sv(node, "name").unwrap_or(""))),
            "xref" => Some(
                sv(node, "href")
                    .and_then(|href| self.xrefs.get(href.trim_start_matches('#')))
                    .cloned()
                    .unwrap_or_else(|| format!("</#{}>", sv(node, "key").unwrap_or(""))),
            ),
            "mention" => Some(format!("@{}", sv(node, "target").unwrap_or(""))),
            "tag" => Some(format!("#{}", sv(node, "name").unwrap_or(""))),
            "footnote_ref" => Some(format!("[^{}]", sv(node, "key").unwrap_or(""))),
            "caption_number" => Some(
                node.get("n")
                    .and_then(Value::as_u64)
                    .map_or_else(|| "#".into(), |number| number.to_string()),
            ),
            "abbreviation" => Some(sv(node, "key").unwrap_or("").into()),
            _ => None,
        }
    }

    pub(super) fn inlines(&self, nodes: &[Value], block: bool) -> String {
        nodes
            .iter()
            .map(|node| self.inline_text(node, block))
            .collect()
    }

    fn ruby_text(&self, node: &Value, block: bool) -> String {
        let mut out = String::new();
        for pair in list(node, "pairs") {
            out.push_str(&self.inlines(list(pair, "base"), block));
            out.push('(');
            out.push_str(&self.inlines(list(pair, "annotation"), block));
            out.push(')');
        }
        out
    }
}

fn inline_leaf(node: &Value) -> Option<String> {
    match ty(node) {
        "image" => Some(format!("[img: {}]", sv(node, "alt").unwrap_or(""))),
        "comment" | "critic_comment" => Some(String::new()),
        "text" | "literal_inline" | "code" | "math" | "raw_inline" => {
            Some(sv(node, "value").unwrap_or("").into())
        }
        "autolink" => Some(
            sv(node, "text")
                .or_else(|| sv(node, "href"))
                .unwrap_or("")
                .into(),
        ),
        "citation_group" => Some(sv(node, "raw").unwrap_or("").into()),
        "non_breaking_space" => Some("\u{a0}".into()),
        "soft_break" | "hard_break" => Some(" ".into()),
        _ => None,
    }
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
    block_extension: bool,
    container: bool,
    include: bool,
}

impl Parent {
    fn of(kind: &str) -> Self {
        let container = is_container_kind(kind);
        Self {
            children: match kind {
                "paragraph" | "cell_paragraph" | "heading" | "definition_term" | "line"
                | "caption_number" | "emphasis" | "strong" | "underline" | "strike"
                | "highlight" | "insert" | "delete" | "subscript" | "superscript"
                | "small_caps" | "span" | "link" | "ruby_pair" | "inline_footnote"
                | "inline_extension" => Axis::Inline,
                "table" | "table_group" | "table_row" => Axis::Member,
                _ => Axis::Block,
            },
            kind: Kind::of(kind),
            block_extension: kind == "block_extension",
            container,
            include: kind == "include",
        }
    }

    fn axis(self, key: &str, items: &[Value]) -> Axis {
        if key == "children" {
            return self.children;
        }
        if matches!(key, "pairs" | "columns") {
            return Axis::Member;
        }
        if matches!(key, "fallback" | "longDescription") && self.block_extension {
            return Axis::Block;
        }
        if items.first().is_some_and(|node| is_block_type(ty(node))) {
            Axis::Block
        } else {
            Axis::Inline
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
    use super::{Scope, Target, Text, apply};
    use crate::api::ByteRange;
    use crate::options::Profile;
    use serde_json::json;
    use std::collections::HashMap;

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
            Scope::Export(Target::Markdown),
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
