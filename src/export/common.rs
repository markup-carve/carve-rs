//! What the Markdown, plain-text and ANSI exports share: the resolved copy
//! of the tree, the loss record and the text of the nodes whose output does
//! not depend on the target.

use super::definitions::ScopedDefinitions;
use super::list_table::{Converted, list_table_rows};
use super::order::{Order, Reached, merged};
use super::places::{NodeId, Place, locations, range_of};
use super::{ExportOptions, Target};
use crate::api::{ByteRange, Entry, Error};
use crate::options::UrlPolicy;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use typed_arena::Arena;

/// The bound of a recursive walk, above the parser's own nesting limit, for supplied trees.
pub const MAX_EXPORT_DEPTH: usize = 1000;

pub fn ty(node: &Value) -> &str {
    node.get("type").and_then(Value::as_str).unwrap_or("")
}

pub fn sv<'v>(node: &'v Value, key: &str) -> Option<&'v str> {
    node.get(key).and_then(Value::as_str)
}

pub fn list<'v>(node: &'v Value, key: &str) -> &'v [Value] {
    node.get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

pub fn children(node: &Value) -> &[Value] {
    list(node, "children")
}

pub fn flag(node: &Value, key: &str) -> bool {
    node.get(key).and_then(Value::as_bool).unwrap_or(false)
}

pub fn int(node: &Value, key: &str) -> Option<i64> {
    node.get(key).and_then(Value::as_i64)
}

/// A node slot that may be absent.
pub fn slot<'v>(node: &'v Value, key: &str) -> Option<&'v Value> {
    node.get(key).filter(|v| v.is_object())
}

struct Loss<'v> {
    code: &'static str,
    severity: &'static str,
    message: String,
    node: NodeId<'v>,
    /// The type of a `node` that is not in the tree, and what it was made of.
    source: Option<(Converting<'v>, String)>,
    stand: Stand,
    range: Option<ByteRange>,
}

/// What the export wrote of a node before it reported a loss at it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Stand {
    Nothing,
    Caption,
    All,
}

/// The list table that is written as the table made of it, and the item of the cell being written.
#[derive(Clone, Copy)]
pub(super) struct Converting<'v> {
    pub table: NodeId<'v>,
    pub cell: Option<NodeId<'v>>,
}

impl Loss<'_> {
    /// Where the export reported the loss, at the place of its node or, if that is not `known`, of what the node
    /// was made of.
    fn order(&self, place: &Place, known: bool) -> Order {
        let made = self.source.as_ref().filter(|_| !known);
        if self.code == "markdown-caption-flattened" {
            place.order.at_caption()
        } else if made.is_some_and(|(made, kind)| {
            made.cell.is_some() && !matches!(kind.as_str(), "table_row" | "table_cell")
        }) {
            // Content made for the cell stands behind what the profile lost in it.
            place.order.at_end()
        } else {
            match self.stand {
                Stand::Nothing => place.order.clone(),
                Stand::Caption => place.order.past_caption(),
                Stand::All => place.order.at_end(),
            }
        }
    }

    fn entry(&self, place: Option<&Place>) -> Entry {
        Entry {
            code: self.code.into(),
            severity: self.severity.into(),
            channel: "render-loss".into(),
            message: self.message.clone(),
            path: Some(place.map(|p| p.path.clone()).unwrap_or_default()),
            range: place.and(self.range),
            file: place.and_then(|p| p.file.clone()),
            foreign_type: None,
            assessment: None,
            included_by: place.map(|p| p.chain.clone()).unwrap_or_default(),
            mark: crate::api::WriterMark::None,
        }
    }
}

/// The state of one export run.
#[non_exhaustive]
pub struct Exporter<'v> {
    pub target: Target,
    pub document: &'v Value,
    /// The text of each cross-reference target, by id (C2-H-096).
    pub xref_text: HashMap<String, String>,
    /// The top-level link reference definitions, first of each key.
    definitions: HashMap<&'v str, &'v Value>,
    /// C2-N-053: the definition a reference inside an expanded include resolves to.
    scoped_definitions: ScopedDefinitions<'v>,
    /// The nodes made for the export, which live as long as those of the document.
    pub made: &'v Arena<Value>,
    /// The expansion of each top-level abbreviation definition, first of each key.
    abbreviations: HashMap<String, String>,
    pub smart_typography: bool,
    pub quote_glyphs: Option<crate::resolve::plain::QuoteGlyphs>,
    pub url_policy: UrlPolicy,
    pub heading_shift: u8,
    pub shift_reported: bool,
    losses: Vec<Loss<'v>>,
    pub converting: Option<Converting<'v>>,
    /// Bytes of derived text still allowed in this run.
    pub derived_left: usize,
    pub derived_limit: usize,
    pub derived_reported: bool,
    pub depth: usize,
    pub link_depth: usize,
    /// The `comment` profile writes a link with a denied destination as its text.
    pub profile: crate::options::Profile,
    /// Under a profile, the keys of the notes that are still written (C2-H-094).
    pub live_notes: Option<HashSet<String>>,
    /// C2-N-098: the notes have the labels of an export with included files, and a reference of a note has a number.
    pub labeled: Option<HashSet<String>>,
    /// Under a profile, the source index of each item of a list it changed.
    pub origins: super::profile::Origins,
    pub social: Option<crate::options::Social>,
    pub social_resolvers: Option<crate::options::SocialResolvers>,
}

/// C2-H-201: the derived-text budget of one export, scaled by the source length;
/// a decoded tree's claimed length counts at most the JSON text it was read from.
pub fn derived_budget(document: &Value, json_source_len: Option<usize>) -> usize {
    let claimed = document
        .get("srcByteLength")
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .unwrap_or(0);
    let bytes = json_source_len.map_or(claimed, |json| claimed.min(json));
    crate::tables::DERIVED_TEXT_BYTES.max(bytes.saturating_mul(crate::tables::DERIVED_TEXT_FACTOR))
}

impl<'v> Exporter<'v> {
    /// The definition a link or image reference resolves to.
    pub fn definition_of(&self, node: &Value) -> Option<&'v Value> {
        if let Some(definition) = self.scoped_definitions.get(node) {
            return Some(definition);
        }
        self.definitions.get(sv(node, "key")?).copied()
    }

    pub fn new(
        target: Target,
        document: &'v Value,
        made: &'v Arena<Value>,
        xref_text: HashMap<String, String>,
        options: &ExportOptions,
    ) -> Self {
        let mut definitions = HashMap::new();
        let mut abbreviations = HashMap::new();
        for child in children(document) {
            if ty(child) == "link_reference_definition"
                && let Some(key) = sv(child, "key")
            {
                definitions.entry(key).or_insert(child);
            } else if ty(child) == "abbreviation_def"
                && let (Some(key), Some(expansion)) = (sv(child, "key"), sv(child, "expansion"))
            {
                abbreviations
                    .entry(key.to_string())
                    .or_insert_with(|| expansion.to_string());
            }
        }
        let derived = derived_budget(document, None);
        Self {
            target,
            document,
            xref_text,
            definitions,
            scoped_definitions: ScopedDefinitions::of(document),
            made,
            abbreviations,
            smart_typography: options.smart_typography,
            quote_glyphs: options.glyphs(),
            url_policy: options.url_policy.clone(),
            heading_shift: options.heading_shift.unwrap_or(0),
            shift_reported: false,
            losses: Vec::new(),
            converting: None,
            derived_left: derived,
            derived_limit: derived,
            derived_reported: false,
            depth: 0,
            link_depth: 0,
            profile: options.profile,
            live_notes: None,
            labeled: None,
            origins: super::profile::Origins::new(),
            social: options.social.clone(),
            social_resolvers: options.social_resolvers.clone(),
        }
    }

    /// The expansion of an abbreviation: its own, or its definition's where the parse
    /// left it off at the derived-text budget, so the export still charges and reports it.
    pub fn expansion(&self, node: &Value) -> Option<String> {
        sv(node, "expansion")
            .or_else(|| {
                sv(node, "key")
                    .and_then(|key| self.abbreviations.get(key))
                    .map(String::as_str)
            })
            .map(str::to_string)
    }

    /// The references in the copies that `converted` made resolve as their originals do.
    pub fn copy_definitions(&mut self, converted: &Converted<'v>) {
        self.scoped_definitions.copy(converted);
    }

    pub fn loss(&mut self, node: &'v Value, code: &'static str, message: impl Into<String>) {
        self.push(node, code, "warning", message.into());
    }

    fn push(
        &mut self,
        node: &'v Value,
        code: &'static str,
        severity: &'static str,
        message: String,
    ) {
        self.losses.push(Loss {
            code,
            severity,
            message,
            node: NodeId::of(node),
            source: self.converting.map(|at| (at, ty(node).to_string())),
            stand: Stand::Nothing,
            range: range_of(node),
        });
    }

    /// The losses from `first` on were reported on a temporary tree, whose nodes `originals` finds in the one it was
    /// copied from.
    pub fn reported_on_copies(
        &mut self,
        first: usize,
        originals: impl FnOnce(&HashSet<NodeId<'v>>) -> HashMap<NodeId<'v>, NodeId<'v>>,
    ) {
        let losses = self.losses.get_mut(first..).unwrap_or_default();
        if losses.is_empty() {
            return;
        }
        let originals = originals(&losses.iter().map(|loss| loss.node).collect());
        for loss in losses {
            loss.node = originals.get(&loss.node).copied().unwrap_or(loss.node);
        }
    }

    /// The losses from `first` on were reported behind the content of their node.
    pub fn reported_behind(&mut self, first: usize) {
        for loss in self.losses.iter_mut().skip(first) {
            loss.stand = Stand::All;
        }
    }

    /// The losses at `host` from `first` on were reported behind its caption.
    pub fn reported_past_caption(&mut self, first: usize, host: NodeId<'v>) {
        let losses = self.losses.iter_mut().skip(first);
        for loss in losses.filter(|loss| loss.node == host) {
            if loss.stand == Stand::Nothing {
                loss.stand = Stand::Caption;
            }
        }
    }

    /// The item that the next losses on a made row or cell stand at.
    pub fn converting_cell(&mut self, item: Option<NodeId<'v>>) {
        if let Some(converting) = &mut self.converting {
            converting.cell = item;
        }
    }

    pub fn loss_count(&self) -> usize {
        self.losses.len()
    }

    /// C2-T-084: takes back the loss of each abbreviation definition whose key and expansion are in `used`.
    pub fn drop_used_definitions(&mut self, used: &HashSet<(&'v str, String)>) {
        if used.is_empty() {
            return;
        }
        self.losses.retain(|loss| {
            let node = loss.node.node();
            loss.code != "markdown-abbreviation-dropped"
                || !sv(node, "key")
                    .zip(sv(node, "expansion"))
                    .is_some_and(|(key, expansion)| used.contains(&(key, expansion.to_string())))
        });
    }

    pub fn truncate_losses(&mut self, len: usize) {
        self.losses.truncate(len);
    }

    /// Descends one level of the tree, refusing a supplied tree nested past [`MAX_EXPORT_DEPTH`].
    pub fn enter(&mut self) -> Result<(), Error> {
        if self.depth >= MAX_EXPORT_DEPTH {
            return Err(Error::option(
                "document",
                format!("nested deeper than {MAX_EXPORT_DEPTH} levels"),
            ));
        }
        self.depth += 1;
        Ok(())
    }

    pub fn leave(&mut self) {
        self.depth -= 1;
    }

    /// Takes `text` from the budget of derived text (C2-H-201). Past the
    /// budget the caller writes the plain form, and the first such
    /// occurrence is reported.
    pub fn draw_derived(&mut self, node: &'v Value, text: &str) -> bool {
        self.draw_derived_at(text, |_| NodeId::of(node))
    }

    /// As [`Self::draw_derived`], with the node made only where it is reported.
    pub fn draw_derived_at(&mut self, text: &str, node: impl FnOnce(&Self) -> NodeId<'v>) -> bool {
        let cost = text.len();
        if cost <= self.derived_left {
            self.derived_left -= cost;
            return true;
        }
        // C2-I-098: a later node that fits what remains still draws on it.
        if !self.derived_reported {
            self.derived_reported = true;
            self.loss(
                node(self).node(),
                "derived-text-budget",
                format!(
                    "Wrote an abbreviation or a cross-reference in its plain form: the derived text of this render reached its budget of {} bytes",
                    self.derived_limit
                ),
            );
        }
        false
    }

    /// The destination of a link or an image, empty where the URL policy
    /// denies its scheme (reported on `node`).
    pub fn allowed_destination(&mut self, url: &str, node: &'v Value) -> String {
        if crate::html::url::allowed(url, &self.url_policy) {
            return url.to_string();
        }
        let message = if ty(node) == "image" {
            "Blanked a denied image source"
        } else {
            "Blanked a denied destination scheme"
        };
        self.push(node, "destination-denied", "error", message.into());
        String::new()
    }

    /// C2-H-163: whether `comment` writes the link or autolink `node` as its text.
    pub fn is_comment_text<T: crate::view::JsonTree>(&self, node: &T) -> bool {
        self.profile == crate::options::Profile::Comment
            && super::profile::comment_denied_link(node, &self.url_policy)
    }

    /// C2-H-163: reports the refused destination under `comment` and gives the text that stands for the link, or `None`
    /// for any other link.
    pub fn comment_link_text(&mut self, node: &'v Value) -> Option<String> {
        let text = self.refused_link_text(node)?;
        self.allowed_destination(sv(node, "href").unwrap_or(""), node);
        Some(text)
    }

    /// [`Shared::comment_link_text`] without the report.
    pub fn refused_link_text<T: crate::view::JsonTree>(&self, node: &T) -> Option<String> {
        if !self.is_comment_text(node) {
            return None;
        }
        let value = |key| node.field(key).and_then(T::string);
        if value("type") == Some("autolink") {
            let text = value("text").or_else(|| value("href"));
            return Some(text.unwrap_or("").into());
        }
        let text = super::profile::Text {
            xrefs: &self.xref_text,
            smart: self.smart_typography,
            quotes: self.quote_glyphs.as_ref(),
            heading_shift: 0,
        };
        let children = node.field("children").and_then(T::items);
        Some(text.inlines(children.unwrap_or(&[]), false))
    }

    pub fn raw_dropped(&mut self, node: &'v Value, block: bool) {
        let message = format!(
            "Dropped {} raw format \"{}\" while rendering {}",
            if block { "block" } else { "inline" },
            sv(node, "format").unwrap_or(""),
            self.target.as_str()
        );
        self.loss(node, "raw-format-dropped", message);
    }

    pub fn smart_text<'n>(&'n self, node: &'n Value) -> &'n str {
        if self.smart_typography {
            let glyph = sv(node, "glyph")
                .or_else(|| sv(node, "source"))
                .unwrap_or("");
            if self.quote_glyphs.is_none() {
                return glyph;
            }
            sv(node, "kind")
                .and_then(crate::ast::SmartPunctuationKind::from_name)
                .map_or(glyph, |kind| {
                    crate::resolve::plain::quote_glyph(kind, glyph, self.quote_glyphs.as_ref())
                })
        } else {
            sv(node, "source").unwrap_or("")
        }
    }

    /// The text a cross-reference stands for, or its source where it found no target.
    pub fn xref_text(&mut self, node: &'v Value) -> (String, bool) {
        let key = sv(node, "key").unwrap_or("");
        let text = sv(node, "href")
            .and_then(|href| self.xref_text.get(href.strip_prefix('#').unwrap_or(href)))
            .cloned();
        let Some(text) = text else {
            return (format!("</#{key}>"), false);
        };
        if self.draw_derived(node, &text) {
            (text, true)
        } else {
            (key.to_string(), true)
        }
    }

    /// C2-H-133: an include that was not expanded is written as its source line, and reported.
    pub fn unexpanded_include(&mut self, node: &'v Value) -> String {
        let path = sv(node, "path").unwrap_or("");
        self.loss(
            node,
            "include-unresolved",
            format!("Include \"{path}\" could not be resolved."),
        );
        crate::write::include_spelling(node)
    }

    /// The losses of the run with their positions (C2-A-173): the pointer of
    /// each node, its byte range and the file an include around it names.
    /// C2-H-205: the losses of the `profile` stand where the export reaches their nodes.
    pub fn diagnostics(&self, profile: Vec<Reached>) -> Vec<Entry> {
        if self.losses.is_empty() {
            return profile.into_iter().map(|loss| loss.entry).collect();
        }
        let nodes = self.losses.iter().map(|loss| loss.node);
        let sources = self
            .losses
            .iter()
            .filter_map(|loss| Some(loss.source.as_ref()?.0))
            .flat_map(|made| [Some(made.table), made.cell])
            .flatten();
        let targets: Vec<_> = nodes.chain(sources).collect();
        let found = locations(self.document, &targets, &self.origins, self.target);
        let written = self.losses.iter().map(|loss| {
            let node = |at: NodeId<'v>| found.get(&at);
            let place = node(loss.node);
            let reached = place.or_else(|| {
                let made = loss.source.as_ref()?.0;
                made.cell.and_then(node).or_else(|| node(made.table))
            });
            let order = reached.map(|p| loss.order(p, place.is_some()));
            (loss.entry(place), order)
        });
        merged(profile, written)
    }
}

/// C2-H-086: the label part of an unresolved reference, as typed.
pub fn reference_label(node: &Value, key: &str) -> String {
    let label = match sv(node, "refForm") {
        Some("collapsed") => "[]".into(),
        Some("shortcut") => String::new(),
        _ => format!("[{key}]"),
    };
    label + &attribute_block_text(node)
}

/// C2-H-139: the attribute block of an unresolved reference as text, in the
/// fixed order of C2-I-088 (carve#7145).
fn attribute_block_text(node: &Value) -> String {
    let attrs = node.get("attrs");
    let mut parts = Vec::new();
    if let Some(id) = attrs.and_then(|a| sv(a, "id")) {
        parts.push(format!("#{id}"));
    }
    for class in attrs.map_or(&[][..], |attrs| list(attrs, "classes")) {
        parts.push(format!(".{}", class.as_str().unwrap_or("")));
    }
    if let Some(lang) = sv(node, "lang") {
        parts.push(format!(":{lang}"));
    }
    for pair in attrs.map_or(&[][..], |attrs| list(attrs, "keyValues")) {
        let key = pair.get(0).and_then(Value::as_str).unwrap_or("");
        let value = pair.get(1).and_then(Value::as_str).unwrap_or("");
        parts.push(if value.is_empty() {
            key.to_string()
        } else {
            format!("{key}={}", crate::html::bare_or_quoted(value))
        });
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!("{{{}}}", parts.join(" "))
    }
}

/// Whether a link or an image is a reference that found no definition.
pub fn is_unresolved(node: &Value) -> bool {
    node.get("key").is_some()
        && if ty(node) == "link" {
            node.get("href").is_none()
        } else {
            node.get("src").is_none()
        }
}

fn is_blank(value: &str) -> bool {
    value.bytes().all(|b| b == b' ' || b == b'\t')
}

/// Whether the line that starts beside `from` and runs in the direction
/// `step` holds only comments and spaces.
fn comment_only_line(
    nodes: &[&Value],
    from: isize,
    step: isize,
    at_end: bool,
    nested: bool,
) -> bool {
    let mut comment = false;
    let mut at = from;
    while let Some(node) = usize::try_from(at).ok().and_then(|i| nodes.get(i)) {
        match ty(node) {
            "comment" => comment = true,
            "soft_break" | "hard_break" => return comment && !at_end,
            "text" if is_blank(sv(node, "value").unwrap_or("")) => {}
            _ => return false,
        }
        at += step;
    }
    comment && !nested
}

/// C2-H-069: a comment-only line takes one line break with it, the one
/// behind it, or the one before it where the content ends with the comment.
#[allow(clippy::cast_possible_wrap)]
pub fn is_skipped_break(nodes: &[&Value], at: usize, nested: bool) -> bool {
    let at = at as isize;
    comment_only_line(nodes, at - 1, -1, false, nested)
        || comment_only_line(nodes, at + 1, 1, true, nested)
}

/// The footnote definitions of the document in source order, the first of each
/// key only; under a profile only those in `live_notes`.
pub fn footnote_definitions<'v>(x: &Exporter<'v>) -> Vec<&'v Value> {
    let live = x.live_notes.as_ref();
    let mut keys = HashSet::new();
    let mut found = Vec::new();
    let mut add = |child| {
        let key = sv(child, "key").unwrap_or("");
        let written = x.labeled.is_none() || !key.is_empty();
        if written && live.is_none_or(|live| live.contains(key)) && keys.insert(key) {
            found.push(child);
        }
    };
    if x.labeled.is_none() {
        let top = children(x.document).iter();
        top.filter(|child| ty(child) == "footnote").for_each(add);
        return found;
    }
    // Each node, and whether it stands at the top of a file, where alone a definition counts.
    let mut pending = Vec::new();
    pending.extend(children(x.document).iter().rev().map(|child| (child, true)));
    while let Some((node, top)) = pending.pop() {
        if top && ty(node) == "footnote" {
            add(node);
        }
        let is_file = ty(node) == "include";
        for list in written_blocks(x, node).into_iter().rev() {
            pending.extend(list.iter().rev().map(|child| (child, is_file)));
        }
    }
    found
}

/// The lists of blocks below a node that the export writes.
pub(super) fn written_blocks<'v>(x: &Exporter<'v>, node: &'v Value) -> [&'v [Value]; 2] {
    match ty(node) {
        "paragraph" | "heading" | "code_block" | "snippet_definition" => [&[], &[]],
        "block_extension" => {
            let rows = x.target == Target::Markdown && list_table_rows(node).is_some();
            match node.get("slots").filter(|_| rows) {
                Some(slots) => [list(slots, "caption"), list(slots, "rows")],
                None if list(node, "fallback").is_empty() => [children(node), &[]],
                None => [list(node, "fallback"), &[]],
            }
        }
        _ => [children(node), &[]],
    }
}

/// Whether the export writes a footnote reference as one; `footnotes` holds the keys of the definitions.
pub fn finds_note(x: &Exporter<'_>, node: &Value, footnotes: &HashSet<&str>) -> bool {
    node.get("number").is_some()
        || (x.labeled.is_none() && footnotes.contains(sv(node, "key").unwrap_or("")))
}

/// Bidirectional controls the exports never write (U+202A to U+202E, U+2066 to U+2069).
pub fn strip_bidi(text: &str) -> String {
    if !text.contains([
        '\u{202a}', '\u{202b}', '\u{202c}', '\u{202d}', '\u{202e}', '\u{2066}', '\u{2067}',
        '\u{2068}', '\u{2069}',
    ]) {
        return text.to_string();
    }
    text.chars()
        .filter(|c| !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        .collect()
}

/// Every node of the tree below `root`, its slots included.
pub fn each_node<'v>(root: &'v Value, visit: &mut impl FnMut(&'v Value)) {
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        if node.get("type").is_some() {
            visit(node);
        }
        if let Some(map) = node.as_object() {
            for (key, value) in map {
                if key == "pos" || key == "attrs" {
                    continue;
                }
                match value {
                    Value::Array(items) => pending.extend(items.iter().filter(|i| i.is_object())),
                    Value::Object(_) => pending.push(value),
                    _ => {}
                }
            }
        }
    }
}

/// The text of inline content with no styling, for a measure or a slug.
pub fn plain_inline_text(x: &Exporter<'_>, nodes: &[Value]) -> String {
    let mut out = String::new();
    plain_into(x, nodes, false, &mut out);
    out
}

/// The text GFM slugs for a heading: `<br>` and a footnote add none, a
/// no-break space and an emoji shortcode are dropped, as 0.1 slugged them
/// (carve#7143, carve#8788).
pub fn gfm_heading_text(x: &Exporter<'_>, nodes: &[Value]) -> String {
    let mut out = String::new();
    plain_into(x, nodes, true, &mut out);
    out
}

fn gfm_heading_atom(node: &Value) -> Option<&'static str> {
    match ty(node) {
        "hard_break" | "symbol" | "footnote_ref" | "inline_footnote" => Some(""),
        "non_breaking_space" => Some("\u{a0}"),
        _ => None,
    }
}

fn plain_into(x: &Exporter<'_>, nodes: &[Value], gfm: bool, out: &mut String) {
    for node in nodes {
        if let Some(text) = gfm.then(|| gfm_heading_atom(node)).flatten() {
            out.push_str(text);
            continue;
        }
        if let Some(text) = plain_atom(x, node).or_else(|| plain_reference(x, node)) {
            out.push_str(&text);
            continue;
        }
        match ty(node) {
            "comment" | "raw_inline" => {}
            // A ruby base takes the plain text of every target, as in carve-js.
            "ruby" => {
                for pair in list(node, "pairs") {
                    plain_into(x, list(pair, "base"), false, out);
                }
            }
            _ => plain_into(x, children(node), gfm, out),
        }
    }
}

/// The text of an inline that holds it in a field of its own.
fn plain_atom(x: &Exporter<'_>, node: &Value) -> Option<String> {
    let text = match ty(node) {
        "text" | "code" | "literal_inline" | "math" | "critic_comment" => sv(node, "value"),
        "smart_punctuation" => Some(x.smart_text(node)),
        "soft_break" | "hard_break" | "non_breaking_space" => Some(" "),
        "autolink" => sv(node, "text").or_else(|| sv(node, "href")),
        "image" => sv(node, "alt"),
        "abbreviation" => sv(node, "key"),
        "citation_group" => sv(node, "raw"),
        _ => return None,
    };
    Some(text.unwrap_or("").to_string())
}

/// The text of a symbol, mention, tag, cross-reference or caption number.
fn plain_reference(x: &Exporter<'_>, node: &Value) -> Option<String> {
    Some(match ty(node) {
        "symbol" => format!(":{}:", sv(node, "name").unwrap_or("")),
        "mention" => sv(node, "label").map_or_else(
            || format!("@{}", sv(node, "target").unwrap_or("")),
            str::to_string,
        ),
        "tag" => format!("#{}", sv(node, "name").unwrap_or("")),
        "xref" => sv(node, "href")
            .and_then(|href| x.xref_text.get(href.strip_prefix('#').unwrap_or(href)))
            .cloned()
            .unwrap_or_else(|| format!("</#{}>", sv(node, "key").unwrap_or(""))),
        "caption_number" => int(node, "n").map_or_else(|| "#".into(), |n| n.to_string()),
        _ => return None,
    })
}

/// The value of the `abbr` key of a span's attributes.
pub fn key_value<'v>(node: &'v Value, name: &str) -> Option<&'v str> {
    node.get("attrs")
        .and_then(|a| a.get("keyValues"))
        .and_then(Value::as_array)?
        .iter()
        .find(|pair| pair.get(0).and_then(Value::as_str) == Some(name))
        .and_then(|pair| pair.get(1).and_then(Value::as_str))
}
