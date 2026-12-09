//! What the Markdown, plain-text and ANSI exports share: the resolved copy
//! of the tree, the loss record and the text of the nodes whose output does
//! not depend on the target.

use super::{ExportOptions, Target};
use crate::api::{Entry, Error, IncludedBy, SourceRange};
use crate::options::UrlPolicy;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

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

struct Loss {
    code: &'static str,
    severity: &'static str,
    message: String,
    node: *const Value,
    range: Option<SourceRange>,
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
    scoped_definitions: HashMap<*const Value, &'v Value>,
    /// The expansion of each top-level abbreviation definition, first of each key.
    abbreviations: HashMap<String, String>,
    pub smart_typography: bool,
    pub quote_glyphs: Option<crate::resolve::plain::QuoteGlyphs>,
    pub url_policy: UrlPolicy,
    pub heading_shift: u8,
    pub shift_reported: bool,
    losses: Vec<Loss>,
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

/// C2-N-053: each reference inside an expanded include, with the definition
/// its file's scope chain resolves it to.
fn scoped_definitions(document: &Value) -> HashMap<*const Value, &Value> {
    let mut walk = ScopeWalk::default();
    for child in children(document) {
        walk.visit(child);
    }
    walk.found
}

#[derive(Default)]
struct ScopeWalk<'v> {
    /// The definitions of each expanded include around the node, innermost last.
    scopes: Vec<HashMap<&'v str, &'v Value>>,
    found: HashMap<*const Value, &'v Value>,
}

impl<'v> ScopeWalk<'v> {
    fn visit(&mut self, node: &'v Value) {
        let kind = ty(node);
        if kind == "include"
            && let Some(list) = node.get("children").and_then(Value::as_array)
        {
            self.scopes.push(file_definitions(list));
            for child in list {
                self.visit(child);
            }
            self.scopes.pop();
            return;
        }
        // Outside an include only blocks can hold one.
        if self.scopes.is_empty() && matches!(kind, "paragraph" | "heading" | "definition_term") {
            return;
        }
        if matches!(kind, "link" | "image") {
            self.resolve(node);
        }
        self.visit_slots(node);
    }

    /// A key no file defines falls back to the top level, as `definition_of` does.
    fn resolve(&mut self, node: &'v Value) {
        let Some(key) = sv(node, "key") else {
            return;
        };
        let definition = self
            .scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(key).copied());
        if let Some(definition) = definition {
            self.found.insert(std::ptr::from_ref(node), definition);
        }
    }

    fn visit_slots(&mut self, node: &'v Value) {
        let Some(map) = node.as_object() else {
            return;
        };
        for (key, value) in map {
            if key == "pos" || key == "attrs" {
                continue;
            }
            match value {
                Value::Array(items) => items.iter().for_each(|item| self.visit(item)),
                Value::Object(_) => self.visit(value),
                _ => {}
            }
        }
    }
}

/// The link reference definitions of an included file, first of each key.
fn file_definitions(list: &[Value]) -> HashMap<&str, &Value> {
    let mut scope = HashMap::new();
    for child in list {
        if ty(child) == "link_reference_definition"
            && let Some(key) = sv(child, "key")
        {
            scope.entry(key).or_insert(child);
        }
    }
    scope
}

impl<'v> Exporter<'v> {
    /// The definition a link or image reference resolves to.
    pub fn definition_of(&self, node: &Value) -> Option<&'v Value> {
        if let Some(&definition) = self.scoped_definitions.get(&std::ptr::from_ref(node)) {
            return Some(definition);
        }
        self.definitions.get(sv(node, "key")?).copied()
    }

    pub fn new(
        target: Target,
        document: &'v Value,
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
            scoped_definitions: scoped_definitions(document),
            abbreviations,
            smart_typography: options.smart_typography,
            quote_glyphs: options.glyphs(),
            url_policy: options.url_policy.clone(),
            heading_shift: options.heading_shift.unwrap_or(0),
            shift_reported: false,
            losses: Vec::new(),
            derived_left: derived,
            derived_limit: derived,
            derived_reported: false,
            depth: 0,
            link_depth: 0,
            profile: options.profile,
            live_notes: None,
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

    pub fn loss(&mut self, node: &Value, code: &'static str, message: impl Into<String>) {
        self.push(node, code, "warning", message.into());
    }

    fn push(&mut self, node: &Value, code: &'static str, severity: &'static str, message: String) {
        self.losses.push(Loss {
            code,
            severity,
            message,
            node: std::ptr::from_ref(node),
            range: node.get("pos").and_then(|pos| {
                Some(SourceRange {
                    start_offset: usize::try_from(pos.get("startOffset")?.as_u64()?).ok()?,
                    end_offset: usize::try_from(pos.get("endOffset")?.as_u64()?).ok()?,
                })
            }),
        });
    }

    pub fn loss_count(&self) -> usize {
        self.losses.len()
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
    pub fn draw_derived(&mut self, node: &Value, text: &str) -> bool {
        let cost = text.len();
        if cost <= self.derived_left {
            self.derived_left -= cost;
            return true;
        }
        // C2-I-098: a later node that fits what remains still draws on it.
        if !self.derived_reported {
            self.derived_reported = true;
            self.loss(
                node,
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
    pub fn allowed_destination(&mut self, url: &str, node: &Value) -> String {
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

    /// carve-js `commentDeniedLink`: reports the destination and gives the
    /// degraded text of the link's children, or `None` for any other link.
    pub fn comment_link_text(&mut self, node: &Value) -> Option<String> {
        if self.profile != crate::options::Profile::Comment
            || !super::profile::comment_denied_link(node, &self.url_policy)
        {
            return None;
        }
        self.allowed_destination(sv(node, "href").unwrap_or(""), node);
        let text = super::profile::Text {
            xrefs: &self.xref_text,
            smart: self.smart_typography,
            quotes: self.quote_glyphs.as_ref(),
            heading_shift: 0,
        };
        Some(text.inlines(children(node), true))
    }

    pub fn raw_dropped(&mut self, node: &Value, block: bool) {
        let message = format!(
            "Dropped {} raw format \"{}\" while rendering {}",
            if block { "block" } else { "inline" },
            sv(node, "format").unwrap_or(""),
            self.target.name()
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
    pub fn xref_text(&mut self, node: &Value) -> (String, bool) {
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
    pub fn unexpanded_include(&mut self, node: &Value) -> String {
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
    pub fn diagnostics(&self) -> Vec<Entry> {
        if self.losses.is_empty() {
            return Vec::new();
        }
        let targets: Vec<_> = self.losses.iter().map(|loss| loss.node).collect();
        let found = locations(self.document, &targets, &self.origins);
        self.losses
            .iter()
            .map(|l| {
                let place = found.get(&l.node);
                let range = place.and(l.range);
                Entry {
                    code: l.code.into(),
                    severity: l.severity.into(),
                    channel: "render-loss".into(),
                    message: l.message.clone(),
                    path: Some(place.map(|p| p.0.clone()).unwrap_or_default()),
                    range,
                    file: place.and_then(|p| p.1.clone()),
                    foreign_type: None,
                    assessment: None,
                    included_by: place.map(|p| p.2.clone()).unwrap_or_default(),
                }
            })
            .collect()
    }
}

/// The pointer of a node, the file an include around it read and the include chain (C2-N-087).
pub(super) type Place = (String, Option<String>, Vec<IncludedBy>);

pub(super) fn locations(
    document: &Value,
    targets: &[*const Value],
    origins: &super::profile::Origins,
) -> HashMap<*const Value, Place> {
    let wanted: HashSet<_> = targets.iter().copied().collect();
    let mut found = HashMap::new();
    locate(
        document,
        &mut String::new(),
        &mut Around::default(),
        &mut Seek {
            wanted: &wanted,
            origins,
            found: &mut found,
        },
    );
    found
}

/// The files the include nodes around a node read, and their sites, innermost last.
#[derive(Default)]
pub(super) struct Around {
    pub files: Vec<String>,
    pub chain: Vec<IncludedBy>,
}

impl Around {
    /// The range and file of an expanded include, whose children another file gives.
    pub fn include_site(include: &Value) -> Option<(Option<SourceRange>, String)> {
        if ty(include) != "include" || include.get("children").is_none() {
            return None;
        }
        let file = sv(include, "file")?.to_string();
        let range = include.get("pos").and_then(|pos| {
            Some(SourceRange {
                start_offset: usize::try_from(pos.get("startOffset")?.as_u64()?).ok()?,
                end_offset: usize::try_from(pos.get("endOffset")?.as_u64()?).ok()?,
            })
        });
        Some((range, file))
    }

    /// Enters the children of an include that read `file`; `true` when its site was known.
    fn enter(&mut self, include: &Value, file: &str) -> bool {
        let range = Self::include_site(include).and_then(|(range, _)| range);
        self.enter_site(range, file)
    }

    pub fn enter_site(&mut self, range: Option<SourceRange>, file: &str) -> bool {
        let site = range.map(|range| IncludedBy {
            file: self.files.last().cloned(),
            range,
        });
        let sited = site.is_some();
        self.chain.extend(site);
        self.files.push(file.to_string());
        sited
    }

    pub fn leave(&mut self, sited: bool) {
        self.files.pop();
        if sited {
            self.chain.pop();
        }
    }
}

struct Seek<'a> {
    wanted: &'a HashSet<*const Value>,
    origins: &'a super::profile::Origins,
    found: &'a mut HashMap<*const Value, Place>,
}

fn locate(node: &Value, pointer: &mut String, around: &mut Around, seek: &mut Seek<'_>) {
    if seek.found.len() == seek.wanted.len() {
        return;
    }
    let address = std::ptr::from_ref(node);
    if seek.wanted.contains(&address) {
        seek.found.entry(address).or_insert_with(|| {
            (
                pointer.clone(),
                around.files.last().cloned(),
                around.chain.clone(),
            )
        });
    }
    let Some(map) = node.as_object() else {
        if let Some(items) = node.as_array() {
            let origin = seek.origins.get(&std::ptr::from_ref(items));
            for (at, item) in items.iter().enumerate() {
                let index = origin.and_then(|o| o.get(at)).copied().unwrap_or(at);
                let len = pointer.len();
                pointer.push('/');
                pointer.push_str(&index.to_string());
                locate(item, pointer, around, seek);
                pointer.truncate(len);
            }
        }
        return;
    };
    let read = (ty(node) == "include" && node.get("children").is_some())
        .then(|| sv(node, "file"))
        .flatten();
    for (key, value) in map {
        if key == "pos" || key == "attrs" || !(value.is_object() || value.is_array()) {
            continue;
        }
        let len = pointer.len();
        pointer.push('/');
        pointer.push_str(key);
        match read.filter(|_| key == "children") {
            Some(file) => {
                let sited = around.enter(node, file);
                locate(value, pointer, around, seek);
                around.leave(sited);
            }
            None => locate(value, pointer, around, seek),
        }
        pointer.truncate(len);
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
    for class in attrs
        .and_then(|a| a.get("classes"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        parts.push(format!(".{}", class.as_str().unwrap_or("")));
    }
    if let Some(lang) = sv(node, "lang") {
        parts.push(format!(":{lang}"));
    }
    for pair in attrs
        .and_then(|a| a.get("keyValues"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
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
/// key only; under a profile only those in `live`.
pub fn footnote_definitions<'v>(
    document: &'v Value,
    live: Option<&HashSet<String>>,
) -> Vec<&'v Value> {
    fn visit<'v>(
        list: &'v [Value],
        live: Option<&HashSet<String>>,
        keys: &mut HashSet<&'v str>,
        found: &mut Vec<&'v Value>,
    ) {
        for child in list {
            if ty(child) == "include" {
                visit(children(child), live, keys, found);
            }
            if ty(child) != "footnote" {
                continue;
            }
            let key = sv(child, "key").unwrap_or("");
            if live.is_some_and(|live| !live.contains(key)) {
                continue;
            }
            if keys.insert(key) {
                found.push(child);
            }
        }
    }
    let mut found = Vec::new();
    visit(children(document), live, &mut HashSet::new(), &mut found);
    found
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

/// The text GFM slugs for a heading: `<br>` adds none, a no-break space and
/// an emoji shortcode are dropped, as 0.1 slugged them (carve#7143).
pub fn gfm_heading_text(x: &Exporter<'_>, nodes: &[Value]) -> String {
    let mut out = String::new();
    plain_into(x, nodes, true, &mut out);
    out
}

fn gfm_heading_atom(node: &Value) -> Option<&'static str> {
    match ty(node) {
        "hard_break" | "symbol" => Some(""),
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
