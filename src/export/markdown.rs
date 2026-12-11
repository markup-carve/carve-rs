//! The Markdown export: `CommonMark` with the GFM tables, task lists,
//! strikethrough and footnotes. What Markdown cannot spell falls back to
//! inline HTML (escaped where it is author content) or flattens, and the
//! flattening is reported.

// The handlers of a dispatch table share one signature, so some return `Ok` only.
#![allow(clippy::unnecessary_wraps)]

use super::common::{
    Exporter, children, flag, footnote_definitions, gfm_heading_text, int, is_skipped_break,
    is_unresolved, key_value, list, plain_inline_text, reference_label, slot, strip_bidi, sv, ty,
};
use super::list_table::{list_table_as_table, list_table_div_as_table};
use super::markdown_autolinks::{Escapes, autolink_escapes};
use super::markdown_carriers::{Markers, markers};
use crate::api::Error;
use crate::chars::{is_joining, is_word};
use regex::Regex;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::sync::LazyLock;

type R = Result<String, Error>;

/// Underscore positions, in chars of the cleaned value, keyed by node.
type Pairs = HashMap<*const Value, HashSet<usize>>;

#[allow(clippy::struct_excessive_bools)] // independent switches of one export
struct State<'x, 'v> {
    x: &'x mut Exporter<'v>,
    /// Heading slugs by the id the document gave each heading: GFM has no id
    /// syntax, so a link uses the GFM slug.
    slugs: HashMap<String, String>,
    footnotes: HashSet<&'v str>,
    reserved_footnote_keys: HashSet<String>,
    inline_notes: HashMap<*const Value, (String, String)>,
    inline_note_order: Vec<(*const Value, String, String)>,
    next_inline_note: usize,
    referenced: HashSet<&'v str>,
    abbr_depth: usize,
    /// Above 0 while the children of an inline node are written.
    inline_level: usize,
    /// The literal underscores of each node that can pair across the inline list being written.
    underscore_pairs: Option<Pairs>,
    /// The delimiter runs open around the inline being written.
    open: Vec<&'static str>,
    /// An inline HTML mark separates the current run from its enclosing run.
    html_boundary: bool,
    /// The current emphasis contains exactly one strong child, so their stars may form one run.
    combined_strong: bool,
    /// Inside a table cell or a heading, which hold one line: a hard break is
    /// `<br>` and a soft break a space.
    single_line: usize,
    /// Above 0 while a title is written: bold inside it would close the run early.
    unwrap_strong: usize,
    /// The host whose caption a figure-group panel writes after it.
    uncaptioned: Option<*const Value>,
    /// Literal `:`, `.` and `@` that would open a GFM autolink, decided once
    /// per outermost inline list (carve#7068).
    autolinks: Option<Escapes>,
    autolink_line: bool,
    /// Text in a line block uses C2-H-043 column spacing.
    verse: VerseMode,
    /// A block quote keeps its authored empty lines after raw HTML, as the 0.1 exporter did.
    quote_depth: usize,
    /// The opt-in 0.1 Markdown carrier mode.
    roundtrip: bool,
    /// Carried colon fences around the current block.
    carrier_depth: usize,
    /// Admonition carrier pairs the GFM importer can restore around this block.
    admonition_depth: usize,
}

#[derive(Clone, Copy)]
enum VerseMode {
    Regular,
    Line,
}

impl State<'_, '_> {
    fn caption<'n>(&self, node: &'n Value) -> Option<&'n Value> {
        if self.uncaptioned == Some(std::ptr::from_ref(node)) {
            return None;
        }
        slot(node, "caption")
    }
}

/// Drops what the target cannot carry: CR, DEL and the C1 range. The other C0 controls are content.
fn clean(text: &str) -> String {
    text.chars()
        .filter(|&c| c != '\r' && !('\u{7f}'..='\u{9f}').contains(&c))
        .collect()
}

fn escape_html(text: &str) -> String {
    clean(text)
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn escape_raw_html(text: &str) -> String {
    escape_text(&escape_html(text), false).replace("\\&", "&")
}

fn escape_attribute(text: &str) -> String {
    escape_html(text).replace('"', "&quot;")
}

/// Literal underscores need an escape only where a later underscore can close a GFM emphasis run.
fn underscore_roles(value: &[char], at: usize) -> u8 {
    let before = at.checked_sub(1).and_then(|b| value.get(b)).copied();
    let after = value.get(at + 1).copied();
    let (before_edge, after_edge) = (is_edge(before), is_edge(after));
    let before_punctuation = before.map_or(0, punctuation_readers);
    let after_punctuation = after.map_or(0, punctuation_readers);
    let mut roles = 0;
    // An underscore one reader pairs needs its escape (carve#7180); the roles of every reader are joined.
    for reader in [1, 2, 4] {
        let punctuation_before = before_punctuation & reader != 0;
        let punctuation_after = after_punctuation & reader != 0;
        let left = !after_edge && (!punctuation_after || before_edge || punctuation_before);
        let right = !before_edge && (!punctuation_before || after_edge || punctuation_after);
        roles |= u8::from(left && (!right || punctuation_before))
            | u8::from(right && (!left || punctuation_after)) << 1;
    }
    roles
}

fn paired_underscores(value: &[char]) -> HashSet<usize> {
    let mut open = Vec::new();
    let mut close = Vec::new();
    for (at, _) in value.iter().enumerate().filter(|(_, c)| **c == '_') {
        let roles = underscore_roles(value, at);
        if roles & 1 != 0 {
            open.push(at);
        }
        if roles & 2 != 0 {
            close.push(at);
        }
    }
    let first_open = open.first().copied();
    let last_close = close.last().copied();
    open.into_iter()
        .filter(|&at| last_close.is_some_and(|c| at < c))
        .chain(
            close
                .into_iter()
                .filter(|&at| first_open.is_some_and(|o| at > o)),
        )
        .collect()
}

/// The pairing of one value on its own, for text outside a list view.
fn own_pairs(text: &str) -> HashSet<usize> {
    if !text.contains('_') {
        return HashSet::new();
    }
    paired_underscores(&clean(text).chars().collect::<Vec<_>>())
}

fn cleaned_len(text: &str) -> usize {
    text.chars()
        .filter(|&c| c != '\r' && !('\u{7f}'..='\u{9f}').contains(&c))
        .count()
}

/// Whether any node of the view holds a literal underscore, so a list without one skips the view.
fn has_literal_underscore(nodes: &[Value]) -> bool {
    nodes.iter().any(|node| {
        let has = |key: &str| sv(node, key).is_some_and(|v| v.contains('_'));
        match ty(node) {
            "text" | "literal_inline" => has("value"),
            "mention" => sv(node, "label").map_or_else(|| has("target"), |l| l.contains('_')),
            "tag" | "symbol" => has("name"),
            "citation_group" => has("raw"),
            _ => node
                .get("children")
                .and_then(Value::as_array)
                .is_some_and(|kids| has_literal_underscore(kids)),
        }
    })
}

/// A view of literal text across flattened nodes, with each underscore mapped back to its node.
fn inline_underscore_pairs(list: &[&Value]) -> Option<Pairs> {
    fn visit<'n>(
        nodes: impl Iterator<Item = &'n Value>,
        view: &mut Vec<char>,
        marks: &mut Vec<(*const Value, usize, usize)>,
    ) {
        for node in nodes {
            if let Some(value) = inline_literal(node) {
                for (local, c) in value.chars().enumerate() {
                    if c == '_' {
                        marks.push((std::ptr::from_ref(node), local, view.len() + local));
                    }
                }
                view.extend(value.chars());
                continue;
            }
            match ty(node) {
                "soft_break" | "hard_break" => view.push('\n'),
                "raw_inline" => {
                    if sv(node, "format") == Some("html") {
                        view.extend(
                            escape_raw_html(sv(node, "value").unwrap_or(""))
                                .replace("\\_", "~")
                                .chars(),
                        );
                    }
                }
                "comment" => {}
                _ => match node.get("children").and_then(Value::as_array) {
                    Some(kids) => {
                        let flattened = flattened_inlines(node).is_some();
                        if !flattened {
                            view.push('~');
                        }
                        visit(kids.iter(), view, marks);
                        if !flattened {
                            view.push('~');
                        }
                    }
                    // A generated inline may end in punctuation. Treat its unknown edge as punctuation so literal marks cannot pair.
                    None => view.push('~'),
                },
            }
        }
    }
    if !list
        .iter()
        .any(|node| has_literal_underscore(std::slice::from_ref(*node)))
    {
        return None;
    }
    let mut view = Vec::new();
    let mut marks = Vec::new();
    visit(list.iter().copied(), &mut view, &mut marks);
    if marks.is_empty() || view.iter().filter(|c| **c == '_').nth(1).is_none() {
        return None;
    }
    let paired = paired_underscores(&view);
    if paired.is_empty() {
        return None;
    }
    let mut by_node = Pairs::new();
    for (node, local, global) in marks {
        if paired.contains(&global) {
            by_node.entry(node).or_default().insert(local);
        }
    }
    Some(by_node)
}

fn merged_underscore_pairs(parent: Option<&Pairs>, local: Pairs) -> Pairs {
    let Some(parent) = parent else {
        return local;
    };
    let mut merged = parent.clone();
    for (node, positions) in local {
        merged.entry(node).or_default().extend(positions);
    }
    merged
}

/// The paired underscores of a node: from the list view around it, else of its own text.
fn pairs_of(m: &State<'_, '_>, node: &Value, text: &str) -> HashSet<usize> {
    m.underscore_pairs
        .as_ref()
        .and_then(|pairs| pairs.get(&std::ptr::from_ref(node)))
        .cloned()
        .unwrap_or_else(|| own_pairs(text))
}

/// A compiled pattern; the patterns are fixed, so `None` never occurs.
type Re = LazyLock<Option<Regex>>;

fn hit(re: &Re, text: &str) -> bool {
    re.as_ref().is_some_and(|r| r.is_match(text))
}

static REFERENCE_OPENER: Re = LazyLock::new(|| {
    Regex::new(r"^&(?:#[0-9]{1,7};|#[xX][0-9a-fA-F]{1,6};|[A-Za-z][A-Za-z0-9]*;)").ok()
});

/// Backslash-escapes the characters that would read as Markdown inside a
/// line. An underscore between two letters or digits cannot open or close
/// emphasis, so it stays as written; a `<` is escaped only where it could
/// open HTML. An escaped `]` already keeps a bracket from forming a link, so
/// `[` is escaped only inside a link label, where an unbalanced one would
/// take the label's closing bracket.
fn escape_text(text: &str, label: bool) -> String {
    escape_text_autolinks(text, label, &own_pairs(text), None)
}

/// Both GFM readers link an address whatever escape its `@` takes, so an
/// empty comment splits it (0.1 section 8i E1).
fn autolink_escape(ch: char, out: &mut String) {
    out.push_str(if ch == '@' { "<!---->" } else { "\\" });
}

fn escape_text_autolinks(
    text: &str,
    label: bool,
    paired: &HashSet<usize>,
    autolinks: Option<&HashSet<usize>>,
) -> String {
    let value = clean(text);
    let chars: Vec<(usize, char)> = value.char_indices().collect();
    let mut out = String::with_capacity(value.len());
    for (at, &(byte, ch)) in chars.iter().enumerate() {
        if autolinks.is_some_and(|set| set.contains(&at)) {
            autolink_escape(ch, &mut out);
            out.push(ch);
            continue;
        }
        let after = chars.get(at + 1).map(|c| c.1);
        match ch {
            '_' if paired.contains(&at) => out.push('\\'),
            '\\' | '`' | '*' | '~' | ']' => out.push('\\'),
            '[' if label => out.push('\\'),
            '<' if after
                .is_some_and(|c| c.is_ascii_alphabetic() || matches!(c, '/' | '!' | '?')) =>
            {
                out.push('\\');
            }
            '&' => {
                // The reference engine looks at the next 40 UTF-16 units.
                let window: String = value[byte..].chars().take(40).collect();
                if hit(&REFERENCE_OPENER, &window) {
                    out.push('\\');
                }
            }
            _ => {}
        }
        out.push(ch);
    }
    out
}

/// A title keeps a literal entity-looking run, which a reader would decode (carve#7248).
fn escape_title(title: &str) -> String {
    let value = clean(title);
    let mut out = String::new();
    for (byte, c) in value.char_indices() {
        match c {
            '\\' | '"' => out.push('\\'),
            '&' if hit(&AMP_REFERENCE, &value[byte..]) => {
                out.push_str("&amp;");
                continue;
            }
            _ => {}
        }
        out.push(c);
    }
    out
}

static AMP_REFERENCE: Re = LazyLock::new(|| {
    Regex::new(r"^&(?:#[0-9]{1,8};|#[xX][0-9a-fA-F]{1,8};|[a-zA-Z][a-zA-Z0-9]{0,31};)").ok()
});

/// A link or image destination: spaces, angle brackets and pipes
/// percent-encoded, parentheses escaped, and every ampersand that opens a
/// character reference escaped, since a reader decodes those before it reads
/// the scheme.
fn destination_text(url: &str) -> String {
    let value = clean(url);
    let pipes = value.contains('|');
    let mut out = String::with_capacity(value.len());
    for (byte, ch) in value.char_indices() {
        match ch {
            '\\' => out.push_str(if pipes { "%5C" } else { "\\" }),
            '|' => out.push_str("%7C"),
            ' ' => out.push_str("%20"),
            '\n' => out.push_str("%0A"),
            '<' => out.push_str("%3C"),
            '>' => out.push_str("%3E"),
            '(' | ')' => {
                out.push('\\');
                out.push(ch);
            }
            '&' if hit(&AMP_REFERENCE, &value[byte..]) => out.push_str("&amp;"),
            _ => out.push(ch),
        }
    }
    out
}

fn attr_list<'v>(attrs: Option<&'v Value>, key: &str) -> Vec<&'v str> {
    attrs
        .and_then(|a| a.get(key))
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default()
}

/// The HTML attributes of `attrs`, for an element this target writes as inline HTML.
fn html_attributes(attrs: Option<&Value>, base: &[&str]) -> String {
    static NAME: Re = LazyLock::new(|| Regex::new(r"^[A-Za-z_:][A-Za-z0-9_.:-]*$").ok());
    let mut out = String::new();
    if let Some(id) = attrs.and_then(|a| sv(a, "id")) {
        let _ = write!(out, " id=\"{}\"", escape_attribute(id));
    }
    let mut classes: Vec<&str> = base.to_vec();
    classes.extend(
        attr_list(attrs, "classes")
            .into_iter()
            .filter(|c| !base.contains(c)),
    );
    if !classes.is_empty() {
        let _ = write!(out, " class=\"{}\"", escape_attribute(&classes.join(" ")));
    }
    for pair in attrs
        .and_then(|a| a.get("keyValues"))
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice)
    {
        let key = pair.get(0).and_then(Value::as_str).unwrap_or("");
        let value = pair.get(1).and_then(Value::as_str).unwrap_or("");
        let on = key.len() >= 2 && key[..2].eq_ignore_ascii_case("on");
        if hit(&NAME, key) && !on {
            let _ = write!(out, " {key}=\"{}\"", escape_attribute(value));
        }
    }
    out
}

fn has_attributes(node: &Value) -> bool {
    node.get("attrs").is_some_and(|a| {
        a.get("id").is_some()
            || a.get("classes")
                .and_then(Value::as_array)
                .is_some_and(|c| !c.is_empty())
            || a.get("keyValues")
                .and_then(Value::as_array)
                .is_some_and(|c| !c.is_empty())
    })
}

// Only ASCII spaces, tabs and line feeds are trimmed: a no-break space or
// other Unicode space is content (carve#6438).
fn trim_line(text: &str) -> &str {
    text.trim_matches([' ', '\t', '\n'])
}

fn trim_end_line(text: &str) -> &str {
    text.trim_end_matches([' ', '\t', '\n'])
}

/// A delimiter run followed by whitespace does not open emphasis
/// (`CommonMark` 6.2), so the spaces at the edges of the content move outside
/// the delimiters. Content of spaces only has no delimiter form and takes the
/// HTML element.
fn delimited(inner: &str, delimiter: &str, tag: &str) -> String {
    let core_start = inner.len() - inner.trim_start().len();
    let core = inner.trim();
    let lead = &inner[..core_start];
    let trail = &inner[core_start + core.len()..];
    if core.is_empty() {
        return if inner.is_empty() {
            String::new()
        } else {
            format!("<{tag}>{inner}</{tag}>")
        };
    }
    // A final hard break after a closing delimiter would end the paragraph and read as a backslash.
    let trailing_backslashes = core.len() - core.trim_end_matches('\\').len();
    if trailing_backslashes % 2 == 1 && trail.starts_with('\n') {
        let body = core.strip_suffix('\\').unwrap_or(core);
        return format!("{lead}{delimiter}{body}<br>{delimiter}{}", &trail[1..]);
    }
    format!("{lead}{delimiter}{core}{delimiter}{trail}")
}

/// The list of inlines to write: in a title, each strong without attributes
/// gives way to its children.
fn flattened<'n>(m: &State<'_, '_>, nodes: &'n [Value]) -> Vec<&'n Value> {
    fn push<'n>(nodes: &'n [Value], out: &mut Vec<&'n Value>) {
        for node in nodes {
            if ty(node) == "strong" && !has_attributes(node) {
                push(children(node), out);
            } else {
                out.push(node);
            }
        }
    }
    if m.unwrap_strong == 0 {
        return nodes.iter().collect();
    }
    let mut out = Vec::with_capacity(nodes.len());
    push(nodes, &mut out);
    out
}

/// The literal text an inline emits without a Markdown or HTML boundary.
fn inline_literal(node: &Value) -> Option<String> {
    let text = |key: &str| clean(sv(node, key).unwrap_or(""));
    match ty(node) {
        "text" | "literal_inline" => Some(text("value")),
        "mention" => Some(sv(node, "label").map_or_else(
            || clean(&format!("@{}", sv(node, "target").unwrap_or(""))),
            clean,
        )),
        "tag" => Some(clean(&format!("#{}", sv(node, "name").unwrap_or("")))),
        "citation_group" => Some(text("raw")),
        "symbol" => Some(format!(":{}:", text("name"))),
        _ => None,
    }
}

/// The inlines a span or an inline extension writes with no markup around
/// them. An abbreviation counts too: the derived-text budget can refuse its
/// `<abbr>`, and an escape too many reads the same while one too few makes a link.
fn flattened_inlines(node: &Value) -> Option<&[Value]> {
    match ty(node) {
        "span" => Some(children(node)),
        "inline_extension" => {
            let dotted = sv(node, "name").is_some_and(|n| n.contains('.'));
            match node.get("fallback").and_then(Value::as_array) {
                Some(fallback) if dotted => Some(fallback),
                _ => Some(children(node)),
            }
        }
        _ => None,
    }
}

/// The outermost inline list outside link text decides the autolink escapes
/// for every list it writes.
fn enter_autolink_line(m: &mut State<'_, '_>, nodes: &[Value]) -> bool {
    if m.autolink_line || m.x.link_depth > 0 {
        return false;
    }
    m.autolink_line = true;
    m.autolinks = autolink_escapes(nodes, inline_literal, flattened_inlines);
    true
}

fn leave_autolink_line(m: &mut State<'_, '_>, root: bool) {
    if root {
        m.autolink_line = false;
        m.autolinks = None;
    }
}

fn autolinks_of<'s>(m: &'s State<'_, '_>, node: &Value) -> Option<&'s HashSet<usize>> {
    if m.x.link_depth > 0 {
        return None;
    }
    m.autolinks.as_ref()?.get(&std::ptr::from_ref(node))
}

fn verse_lead_text(list: &[&Value]) -> Option<usize> {
    for (at, node) in list.iter().enumerate() {
        let kind = ty(node);
        if kind != "comment" && (kind != "text" || sv(node, "value") != Some("")) {
            return (kind == "text").then_some(at);
        }
    }
    None
}

fn inlines(m: &mut State<'_, '_>, nodes: &[Value]) -> R {
    m.x.enter()?;
    let autolink_root = enter_autolink_line(m, nodes);
    let inside = m.inline_level > 0;
    let list = flattened(m, nodes);
    let lead_text = if matches!(m.verse, VerseMode::Line) && !inside {
        verse_lead_text(&list)
    } else {
        None
    };
    let prior_pairs = if list.len() > 1 {
        inline_underscore_pairs(&list).map(|local| {
            let merged = merged_underscore_pairs(m.underscore_pairs.as_ref(), local);
            m.underscore_pairs.replace(merged)
        })
    } else {
        None
    };
    let mut out = String::new();
    let mut last_break = None;
    m.inline_level += 1;
    let mut at = 0;
    while at < list.len() {
        let Some(&node) = list.get(at) else {
            break;
        };
        if ty(node) == "text" {
            write_text_run(m, &list, &mut at, &mut out, lead_text);
            continue;
        }
        if matches!(ty(node), "soft_break" | "hard_break") && is_skipped_break(&list, at, inside) {
            at += 1;
            continue;
        }
        let written = match inline_at(m, &list, at) {
            Ok(w) => w,
            Err(e) => {
                m.inline_level -= 1;
                if let Some(prior) = prior_pairs {
                    m.underscore_pairs = prior;
                }
                leave_autolink_line(m, autolink_root);
                return Err(e);
            }
        };
        let written = if mark_delimiter(node).is_some() {
            seam_safe(node, written, &out, &list, at)
        } else {
            written
        };
        let before = out.chars().last();
        let safe = flanking_safe(node, written, before, || {
            first_character(m, &list, at + 1, node)
        });
        let safe = adjacent_tilde_fallback(node, &out, safe);
        last_break = hard_break_at(node, &safe, out.len()).or(last_break);
        out.push_str(&safe);
        at += 1;
    }
    m.inline_level -= 1;
    if let Some(prior) = prior_pairs {
        m.underscore_pairs = prior;
    }
    leave_autolink_line(m, autolink_root);
    m.x.leave();
    Ok(terminal_break(out, last_break))
}

/// `at` when `node` is a hard break written as a backslash line end.
fn hard_break_at(node: &Value, written: &str, at: usize) -> Option<usize> {
    (ty(node) == "hard_break" && written == "\\\n").then_some(at)
}

/// A backslash at the end of the content reads as text, so the last hard
/// break that only whitespace follows in its inline list is `<br>`; with
/// nothing visible before it, an empty comment keeps a lone `<br>` from
/// opening an HTML block.
fn terminal_break(out: String, at: Option<usize>) -> String {
    let Some(at) = at else {
        return out;
    };
    let visible = |text: &str| text.contains(|c| !matches!(c, ' ' | '\t' | '\r' | '\n'));
    let rest = &out[at + 2..];
    if visible(rest) {
        return out;
    }
    let before = &out[..at];
    let br = if visible(before) {
        "<br>"
    } else {
        "<br><!---->"
    };
    format!("{before}{br}{rest}")
}

fn write_text_run(
    m: &State<'_, '_>,
    list: &[&Value],
    at: &mut usize,
    out: &mut String,
    lead_text: Option<usize>,
) {
    let start = *at;
    let Some(&node) = list.get(*at) else {
        return;
    };
    let mut escapes: Option<HashSet<usize>> = None;
    let mut paired = HashSet::new();
    let joined = if list.get(*at + 1).is_some_and(|next| ty(next) == "text") {
        let mut joined = String::new();
        // The escapes of each node, shifted by the cleaned text before it in the run.
        let mut offset = 0;
        while let Some(&current) = list.get(*at) {
            if ty(current) != "text" {
                break;
            }
            let value = sv(current, "value").unwrap_or("");
            if let Some(set) = autolinks_of(m, current) {
                escapes
                    .get_or_insert_with(HashSet::new)
                    .extend(set.iter().map(|p| p + offset));
            }
            paired.extend(pairs_of(m, current, value).into_iter().map(|p| p + offset));
            offset += cleaned_len(value);
            joined.push_str(value);
            *at += 1;
        }
        Some(joined)
    } else {
        escapes = autolinks_of(m, node).cloned();
        paired = pairs_of(m, node, sv(node, "value").unwrap_or(""));
        *at += 1;
        None
    };
    let value = joined
        .as_deref()
        .unwrap_or_else(|| sv(node, "value").unwrap_or(""));
    out.push_str(&if matches!(m.verse, VerseMode::Line) {
        let lead = lead_text.is_some_and(|first| (start..*at).contains(&first));
        verse_text(value, m.x.link_depth > 0, &paired, escapes.as_ref(), lead)
    } else {
        escape_text_autolinks(value, m.x.link_depth > 0, &paired, escapes.as_ref())
    });
}

/// The shared JS verseSpacing rule: four-column tabs and NBSP for a leading
/// or multi-column run, with one ordinary space for an internal one-column run.
fn verse_text(
    text: &str,
    label: bool,
    paired: &HashSet<usize>,
    autolinks: Option<&HashSet<usize>>,
    lead: bool,
) -> String {
    let value = clean(text);
    if !matches!(value.as_bytes().first(), Some(b' ' | b'\t'))
        && !value.contains('\t')
        && !value.contains("  ")
    {
        return escape_text_autolinks(&value, label, paired, autolinks);
    }
    let mut out = String::with_capacity(value.len());
    let mut new_pairs = HashSet::new();
    let mut new_autolinks = autolinks.map(|_| HashSet::new());
    let mut column = 0;
    let mut at = 0;
    let mut out_at = 0;
    let mut chars = value.chars().peekable();
    while let Some(ch) = chars.next() {
        if matches!(ch, ' ' | '\t') {
            let first = at;
            let start = column;
            column += if ch == '\t' { 4 - column % 4 } else { 1 };
            at += 1;
            while let Some(next @ (' ' | '\t')) = chars.peek().copied() {
                chars.next();
                column += if next == '\t' { 4 - column % 4 } else { 1 };
                at += 1;
            }
            let width = column - start;
            if (lead && first == 0) || width >= 2 {
                out.extend(std::iter::repeat_n('\u{a0}', width));
                out_at += width;
            } else {
                out.push(' ');
                out_at += 1;
            }
        } else {
            out.push(ch);
            if paired.contains(&at) {
                new_pairs.insert(out_at);
            }
            if autolinks.is_some_and(|set| set.contains(&at))
                && let Some(set) = &mut new_autolinks
            {
                set.insert(out_at);
            }
            column += 1;
            at += 1;
            out_at += 1;
        }
    }
    escape_text_autolinks(&out, label, &new_pairs, new_autolinks.as_ref())
}

/// Inlines of a slot other than `children`, which a title's unwrapping does not reach.
fn slot_inlines(m: &mut State<'_, '_>, nodes: &[Value]) -> R {
    let unwrap = std::mem::take(&mut m.unwrap_strong);
    let out = inlines(m, nodes);
    m.unwrap_strong = unwrap;
    out
}

/// The first character the inlines from `from` on would write.
/// Two deletions with no emitted text between them would join their GFM tilde runs.
fn inline_at(m: &mut State<'_, '_>, list: &[&Value], at: usize) -> R {
    let Some(&node) = list.get(at) else {
        return Ok(String::new());
    };
    let kind = ty(node);
    if kind == "delete" && adjacent_deletion(list, at) {
        return element(m, "del", node, &["critic-delete"]);
    }
    if !matches!(kind, "emphasis" | "strong") || m.open.is_empty() {
        return inline(m, node);
    }
    let content = children(node);
    let separated = match (
        at.checked_sub(1).and_then(|i| list.get(i)),
        list.get(at + 1),
        content.first(),
        content.last(),
    ) {
        (Some(before), Some(after), Some(first), Some(last))
            if ty(before) == "text"
                && ty(after) == "text"
                && ty(first) == "text"
                && ty(last) == "text" =>
        {
            separated_by_text(
                sv(before, "value").unwrap_or(""),
                sv(after, "value").unwrap_or(""),
                sv(first, "value").unwrap_or(""),
                sv(last, "value").unwrap_or(""),
            )
        }
        _ => false,
    };
    if kind == "emphasis" {
        delimited_node(m, node, "*", "em", separated)
    } else {
        delimited_node(m, node, "**", "strong", separated)
    }
}

fn separated_by_text(before_text: &str, after_text: &str, first: &str, last: &str) -> bool {
    if before_text
        .chars()
        .filter(|&c| exported_char(c))
        .all(char::is_whitespace)
        || after_text
            .chars()
            .filter(|&c| exported_char(c))
            .all(char::is_whitespace)
    {
        return false;
    }
    let before = last_exported(before_text);
    let after = first_exported(after_text);
    let first = first_exported(first);
    let last = last_exported(last);
    if before.is_none() || after.is_none() || first.is_none() || last.is_none() {
        return false;
    }
    // Rust's GFM importer cannot close a run immediately before a combining mark.
    if after.is_some_and(is_joining) {
        return false;
    }
    if first.is_some_and(is_word) && last.is_some_and(is_word) {
        return true;
    }
    flanks(before, first, true) && flanks(last, after, false)
}

fn exported_char(c: char) -> bool {
    c != '\r' && !('\u{7f}'..='\u{9f}').contains(&c)
}

fn first_exported(text: &str) -> Option<char> {
    text.chars().find(|&c| exported_char(c))
}

fn last_exported(text: &str) -> Option<char> {
    text.chars().rev().find(|&c| exported_char(c))
}

fn writes_nothing(node: &Value) -> bool {
    ty(node) == "comment" || (ty(node) == "text" && sv(node, "value").unwrap_or("").is_empty())
}

fn adjacent_deletion(list: &[&Value], at: usize) -> bool {
    let is_delete = |node: Option<&&Value>| node.is_some_and(|n| ty(n) == "delete");
    is_delete(list.iter().take(at).rev().find(|n| !writes_nothing(n)))
        || is_delete(list.iter().skip(at + 1).find(|n| !writes_nothing(n)))
}

/// Two emitted tilde runs would join into one GFM delimiter run, even across a node that wrote nothing.
fn adjacent_tilde_fallback(node: &Value, before: &str, written: String) -> String {
    if !matches!(ty(node), "delete" | "strike")
        || !before.ends_with("~~")
        || !written.starts_with("~~")
        || !written.ends_with("~~")
        || written.len() <= 4
    {
        return written;
    }
    let core = written
        .strip_prefix("~~")
        .and_then(|w| w.strip_suffix("~~"))
        .unwrap_or(&written);
    flanking_fallback(node, core)
}

/// The first character the inlines from `from` on would write; `previous` is the inline before them.
fn first_character(
    m: &State<'_, '_>,
    list: &[&Value],
    from: usize,
    previous: &Value,
) -> Option<char> {
    let node = list.iter().skip(from).find(|n| !writes_nothing(n))?;
    // The right of two adjacent marks on one delimiter character takes its HTML element where the run fails (`seam_safe`).
    if mark_delimiter(node).is_some() && shares_run(node, Some(previous)) {
        return Some('<');
    }
    leading_character(m, node)
}

/// The delimiter run of each mark the export can write with one.
fn mark_delimiter(node: &Value) -> Option<&'static str> {
    match ty(node) {
        "emphasis" => Some("*"),
        "strong" => Some("**"),
        "strike" | "delete" => Some("~~"),
        _ => None,
    }
}

/// Whether `node` and `previous` are marks whose delimiters are made of one character.
fn shares_run(node: &Value, previous: Option<&Value>) -> bool {
    let first = |n: &Value| mark_delimiter(n).and_then(|d| d.chars().next());
    previous.is_some_and(|p| first(p).is_some() && first(p) == first(node))
}

/// carve#2045: touching delimiter runs of one character read as one run. The right of two adjacent marks takes its
/// HTML element, unless they are an emphasis and a strong whose joined run can both close the left and open the right.
fn seam_safe(node: &Value, written: String, out: &str, list: &[&Value], at: usize) -> String {
    let previous = list
        .iter()
        .take(at)
        .rev()
        .find(|n| !writes_nothing(n))
        .copied();
    let (Some(previous), Some(delimiter)) = (previous, mark_delimiter(node)) else {
        return written;
    };
    if !shares_run(node, Some(previous)) {
        return written;
    }
    let closing = mark_delimiter(previous).unwrap_or(delimiter);
    if !written.starts_with(delimiter) || !out.ends_with(closing) {
        return written;
    }
    let core = written.trim_end_matches(char::is_whitespace);
    let trail = &written[core.len()..];
    if !core.ends_with(delimiter) || core.len() <= delimiter.len() * 2 {
        return written;
    }
    let inner = &core[delimiter.len()..core.len() - delimiter.len()];
    // The left mark may itself end in a combined emphasis/strong run. Another star run can re-pair it.
    if closing.starts_with('*')
        && out
            .len()
            .checked_sub(closing.len() + 1)
            .and_then(|i| out.as_bytes().get(i))
            == Some(&b'*')
    {
        return format!("{}{trail}", flanking_fallback(node, inner));
    }
    if closing != delimiter {
        let before = out[..out.len() - closing.len()].chars().next_back();
        if joined_run_flanks(before, inner.chars().next()) {
            return written;
        }
    }
    format!("{}{trail}", flanking_fallback(node, inner))
}

/// A run joined from `*` and `**` (the rule of 3 lets it split) works only where it can both open and close.
fn joined_run_flanks(before: Option<char>, after: Option<char>) -> bool {
    flanks(before, after, true) && flanks(before, after, false)
}

fn leading_character(m: &State<'_, '_>, node: &Value) -> Option<char> {
    Some(match ty(node) {
        "text" => return sv(node, "value").and_then(|v| v.chars().next()),
        "soft_break" | "hard_break" => '\n',
        "code" => '`',
        "smart_punctuation" => return m.x.smart_text(node).chars().next(),
        "link" | "image" | "autolink" => '[',
        // Every other inline starts with markup or a letter of its own; a letter stands for both.
        _ => 'a',
    })
}

fn single_line(m: &mut State<'_, '_>, f: impl FnOnce(&mut State<'_, '_>) -> R) -> R {
    m.single_line += 1;
    let out = f(m);
    m.single_line -= 1;
    out
}

fn element(m: &mut State<'_, '_>, tag: &str, node: &Value, base: &[&str]) -> R {
    Ok(format!(
        "<{tag}{}>{}</{tag}>",
        html_attributes(node.get("attrs"), base),
        inlines(m, children(node))?
    ))
}

/// An HTML mark separates its children's Markdown runs from enclosing runs.
fn html_mark(m: &mut State<'_, '_>, tag: &str, node: &Value) -> R {
    let boundary = std::mem::replace(&mut m.html_boundary, true);
    let out = element(m, tag, node, &[]);
    m.html_boundary = boundary;
    out
}

/// A delimiter run inside a run of the same delimiter would close the outer
/// one, so it takes the HTML element.
fn delimited_node(
    m: &mut State<'_, '_>,
    node: &Value,
    delimiter: &'static str,
    tag: &str,
    star_separated: bool,
) -> R {
    // Adjacent star runs can pair in a different order from the source marks (carve#7048).
    let clashes = if matches!(delimiter, "*" | "**") {
        (m.open.contains(&"*") && !(delimiter == "**" && (m.combined_strong || star_separated)))
            || (m.open.contains(&"**")
                && !(delimiter == "*" && (m.html_boundary || star_separated)))
    } else {
        m.open.contains(&delimiter)
    };
    if has_attributes(node) || clashes {
        return html_mark(m, tag, node);
    }
    m.open.push(delimiter);
    let previous_combined_strong = std::mem::replace(
        &mut m.combined_strong,
        delimiter == "*" && matches!(children(node), [only] if ty(only) == "strong"),
    );
    let inner = inlines(m, children(node));
    m.combined_strong = previous_combined_strong;
    m.open.pop();
    Ok(delimited(&inner?, delimiter, tag))
}

/// Every reader in `punctuation_readers`.
const EVERY_READER: u8 = 7;

/// carve#7180: a bit per reader that counts `c` as punctuation. `CommonMark` 0.31 (1) counts Unicode P and S;
/// cmark-gfm 0.29 (2, GitHub) only ASCII punctuation and P; micromark (4, the GFM importer) tests one UTF-16 unit,
/// so an astral character is a letter there.
fn punctuation_readers(c: char) -> u8 {
    static P_OR_S: Re = LazyLock::new(|| Regex::new(r"^[\p{P}\p{S}]$").ok());
    // The class table alone: compiling a second Unicode pattern costs more than a short document's export.
    static P: LazyLock<Vec<(char, char)>> = LazyLock::new(|| {
        let hir = regex_syntax::parse(r"\p{P}").ok();
        match hir.as_ref().map(regex_syntax::hir::Hir::kind) {
            Some(regex_syntax::hir::HirKind::Class(regex_syntax::hir::Class::Unicode(class))) => {
                class
                    .ranges()
                    .iter()
                    .map(|r| (r.start(), r.end()))
                    .collect()
            }
            _ => Vec::new(),
        }
    });
    // In ASCII, `\p{P}` and `\p{S}` together are exactly the ASCII punctuation.
    if c.is_ascii() {
        return if c.is_ascii_punctuation() {
            EVERY_READER
        } else {
            0
        };
    }
    let mut buffer = [0; 4];
    let text = c.encode_utf8(&mut buffer);
    if !hit(&P_OR_S, text) {
        return 0;
    }
    let at = P.partition_point(|&(start, _)| start <= c);
    let unicode_p = at
        .checked_sub(1)
        .and_then(|i| P.get(i))
        .is_some_and(|&(_, end)| c <= end);
    1 | if unicode_p { 2 } else { 0 } | if c.len_utf16() == 1 { 4 } else { 0 }
}

fn is_edge(c: Option<char>) -> bool {
    c.is_none_or(char::is_whitespace)
}

/// `CommonMark` 6.2: whether a run between `before` and `after` (none at a line edge) can open or close for every
/// reader; each reader that counts the inside character as punctuation needs punctuation or an edge outside.
fn flanks(before: Option<char>, after: Option<char>, opening: bool) -> bool {
    let (inside, outside) = if opening {
        (after, before)
    } else {
        (before, after)
    };
    let Some(inside) = inside.filter(|c| !c.is_whitespace()) else {
        return false;
    };
    let inside = punctuation_readers(inside);
    inside == 0
        || is_edge(outside)
        || outside.is_some_and(|c| inside & !punctuation_readers(c) == 0)
}

/// A delimiter run written next to a letter on one side and punctuation
/// inside does not flank (`CommonMark` 6.2), so such an emphasis is written
/// with its HTML element instead.
fn flanking_safe(
    node: &Value,
    written: String,
    before: Option<char>,
    next: impl FnOnce() -> Option<char>,
) -> String {
    let Some((lead, core, trail)) = mark_run(node, &written) else {
        return written;
    };
    let before = if lead.is_empty() {
        before
    } else {
        lead.chars().next_back()
    };
    let after = if trail.is_empty() {
        next()
    } else {
        trail.chars().next()
    };
    let nested_strong = ty(node) == "emphasis" && core.starts_with("**") && core.ends_with("**");
    let opening_inside = if nested_strong {
        core[2..].chars().next()
    } else {
        core.chars().next()
    };
    let closing_inside = if nested_strong {
        core[..core.len() - 2].chars().next_back()
    } else {
        core.chars().next_back()
    };
    if flanks(before, opening_inside, true) && flanks(closing_inside, after, false) {
        return written;
    }
    format!("{lead}{}{trail}", flanking_fallback(node, core))
}

/// carve#7182: the delimited run of a mark and the edge spaces `delimited` moved outside it.
fn mark_run<'w>(node: &Value, written: &'w str) -> Option<(&'w str, &'w str, &'w str)> {
    let delimiter = mark_delimiter(node)?;
    let (lead, run, trail) = if written.starts_with(delimiter) && written.ends_with(delimiter) {
        ("", written, "")
    } else {
        let run = written.trim_matches(char::is_whitespace);
        let start = written.len() - written.trim_start_matches(char::is_whitespace).len();
        (&written[..start], run, &written[start + run.len()..])
    };
    if !run.starts_with(delimiter) || !run.ends_with(delimiter) || run.len() <= delimiter.len() * 2
    {
        return None;
    }
    Some((
        lead,
        &run[delimiter.len()..run.len() - delimiter.len()],
        trail,
    ))
}

fn flanking_fallback(node: &Value, core: &str) -> String {
    match ty(node) {
        "delete" => format!("<del class=\"critic-delete\">{core}</del>"),
        "emphasis" => format!("<em>{core}</em>"),
        "strong" => format!("<strong>{core}</strong>"),
        _ => format!("<del>{core}</del>"),
    }
}

/// A code span whose fence is longer than any backtick run inside; a tab or
/// a line break needs the HTML element.
fn code_span(value: &str) -> String {
    let content = clean(value);
    if content.is_empty() {
        return "<code></code>".into();
    }
    // Markdown reads the text between two HTML tags, so every ASCII
    // punctuation character is a reference there; an empty comment around a
    // line break keeps the line from opening a block, and after `@` from
    // forming an autolink.
    if content.contains(['\n', '\t']) {
        let mut out = String::from("<code>");
        for ch in content.chars() {
            match ch {
                '\n' => out.push_str("<!---->&#10;<!---->"),
                '\t' | ' '..='/' | ':'..='@' | '['..='`' | '{'..='~' => {
                    let _ = write!(out, "&#{};", u32::from(ch));
                    if ch == '@' {
                        out.push_str("<!---->");
                    }
                }
                _ => out.push(ch),
            }
        }
        out.push_str("</code>");
        return out;
    }
    let mut longest = 0;
    let mut run = 0;
    for ch in content.chars() {
        if ch == '`' {
            run += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    let fence = "`".repeat(longest + 1);
    let spaced =
        content.starts_with(' ') && content.ends_with(' ') && content.contains(|c| c != ' ');
    let pad = content.starts_with('`') || content.ends_with('`') || spaced;
    if pad {
        format!("{fence} {content} {fence}")
    } else {
        format!("{fence}{content}{fence}")
    }
}

/// `decodeURIComponent`, or the text as it is where it does not decode.
fn safe_decode(fragment: &str) -> String {
    let mut out = Vec::with_capacity(fragment.len());
    let mut rest = fragment.as_bytes();
    while let Some((&b, tail)) = rest.split_first() {
        if b != b'%' {
            out.push(b);
            rest = tail;
            continue;
        }
        let byte = match tail {
            [h, l, ..] if h.is_ascii_hexdigit() && l.is_ascii_hexdigit() => {
                std::str::from_utf8(&[*h, *l])
                    .ok()
                    .and_then(|hex| u8::from_str_radix(hex, 16).ok())
            }
            _ => None,
        };
        let Some(byte) = byte else {
            return fragment.to_string();
        };
        out.push(byte);
        rest = tail.get(2..).unwrap_or_default();
    }
    String::from_utf8(out).unwrap_or_else(|_| fragment.to_string())
}

fn link_destination(m: &mut State<'_, '_>, href: &str, node: &Value) -> String {
    let allowed = m.x.allowed_destination(&strip_bidi(&clean(href)), node);
    if let Some(fragment) = allowed.strip_prefix('#')
        && let Some(slug) = m.slugs.get(&safe_decode(fragment))
    {
        return format!("#{slug}");
    }
    destination_text(&allowed)
}

/// The Markdown title of a link or image: its own, its definition's, or its
/// `title` attribute, as 0.1 wrote it (carve#7144).
fn tooltip<'a>(m: &'a State<'_, '_>, node: &'a Value) -> Option<&'a str> {
    let definition = m.x.definition_of(node);
    sv(node, "tooltip")
        .or_else(|| definition.and_then(|d| sv(d, "tooltip")))
        .or_else(|| title_attribute(node))
        .or_else(|| definition.and_then(title_attribute))
}

fn title_attribute(node: &Value) -> Option<&str> {
    node.get("attrs")?
        .get("keyValues")?
        .as_array()?
        .iter()
        .find(|pair| pair.get(0).and_then(Value::as_str) == Some("title"))?
        .get(1)?
        .as_str()
}

fn link(m: &mut State<'_, '_>, node: &Value) -> R {
    if let Some(key) = sv(node, "key").filter(|_| is_unresolved(node)) {
        return Ok(format!(
            "[{}\\]{}",
            inlines(m, children(node))?,
            escape_text(&reference_label(node, key), false)
        ));
    }
    if let Some(text) = m.x.comment_link_text(node) {
        return Ok(escape_text(&text, false));
    }
    if m.x.link_depth > 0 {
        return inlines(m, children(node));
    }
    let destination = link_destination(m, sv(node, "href").unwrap_or(""), node);
    m.x.link_depth += 1;
    let text = inlines(m, children(node));
    m.x.link_depth -= 1;
    let text = text?;
    Ok(match tooltip(m, node) {
        None => format!("[{text}]({destination})"),
        Some(title) => format!("[{text}]({destination} \"{}\")", escape_title(title)),
    })
}

fn image(m: &mut State<'_, '_>, node: &Value) -> String {
    let alt = escape_text(sv(node, "alt").unwrap_or(""), true);
    if let Some(key) = sv(node, "key").filter(|_| is_unresolved(node)) {
        return format!(
            "![{alt}\\]{}",
            escape_text(&reference_label(node, key), false)
        );
    }
    let src = strip_bidi(&clean(sv(node, "src").unwrap_or("")));
    let src = destination_text(&m.x.allowed_destination(&src, node));
    match tooltip(m, node) {
        None => format!("![{alt}]({src})"),
        Some(title) => format!("![{alt}]({src} \"{}\")", escape_title(title)),
    }
}

fn autolink(m: &mut State<'_, '_>, node: &Value) -> String {
    static URI: Re =
        LazyLock::new(|| Regex::new(r"^[A-Za-z][A-Za-z0-9+.-]{1,31}:[^<>\s\\]+$").ok());
    static EMAIL: Re = LazyLock::new(|| {
        Regex::new(r"^[A-Za-z0-9.!#$%&'*+/=?^_`{|}~-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)+$").ok()
    });
    let href_raw = sv(node, "href").unwrap_or("");
    let label = clean(sv(node, "text").unwrap_or(href_raw));
    if m.x.link_depth > 0 {
        return escape_text(&label, false);
    }
    let href = m.x.allowed_destination(&strip_bidi(&clean(href_raw)), node);
    if let Some(title) = title_attribute(node) {
        return format!(
            "[{}]({} \"{}\")",
            escape_text(&label, false),
            destination_text(&href),
            escape_title(title)
        );
    }
    if href == label && hit(&URI, &label) {
        return format!("<{label}>");
    }
    if href == format!("mailto:{label}") && hit(&EMAIL, &label) {
        return format!("<{label}>");
    }
    format!(
        "[{}]({})",
        escape_text(&label, false),
        destination_text(&href)
    )
}

fn inline(m: &mut State<'_, '_>, node: &Value) -> R {
    INLINES
        .iter()
        .find(|(name, _)| *name == ty(node))
        .map_or_else(|| Ok(String::new()), |(_, handler)| handler(m, node))
}

type InlineFn = fn(m: &mut State<'_, '_>, node: &Value) -> R;

const INLINES: &[(&str, InlineFn)] = &[
    ("text", inline_text),
    ("emphasis", inline_emphasis),
    ("strong", inline_strong),
    ("strike", inline_strike),
    ("underline", inline_underline),
    ("subscript", inline_subscript),
    ("superscript", inline_superscript),
    ("highlight", inline_highlight),
    ("insert", inline_insert),
    ("delete", inline_delete),
    ("small_caps", inline_small_caps),
    ("span", inline_span),
    ("code", inline_code),
    ("literal_inline", inline_literal_inline),
    ("math", inline_math),
    ("link", inline_link),
    ("image", inline_image),
    ("autolink", inline_autolink),
    ("xref", inline_xref),
    ("footnote_ref", inline_footnote_ref),
    ("inline_footnote", inline_inline_footnote),
    ("abbreviation", inline_abbreviation),
    ("ruby", inline_ruby),
    ("raw_inline", inline_raw_inline),
    ("symbol", inline_symbol),
    ("mention", inline_mention),
    ("tag", inline_tag),
    ("inline_extension", inline_inline_extension),
    ("critic_comment", inline_critic_comment),
    ("caption_number", inline_caption_number),
    ("citation_group", inline_citation_group),
    ("smart_punctuation", inline_smart_punctuation),
    ("non_breaking_space", inline_non_breaking_space),
    ("soft_break", inline_soft_break),
    ("hard_break", inline_hard_break),
];

fn inline_text(m: &mut State<'_, '_>, node: &Value) -> R {
    let value = sv(node, "value").unwrap_or("");
    Ok(escape_text_autolinks(
        value,
        m.x.link_depth > 0,
        &pairs_of(m, node, value),
        autolinks_of(m, node),
    ))
}

fn inline_emphasis(m: &mut State<'_, '_>, node: &Value) -> R {
    delimited_node(m, node, "*", "em", false)
}

fn inline_strong(m: &mut State<'_, '_>, node: &Value) -> R {
    delimited_node(m, node, "**", "strong", false)
}

fn inline_strike(m: &mut State<'_, '_>, node: &Value) -> R {
    delimited_node(m, node, "~~", "del", false)
}

fn inline_underline(m: &mut State<'_, '_>, node: &Value) -> R {
    element(m, "u", node, &[])
}

fn inline_subscript(m: &mut State<'_, '_>, node: &Value) -> R {
    element(m, "sub", node, &[])
}

fn inline_superscript(m: &mut State<'_, '_>, node: &Value) -> R {
    element(m, "sup", node, &[])
}

fn inline_highlight(m: &mut State<'_, '_>, node: &Value) -> R {
    element(m, "mark", node, &[])
}

fn inline_insert(m: &mut State<'_, '_>, node: &Value) -> R {
    element(m, "ins", node, &[])
}

fn inline_delete(m: &mut State<'_, '_>, node: &Value) -> R {
    if has_attributes(node) || m.open.contains(&"~~") {
        return element(m, "del", node, &["critic-delete"]);
    }
    m.open.push("~~");
    let body = inlines(m, children(node));
    m.open.pop();
    let body = body?;
    if body.is_empty()
        || body.starts_with(char::is_whitespace)
        || body.ends_with(char::is_whitespace)
    {
        return Ok(format!("<del class=\"critic-delete\">{body}</del>"));
    }
    Ok(delimited(&body, "~~", "del"))
}

fn inline_small_caps(m: &mut State<'_, '_>, node: &Value) -> R {
    element(m, "span", node, &["smallcaps"])
}

fn inline_span(m: &mut State<'_, '_>, node: &Value) -> R {
    Ok({
        let Some(abbr) = key_value(node, "abbr") else {
            return inlines(m, children(node));
        };
        m.abbr_depth += 1;
        let inner = inlines(m, children(node));
        m.abbr_depth -= 1;
        let inner = inner?;
        if abbr.is_empty() || !m.x.draw_derived(node, abbr) {
            return Ok(inner);
        }
        format!("<abbr title=\"{}\">{inner}</abbr>", escape_attribute(abbr))
    })
}

fn inline_code(_m: &mut State<'_, '_>, node: &Value) -> R {
    Ok(code_span(sv(node, "value").unwrap_or("")))
}

fn inline_literal_inline(m: &mut State<'_, '_>, node: &Value) -> R {
    Ok(escape_literal(m, node, sv(node, "value").unwrap_or("")))
}

/// Literal text outside link markup, with the autolink escapes of its node.
fn escape_literal(m: &State<'_, '_>, node: &Value, text: &str) -> String {
    escape_text_autolinks(text, false, &pairs_of(m, node, text), autolinks_of(m, node))
}

fn inline_math(_m: &mut State<'_, '_>, node: &Value) -> R {
    Ok({
        let value = escape_html(sv(node, "value").unwrap_or(""));
        let display = flag(node, "display");
        let number = match int(node, "number") {
            Some(n) if display => {
                format!(
                    " {} {n}",
                    escape_text(sv(node, "numberPrefix").unwrap_or(""), false)
                )
            }
            _ => String::new(),
        };
        if display {
            format!("$${value}$${number}")
        } else {
            format!("${value}${number}")
        }
    })
}

fn inline_link(m: &mut State<'_, '_>, node: &Value) -> R {
    link(m, node)
}

fn inline_image(m: &mut State<'_, '_>, node: &Value) -> R {
    Ok(image(m, node))
}

fn inline_autolink(m: &mut State<'_, '_>, node: &Value) -> R {
    Ok(autolink(m, node))
}

fn inline_xref(m: &mut State<'_, '_>, node: &Value) -> R {
    Ok({
        let (text, resolved) = m.x.xref_text(node);
        if !resolved {
            let key = sv(node, "key").unwrap_or("");
            let key = if m.x.link_depth > 0 {
                key.replace(']', "\\]")
            } else {
                key.to_string()
            };
            return Ok(format!("</#{}>", escape_html(&key)));
        }
        let href = sv(node, "href").unwrap_or("");
        let slug = m.slugs.get(&safe_decode(href.get(1..).unwrap_or("")));
        match slug {
            Some(slug) if m.x.link_depth == 0 => {
                format!("[{}](#{slug})", escape_text(&text, false))
            }
            _ => escape_text(&text, false),
        }
    })
}

fn inline_footnote_ref(m: &mut State<'_, '_>, node: &Value) -> R {
    Ok({
        let raw = sv(node, "key").unwrap_or("");
        let key = escape_html(raw);
        if node.get("number").is_none() && !m.footnotes.contains(raw) {
            return Ok(format!("\\[^{}\\]", key.replace('\\', "\\\\")));
        }
        format!("[^{key}]")
    })
}

fn inline_inline_footnote(m: &mut State<'_, '_>, node: &Value) -> R {
    let id = std::ptr::from_ref(node);
    if let Some((key, _)) = m.inline_notes.get(&id) {
        return Ok(format!("[^{key}]"));
    }
    while m
        .reserved_footnote_keys
        .contains(&m.next_inline_note.to_string())
    {
        m.next_inline_note += 1;
    }
    let key = m.next_inline_note.to_string();
    m.next_inline_note += 1;
    m.reserved_footnote_keys.insert(key.clone());
    let depth = std::mem::take(&mut m.x.link_depth);
    let unwrap = std::mem::take(&mut m.unwrap_strong);
    let inner = inlines(m, children(node));
    m.unwrap_strong = unwrap;
    m.x.link_depth = depth;
    let definition = with_marker(&format!("[^{key}]: "), &paragraph_text(&inner?), 4);
    m.inline_note_order
        .push((id, key.clone(), definition.clone()));
    m.inline_notes.insert(id, (key.clone(), definition));
    Ok(format!("[^{key}]"))
}

fn inline_abbreviation(m: &mut State<'_, '_>, node: &Value) -> R {
    Ok({
        let term = escape_html(sv(node, "key").unwrap_or(""));
        match m.x.expansion(node) {
            Some(expansion) if m.abbr_depth == 0 && m.x.draw_derived(node, &expansion) => {
                format!(
                    "<abbr title=\"{}\">{term}</abbr>",
                    escape_attribute(&expansion)
                )
            }
            _ => term,
        }
    })
}

fn inline_ruby(m: &mut State<'_, '_>, node: &Value) -> R {
    Ok({
        let mut out = format!("<ruby{}>", html_attributes(node.get("attrs"), &[]));
        for pair in list(node, "pairs") {
            out.push_str(&slot_inlines(m, list(pair, "base"))?);
            out.push_str("<rp>(</rp><rt>");
            out.push_str(&slot_inlines(m, list(pair, "annotation"))?);
            out.push_str("</rt><rp>)</rp>");
        }
        out.push_str("</ruby>");
        out
    })
}

fn inline_raw_inline(m: &mut State<'_, '_>, node: &Value) -> R {
    Ok({
        if sv(node, "format") != Some("html") {
            m.x.raw_dropped(node, false);
            return Ok(String::new());
        }
        m.x.loss(node, "raw-html-escaped", "Escaped raw HTML in Markdown");
        escape_raw_html(sv(node, "value").unwrap_or(""))
    })
}

fn inline_symbol(m: &mut State<'_, '_>, node: &Value) -> R {
    Ok(escape_literal(
        m,
        node,
        &format!(":{}:", sv(node, "name").unwrap_or("")),
    ))
}

fn inline_mention(m: &mut State<'_, '_>, node: &Value) -> R {
    let target = sv(node, "target").unwrap_or("");
    let label = sv(node, "label").map_or_else(|| format!("@{target}"), str::to_string);
    Ok(social(
        m,
        node,
        crate::options::SocialKind::Mention,
        target,
        &label,
    ))
}

fn inline_tag(m: &mut State<'_, '_>, node: &Value) -> R {
    let name = sv(node, "name").unwrap_or("");
    Ok(social(
        m,
        node,
        crate::options::SocialKind::Tag,
        name,
        &format!("#{name}"),
    ))
}

/// C2-H-126: a mention or a tag is a link where `social` gives a URL for
/// it, as in the HTML render; inside a link or without links it stays text.
fn social(
    m: &mut State<'_, '_>,
    node: &Value,
    kind: crate::options::SocialKind,
    name: &str,
    label: &str,
) -> String {
    // C2-H-167: a profile without links keeps the text.
    let social = m.x.social.is_some() || m.x.social_resolvers.is_some();
    let url =
        if !social || m.x.link_depth > 0 || !super::profile::admits_inline(m.x.profile, "link") {
            None
        } else {
            crate::social::social_url(
                m.x.social.as_ref(),
                m.x.social_resolvers.as_ref(),
                kind,
                name,
            )
        };
    match url {
        None => escape_literal(m, node, label),
        Some(url) => format!(
            "[{}]({})",
            escape_text(label, true),
            link_destination(m, &url, node)
        ),
    }
}

fn inline_inline_extension(m: &mut State<'_, '_>, node: &Value) -> R {
    Ok({
        let dotted = sv(node, "name").is_some_and(|n| n.contains('.'));
        match node.get("fallback").and_then(Value::as_array) {
            Some(fallback) if dotted => slot_inlines(m, fallback)?,
            _ => inlines(m, children(node))?,
        }
    })
}

fn inline_critic_comment(_m: &mut State<'_, '_>, node: &Value) -> R {
    Ok(format!(
        "<span class=\"critic-comment\">{}</span>",
        escape_text(sv(node, "value").unwrap_or(""), false)
    ))
}

fn inline_caption_number(_m: &mut State<'_, '_>, node: &Value) -> R {
    Ok(int(node, "n").map_or_else(|| "#".into(), |n| n.to_string()))
}

fn inline_citation_group(m: &mut State<'_, '_>, node: &Value) -> R {
    Ok(escape_literal(m, node, sv(node, "raw").unwrap_or("")))
}

fn inline_smart_punctuation(m: &mut State<'_, '_>, node: &Value) -> R {
    Ok(escape_text(m.x.smart_text(node), false))
}

fn inline_non_breaking_space(_m: &mut State<'_, '_>, _node: &Value) -> R {
    Ok("\u{a0}".into())
}

fn inline_soft_break(m: &mut State<'_, '_>, _node: &Value) -> R {
    Ok(if m.single_line > 0 { " " } else { "\n" }.into())
}

fn inline_hard_break(m: &mut State<'_, '_>, _node: &Value) -> R {
    Ok(if m.single_line > 0 { "<br>" } else { "\\\n" }.into())
}

/// Keeps a paragraph line from reading as a block of its own: a list marker,
/// a quote, a heading, a thematic break, a setext underline, or code by its
/// indentation. Spaces and tabs at the edges of a line are layout and go.
/// A line a backslash keeps from opening a list item, a quote, a heading, a
/// thematic break or a setext underline.
fn opens_block(text: &str, first: bool) -> bool {
    static PLUS_FIRST: Re = LazyLock::new(|| Regex::new(r"^[-+]([ \t]|$)").ok());
    static PLUS_LATER: Re = LazyLock::new(|| Regex::new(r"^[-+][ \t]+\S").ok());
    static ATX: Re = LazyLock::new(|| Regex::new(r"^#{1,6}([ \t]|$)").ok());
    static BREAK: Re = LazyLock::new(|| {
        Regex::new(r"^(?:-(?:[ \t]*-){2,}|_(?:[ \t]*_){2,}|\*(?:[ \t]*\*){2,})[ \t]*$").ok()
    });
    static SETEXT: Re = LazyLock::new(|| Regex::new(r"^(?:=+|-+)[ \t]*$").ok());
    hit(if first { &PLUS_FIRST } else { &PLUS_LATER }, text)
        || text.starts_with('>')
        || hit(&ATX, text)
        || hit(&BREAK, text)
        || (!first && hit(&SETEXT, text))
}

fn protect_line(line: &str, first: bool) -> String {
    static ORDERED: Re = LazyLock::new(|| Regex::new(r"^\d{1,9}[.)]([ \t]|$)").ok());
    static FOOTNOTE: Re = LazyLock::new(|| Regex::new(r"^\[\^(?:[^\]\\]|\\.)+\]:").ok());
    let mut text = hard_break_end(line.trim_matches([' ', '\t']));
    if text.is_empty() {
        return text;
    }
    if text.starts_with('|') || opens_block(&text, first) {
        text.insert(0, '\\');
    }
    if let Some(found) = ORDERED.as_ref().and_then(|r| r.find(&text)) {
        let digits = text[..found.end()].find(['.', ')']).unwrap_or(0);
        text.insert(digits, '\\');
    }
    if let Some(found) = FOOTNOTE.as_ref().and_then(|r| r.find(&text)) {
        text.insert(found.end() - 1, '\\');
    }
    text
}

/// A hard break keeps its backslash as the last character of the line, with no space before it.
fn hard_break_end(text: &str) -> String {
    let backslashes = text.len() - text.trim_end_matches('\\').len();
    match text.strip_suffix('\\') {
        Some(body) if backslashes % 2 == 1 => format!("{}\\", body.trim_end_matches([' ', '\t'])),
        _ => text.to_string(),
    }
}

fn is_delimiter_row(line: &str, above: &str) -> bool {
    if !line
        .chars()
        .all(|c| matches!(c, ' ' | '\t' | '|' | ':' | '-'))
    {
        return false;
    }
    let cells = line.trim().strip_prefix('|').unwrap_or(line.trim());
    let cells = cells.strip_suffix('|').unwrap_or(cells);
    let parts: Vec<_> = cells.split('|').collect();
    (parts.len() == 1 || above.contains('|'))
        && parts.iter().all(|cell| {
            let cell = cell.trim();
            let cell = cell.strip_prefix(':').unwrap_or(cell);
            let cell = cell.strip_suffix(':').unwrap_or(cell);
            !cell.is_empty() && cell.chars().all(|c| c == '-')
        })
}

fn protect_lines(text: &str, reset_on_blank: bool) -> Vec<String> {
    let lines: Vec<_> = text.split('\n').collect();
    let mut previous = "";
    let mut first = true;
    lines
        .iter()
        .map(|line| {
            let mut written = protect_line(line, first);
            if !first && !written.starts_with('\\') && is_delimiter_row(line, previous) {
                if let Some(at) = written.find('|') {
                    written.insert(at, '\\');
                } else {
                    written.insert(0, '\\');
                }
            }
            first = reset_on_blank && line.trim_matches([' ', '\t']).is_empty();
            previous = line;
            written
        })
        .collect()
}

fn paragraph_text(text: &str) -> String {
    let terminal = text.strip_suffix('\n').and_then(|line| {
        let count = line.len() - line.trim_end_matches('\\').len();
        (count % 2 == 1).then(|| format!("{}<br>", line.strip_suffix('\\').unwrap_or(line)))
    });
    let text = terminal.as_deref().unwrap_or(text);
    let lines = protect_lines(text, false);
    let last = lines.len().saturating_sub(1);
    lines
        .iter()
        .enumerate()
        .filter(|(at, line)| !line.is_empty() || *at == 0 || *at == last)
        .map(|(_, line)| line.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The Markdown written so far for a run of blocks, and the marker of the
/// list it ends with.
#[derive(Default)]
struct BlockRun {
    out: String,
    previous: Option<&'static str>,
}

/// The blocks of a container.
fn blocks(m: &mut State<'_, '_>, nodes: &[Value]) -> R {
    let mut run = BlockRun::default();
    write_blocks(m, &mut run, nodes)?;
    Ok(run.out)
}

/// Two lists in a row keep apart only where their markers differ, so the
/// second of two lists with the same bullet or delimiter takes the other one.
/// A flattened container writes its blocks into the same run, so a list
/// after it compares with the last block it wrote (carve#7147).
fn write_blocks(m: &mut State<'_, '_>, run: &mut BlockRun, nodes: &[Value]) -> Result<(), Error> {
    m.x.enter()?;
    for node in nodes {
        write_block(m, run, node)?;
    }
    m.x.leave();
    Ok(())
}

fn write_block(m: &mut State<'_, '_>, run: &mut BlockRun, node: &Value) -> Result<(), Error> {
    if is_flattened(node) {
        return write_flat(m, run, node);
    }
    if ty(node) == "list" {
        let mark = list_mark(node);
        let used = if run.previous == Some(mark) {
            alternate_mark(mark)
        } else {
            mark
        };
        run.out.push_str(&block(m, node, Some(used))?);
        run.previous = Some(used);
        return Ok(());
    }
    write_text(run, &block(m, node, None)?);
    Ok(())
}

/// A flattened container keeps its sibling run, with optional source comments around that run.
fn write_flat(m: &mut State<'_, '_>, run: &mut BlockRun, node: &Value) -> Result<(), Error> {
    let markers = carrier_markers(m, node);
    let admonition = ty(node) == "admonition";
    let Some(markers) = markers else {
        attributes_loss(m, node);
        return flatten(m, run, node);
    };
    if !admonition {
        attributes_loss(m, node);
    }
    run.out.push_str(&markers.head);
    m.carrier_depth += 1;
    m.admonition_depth += usize::from(admonition);
    let written = flatten(m, run, node);
    m.carrier_depth -= 1;
    m.admonition_depth -= usize::from(admonition);
    written?;
    run.out.push_str(&markers.tail);
    run.previous = None;
    Ok(())
}

fn write_text(run: &mut BlockRun, written: &str) {
    if written.is_empty() {
        return;
    }
    run.out.push_str(written);
    run.previous = None;
}

/// The containers Markdown has no form for: their title lines and blocks
/// join the blocks around them.
fn is_flattened(node: &Value) -> bool {
    matches!(
        ty(node),
        "section"
            | "admonition"
            | "directive"
            | "div"
            | "definition_list"
            | "include"
            | "block_extension"
    )
}

fn flatten(m: &mut State<'_, '_>, run: &mut BlockRun, node: &Value) -> Result<(), Error> {
    match ty(node) {
        "admonition" | "directive" => titled(m, run, node),
        "div" => {
            if let Some(converted) = list_table_div_as_table(node) {
                let label = sv(node, "groupLabel")
                    .map_or_else(String::new, |l| strong_line(&escape_text(l, false)));
                write_text(
                    run,
                    &format!(
                        "{label}{}",
                        table_with_sources(m, &converted.table, &converted.span_sources)?
                    ),
                );
                return Ok(());
            }
            m.x.loss(
                node,
                "markdown-container-flattened",
                "Flattened a container in Markdown",
            );
            titled(m, run, node)
        }
        "definition_list" => definition_list(m, run, node),
        "include" if node.get("children").is_none() => {
            let caption = m.caption(node);
            let line = m.x.unexpanded_include(node);
            let written = format!("{}\n\n", paragraph_text(&escape_text(&line, false)));
            write_text(run, &captioned(m, node, written, caption, "\n")?);
            Ok(())
        }
        "block_extension" => {
            if let Some(converted) = list_table_as_table(node) {
                let before_notes = m.inline_note_order.len();
                let label = node
                    .pointer("/props/label")
                    .and_then(Value::as_str)
                    .map_or_else(String::new, |l| strong_line(&escape_text(l, false)));
                let table = table_with_sources(m, &converted.table, &converted.span_sources)?;
                if let Some(notes) = m.inline_note_order.get(before_notes..) {
                    for (id, _, _) in notes {
                        m.inline_notes.remove(id);
                    }
                }
                write_text(run, &format!("{label}{table}"));
                return Ok(());
            }
            let fallback = list(node, "fallback");
            let nodes = if fallback.is_empty() {
                children(node)
            } else {
                fallback
            };
            write_blocks(m, run, nodes)
        }
        _ => write_blocks(m, run, children(node)),
    }
}

fn titled(m: &mut State<'_, '_>, run: &mut BlockRun, node: &Value) -> Result<(), Error> {
    write_text(run, &title_lines(m, node)?);
    write_blocks(m, run, children(node))
}

fn list_mark(node: &Value) -> &'static str {
    let marker = node.get("marker").unwrap_or(&Value::Null);
    if sv(marker, "kind") == Some("ordered") {
        return if sv(marker, "delimiter") == Some(")") {
            ")"
        } else {
            "."
        };
    }
    match sv(marker, "char") {
        Some("*") => "*",
        Some("+") => "+",
        _ => "-",
    }
}

fn alternate_mark(mark: &str) -> &'static str {
    match mark {
        "." => ")",
        ")" => ".",
        "-" => "*",
        _ => "-",
    }
}

const ATTRIBUTE_BLOCKS: [&str; 12] = [
    "heading",
    "paragraph",
    "code_block",
    "block_quote",
    "list",
    "table",
    "thematic_break",
    "admonition",
    "directive",
    "line_block",
    "definition_list",
    "figure_group",
];

fn attributes_loss(m: &mut State<'_, '_>, node: &Value) {
    if ATTRIBUTE_BLOCKS.contains(&ty(node)) && has_attributes(node) {
        m.x.loss(
            node,
            "markdown-attributes-dropped",
            "Dropped block attributes in Markdown",
        );
    }
}

fn block(m: &mut State<'_, '_>, node: &Value, mark: Option<&'static str>) -> R {
    if m.roundtrip && ty(node) == "figure_group" {
        attributes_loss(m, node);
        return carried_figure(m, node);
    }
    if m.roundtrip && ty(node) == "line_block" {
        attributes_loss(m, node);
        return carried_line_block(m, node);
    }
    if is_flattened(node) {
        // A flattened container written on its own, outside a run of its siblings.
        let mut run = BlockRun::default();
        write_block(m, &mut run, node)?;
        return Ok(run.out);
    }
    attributes_loss(m, node);
    match ty(node) {
        "list" => list_block(m, node, mark.unwrap_or_else(|| list_mark(node))),
        _ => BLOCKS
            .iter()
            .find(|(name, _)| *name == ty(node))
            .map_or_else(|| Ok(String::new()), |(_, handler)| handler(m, node)),
    }
}

type BlockFn = fn(m: &mut State<'_, '_>, node: &Value) -> R;

const BLOCKS: &[(&str, BlockFn)] = &[
    ("heading", block_heading),
    ("paragraph", block_paragraph),
    ("leaf_extension", block_leaf_extension),
    ("code_block", block_code_block),
    ("block_quote", block_block_quote),
    ("thematic_break", block_thematic_break),
    ("table", block_table),
    ("line_block", block_line_block),
    ("figure_group", block_figure_group),
    ("raw_block", block_raw_block),
    ("abbreviation_def", block_abbreviation_def),
    ("link_reference_definition", block_link_reference_definition),
];

fn block_heading(m: &mut State<'_, '_>, node: &Value) -> R {
    heading(m, node)
}

fn block_paragraph(m: &mut State<'_, '_>, node: &Value) -> R {
    let text = paragraph_text(&inlines(m, children(node))?);
    let caption = m.caption(node);
    if text.is_empty() && caption.is_none() {
        return Ok(String::new());
    }
    let written = format!("{text}\n\n");
    captioned(m, node, written, caption, "\n")
}

/// C2-A-222: a leaf extension with no handler is its label, as an inline extension is its content.
fn block_leaf_extension(m: &mut State<'_, '_>, node: &Value) -> R {
    let text = paragraph_text(&inlines(m, children(node))?);
    Ok(if text.is_empty() {
        String::new()
    } else {
        format!("{text}\n\n")
    })
}

fn block_code_block(m: &mut State<'_, '_>, node: &Value) -> R {
    let written = code_block(m, node);
    let caption = m.caption(node);
    captioned(m, node, written, caption, "\n")
}

fn block_block_quote(m: &mut State<'_, '_>, node: &Value) -> R {
    m.quote_depth += 1;
    let inner = blocks(m, children(node));
    m.quote_depth -= 1;
    let written = quote(&inner?);
    let caption = m.caption(node);
    captioned(m, node, written, caption, "\n\n")
}

fn block_thematic_break(_m: &mut State<'_, '_>, _node: &Value) -> R {
    Ok("---\n\n".into())
}

fn block_table(m: &mut State<'_, '_>, node: &Value) -> R {
    table(m, node)
}

fn block_line_block(m: &mut State<'_, '_>, node: &Value) -> R {
    line_block(m, node)
}

fn block_figure_group(m: &mut State<'_, '_>, node: &Value) -> R {
    figure_group(m, node)
}

fn block_raw_block(m: &mut State<'_, '_>, node: &Value) -> R {
    if sv(node, "format") != Some("html") {
        m.x.raw_dropped(node, true);
        return Ok(String::new());
    }
    m.x.loss(node, "raw-html-escaped", "Escaped raw HTML in Markdown");
    let text = protect_lines(&escape_raw_html(sv(node, "value").unwrap_or("")), true).join("\n");
    let text = if m.quote_depth > 0 {
        text.strip_suffix('\n').unwrap_or(&text)
    } else {
        trim_end_line(&text)
    };
    Ok(format!("{text}\n\n"))
}

fn block_abbreviation_def(_m: &mut State<'_, '_>, node: &Value) -> R {
    Ok(format!(
        "*[{}]: {}\n\n",
        escape_html(sv(node, "key").unwrap_or("")),
        escape_html(sv(node, "expansion").unwrap_or(""))
    ))
}

fn block_link_reference_definition(m: &mut State<'_, '_>, node: &Value) -> R {
    Ok(link_definition(m, node))
}

fn line_block(m: &mut State<'_, '_>, node: &Value) -> R {
    let mut lines = Vec::new();
    for line in children(node) {
        if ty(line) != "line" {
            continue;
        }
        let kids = children(line);
        let kids = match kids.split_last() {
            Some((end, rest)) if ty(end) == "hard_break" => rest,
            _ => kids,
        };
        let prior_verse = std::mem::replace(&mut m.verse, VerseMode::Line);
        let written = inlines(m, kids);
        m.verse = prior_verse;
        lines.push(paragraph_text(&written?));
    }
    Ok(if lines.is_empty() {
        String::new()
    } else {
        format!("{}\n\n", lines.join("\\\n"))
    })
}

fn definition_list(m: &mut State<'_, '_>, run: &mut BlockRun, node: &Value) -> Result<(), Error> {
    for child in children(node) {
        match ty(child) {
            "definition_term" => write_text(run, &strong_line(&inlines(m, children(child))?)),
            "definition_description" => write_blocks(m, run, children(child))?,
            _ => {}
        }
    }
    Ok(())
}

fn figure_group(m: &mut State<'_, '_>, node: &Value) -> R {
    let mut out = String::new();
    for child in children(node) {
        out.push_str(&panel(m, child)?);
    }
    if let Some(caption) = slot(node, "caption") {
        m.x.loss(
            node,
            "markdown-caption-flattened",
            "Flattened a caption in Markdown",
        );
        out.push_str(&strong_line(&caption_text(m, caption)?));
    }
    Ok(out)
}

/// A figure group is written as panels, but its source fence still brackets those panels.
fn carried_figure(m: &mut State<'_, '_>, node: &Value) -> R {
    let Some(markers) = carrier_markers(m, node) else {
        if m.admonition_depth > 0 {
            m.x.loss(
                node,
                "markdown-container-flattened",
                "Flattened a container in Markdown",
            );
        }
        return figure_group(m, node);
    };
    m.carrier_depth += 1;
    let body: R = children(node).iter().map(|child| panel(m, child)).collect();
    m.carrier_depth -= 1;
    let body = body?;
    let caption = match slot(node, "caption") {
        Some(caption) => {
            m.x.loss(
                node,
                "markdown-caption-flattened",
                "Flattened a caption in Markdown",
            );
            strong_line(&caption_text(m, caption)?)
        }
        None => String::new(),
    };
    Ok(format!("{}{body}{}{caption}", markers.head, markers.tail))
}

/// A line block is not flattened by the writer, but its Markdown lines still lose the container.
fn carried_line_block(m: &mut State<'_, '_>, node: &Value) -> R {
    let body = line_block(m, node)?;
    let markers = carrier_markers(m, node);
    if markers.is_none() && m.admonition_depth > 0 {
        m.x.loss(
            node,
            "markdown-container-flattened",
            "Flattened a container in Markdown",
        );
    }
    Ok(match markers {
        Some(markers) => format!("{}{body}{}", markers.head, markers.tail),
        None => body,
    })
}

fn carrier_markers(m: &State<'_, '_>, node: &Value) -> Option<Markers> {
    if !m.roundtrip {
        return None;
    }
    let carries = match ty(node) {
        "div" => list_table_div_as_table(node).is_none(),
        "admonition" | "directive" | "line_block" | "figure_group" => true,
        _ => false,
    };
    // The GFM importer pairs admonitions only; an inner unsupported pair would invalidate its outer pair.
    if !carries || (m.admonition_depth > 0 && ty(node) != "admonition") {
        return None;
    }
    markers(node, m.carrier_depth)
}

fn link_definition(m: &mut State<'_, '_>, node: &Value) -> String {
    let key = sv(node, "key").unwrap_or("");
    if m.referenced.contains(key) {
        return String::new();
    }
    let allowed =
        m.x.allowed_destination(&strip_bidi(&clean(sv(node, "href").unwrap_or(""))), node);
    let href = if allowed.is_empty() {
        "<>".to_string()
    } else {
        destination_text(&allowed)
    };
    let title =
        sv(node, "tooltip").map_or_else(String::new, |t| format!(" \"{}\"", escape_title(t)));
    let mut escaped = String::new();
    for c in key.chars() {
        if matches!(c, '[' | ']' | '\\') {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    format!("[{escaped}]: {href}{title}\n\n")
}

/// `text` on a line of its own in bold, or nothing where it is empty.
fn strong_line(text: &str) -> String {
    let run = delimited(&text.replace('\n', " "), "**", "strong");
    let run = trim_line(&run);
    if run.is_empty() {
        String::new()
    } else {
        format!("{run}\n\n")
    }
}

fn title_lines(m: &mut State<'_, '_>, node: &Value) -> R {
    let mut out = String::new();
    if node.get("title").is_some() {
        m.unwrap_strong += 1;
        let text = single_line(m, |m| inlines(m, list(node, "title")));
        m.unwrap_strong -= 1;
        out.push_str(&strong_line(&text?));
    }
    if let Some(label) = sv(node, "groupLabel").filter(|l| !l.is_empty()) {
        out.push_str(&strong_line(&escape_text(label, false)));
    }
    Ok(out)
}

fn caption_text(m: &mut State<'_, '_>, caption: &Value) -> R {
    single_line(m, |m| {
        let mut parts = Vec::new();
        for child in children(caption) {
            if ty(child) == "paragraph" {
                parts.push(inlines(m, children(child))?);
            } else {
                parts.push(trim_line(&blocks(m, std::slice::from_ref(child))?).to_string());
            }
        }
        Ok(trim_line(&parts.join(" ")).to_string())
    })
}

/// A host with its caption after it, as a paragraph of its own; Markdown has
/// no caption, so this is reported.
fn captioned(
    m: &mut State<'_, '_>,
    host: &Value,
    written: String,
    caption: Option<&Value>,
    separator: &str,
) -> R {
    let Some(caption) = caption else {
        return Ok(written);
    };
    m.x.loss(
        host,
        "markdown-caption-flattened",
        "Flattened a caption in Markdown",
    );
    // CARVE-P11-025: the flattened caption starts a line, so it is protected like a paragraph line.
    Ok(format!(
        "{}{separator}{}\n\n",
        trim_end_line(&written),
        protect_line(&caption_text(m, caption)?, true)
    ))
}

/// A panel of a figure group: the host, then its caption emphasized,
/// subordinate to the group's bold one.
fn panel(m: &mut State<'_, '_>, node: &Value) -> R {
    let caption = match ty(node) {
        "paragraph" | "code_block" | "block_quote" => slot(node, "caption"),
        _ => None,
    };
    let Some(caption) = caption else {
        return block(m, node, None);
    };
    m.x.loss(
        node,
        "markdown-caption-flattened",
        "Flattened a caption in Markdown",
    );
    let text = delimited(&caption_text(m, caption)?, "*", "em");
    let text = trim_line(&text);
    let held = m.uncaptioned.replace(std::ptr::from_ref(node));
    let host = block(m, node, None);
    m.uncaptioned = held;
    Ok(format!(
        "{}{}",
        host?,
        if text.is_empty() {
            String::new()
        } else {
            format!("{text}\n\n")
        }
    ))
}

// Tree text can carry line breaks, but a Markdown heading is one line; authored spaces and tabs stay.
fn heading_text(raw: &str) -> String {
    let mut text = String::with_capacity(raw.len());
    let mut in_break = false;
    for c in raw.chars() {
        if matches!(c, '\r' | '\n') {
            if !in_break {
                text.push(' ');
            }
            in_break = true;
        } else {
            text.push(c);
            in_break = false;
        }
    }
    trim_line(&text).to_string()
}

fn heading(m: &mut State<'_, '_>, node: &Value) -> R {
    static CLOSING: Re = LazyLock::new(|| Regex::new(r"(^|[ \t])(#+)$").ok());
    let raw = single_line(m, |m| inlines(m, children(node)))?;
    let text = heading_text(&raw);
    // A closing run of `#` would be read as the optional closing sequence.
    let text = match CLOSING.as_ref() {
        Some(r) => r.replace(&text, "$1\\$2").into_owned(),
        None => text,
    };
    let raw_level = int(node, "level").unwrap_or(1);
    // C2-H-209: Markdown spells levels 1 to 6; the first level a shift raised past 6 is reported.
    if raw_level > 6 && m.x.heading_shift != 0 && !m.x.shift_reported {
        m.x.shift_reported = true;
        let shift = m.x.heading_shift.to_string();
        let message = crate::diagnostic::Diagnostic::new(
            crate::heading_shift::ABOVE_6,
            &[("shift", shift.as_str())],
            None,
            None,
        )
        .message;
        m.x.loss(node, crate::heading_shift::ABOVE_6, message);
    }
    let level = usize::try_from(raw_level.clamp(1, 6)).unwrap_or(1);
    Ok(format!(
        "{}{}\n\n",
        "#".repeat(level),
        if text.is_empty() {
            String::new()
        } else {
            format!(" {text}")
        }
    ))
}

fn fence(content: &str, marker: char) -> String {
    let mut longest = 0;
    for line in content.split('\n') {
        let indent = line.len() - line.trim_start_matches(' ').len();
        if indent > 3 {
            continue;
        }
        let run = line[indent..].chars().take_while(|&c| c == marker).count();
        longest = longest.max(run);
    }
    marker.to_string().repeat(3.max(longest + 1))
}

/// The info string of a fence: the language, the title in quotes where there
/// is a language, and the group label.
fn fence_info(m: &mut State<'_, '_>, node: &Value) -> String {
    let syntax = clean(sv(node, "syntax").unwrap_or(""));
    let token = syntax
        .split([' ', '\t', '\n'])
        .next()
        .unwrap_or("")
        .to_string();
    // An attribute line's title wins over the one in the fence header, as in HTML.
    let title = key_value(node, "title").map(str::to_string).or_else(|| {
        node.get("title")
            .map(|_| plain_inline_text(m.x, list(node, "title")))
    });
    let mut info = token.clone();
    match title {
        Some(title) if !token.is_empty() => {
            let _ = write!(info, " \"{}\"", escape_title(&title));
        }
        Some(_) => m.x.loss(
            node,
            "fence-title-dropped",
            "Dropped a code fence title without a language in Markdown",
        ),
        None => {}
    }
    let label = sv(node, "groupLabel").unwrap_or("");
    if label.is_empty() {
        info
    } else {
        let label: String = clean(label)
            .chars()
            .filter(|c| !matches!(c, '[' | ']'))
            .collect();
        format!("{info} [{label}]")
    }
}

fn code_block(m: &mut State<'_, '_>, node: &Value) -> String {
    let content = clean(sv(node, "value").unwrap_or(""));
    let info = fence_info(m, node);
    let delimiter = fence(&content, if info.contains('`') { '~' } else { '`' });
    let body = if content.is_empty() || content.ends_with('\n') {
        content
    } else {
        format!("{content}\n")
    };
    let separator = if info.starts_with(delimiter.chars().next().unwrap_or('`')) {
        " "
    } else {
        ""
    };
    format!("{delimiter}{separator}{info}\n{body}{delimiter}\n\n")
}

fn quote(inner: &str) -> String {
    let lines: Vec<String> = inner
        .trim_end_matches('\n')
        .split('\n')
        .map(|line| {
            if line.is_empty() {
                ">".into()
            } else {
                format!("> {line}")
            }
        })
        .collect();
    format!("{}\n\n", lines.join("\n"))
}

/// Puts `marker` before the first line and indents the others by `pad`; an
/// empty line takes no indentation.
fn with_marker(marker: &str, content: &str, pad: usize) -> String {
    let indent = " ".repeat(pad);
    let lines: Vec<String> = content
        .trim_end_matches('\n')
        .split('\n')
        .enumerate()
        .map(|(at, line)| {
            if at == 0 {
                trim_end_line(&format!("{marker}{line}")).to_string()
            } else if line.is_empty() {
                String::new()
            } else {
                format!("{indent}{line}")
            }
        })
        .collect();
    format!("{}\n", lines.join("\n"))
}

fn list_block(m: &mut State<'_, '_>, node: &Value, mark: &str) -> R {
    let marker = node.get("marker").unwrap_or(&Value::Null);
    let ordered = sv(marker, "kind") == Some("ordered");
    if ordered && let Some(style) = sv(marker, "style").filter(|st| *st != "1") {
        let message = format!("Dropped the ordered list style \"{style}\" in Markdown");
        m.x.loss(node, "list-style-dropped", message);
    }
    let tight = sv(node, "spacing") == Some("tight");
    let mut counter = int(marker, "start").unwrap_or(1);
    let mut out = String::new();
    for (at, item) in children(node).iter().enumerate() {
        if !tight && at > 0 {
            out.push('\n');
        }
        let mut prefix = if ordered {
            let p = format!("{counter}{mark} ");
            counter += 1;
            p
        } else {
            format!("{mark} ")
        };
        let pad = prefix.chars().count();
        if let Some(task) = item.get("task") {
            prefix.push_str(if matches!(sv(task, "mark"), Some("x" | "X")) {
                "[x] "
            } else {
                "[ ] "
            });
        }
        let content = item_content(m, children(item), tight)?;
        out.push_str(&with_marker(&prefix, &content, pad));
    }
    out.push('\n');
    Ok(out)
}

static INTERRUPTERS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"^>",
        r"^#{1,6}(?:[ \t]|$)",
        r"^(?:`{3,}|~{3,})",
        r"^[-*+][ \t]+\S",
        r"^1[.)][ \t]+\S",
        r"^(?:\*[ \t]*){3,}$",
    ]
    .iter()
    .filter_map(|p| Regex::new(p).ok())
    .collect()
});

static DELIMITER_ROW: Re = LazyLock::new(|| Regex::new(r"^\|(?:[ \t]*:?-+:?[ \t]*\|)+$").ok());

fn last_line(text: &str) -> &str {
    text.split('\n')
        .rfind(|l| !trim_line(l).is_empty())
        .unwrap_or("")
}

/// Whether a tight item may write `written` right under the block above,
/// with no blank line that makes it loose.
fn separator_can_go(written: &str, above: Option<&str>, above_written: &str) -> bool {
    let mut lines = written.split('\n');
    let first = lines.next().unwrap_or("");
    let second = lines.next().unwrap_or("");
    if first.starts_with('|') {
        return hit(&DELIMITER_ROW, second)
            && above.is_some_and(|a| {
                matches!(a, "paragraph" | "heading" | "code_block" | "thematic_break")
            });
    }
    if matches!(above, Some("code_block" | "thematic_break" | "heading")) {
        return true;
    }
    if first.starts_with('>') && last_line(above_written).starts_with('>') {
        return false;
    }
    INTERRUPTERS.iter().any(|opener| opener.is_match(first))
}

/// The blocks of an item; a tight item drops the blank line between two
/// blocks wherever the second interrupts.
fn item_content(m: &mut State<'_, '_>, nodes: &[Value], tight: bool) -> R {
    let mut out = String::new();
    let mut above: Option<&str> = None;
    let mut above_written = String::new();
    let mut run = BlockRun::default();
    for child in nodes {
        run.out.clear();
        write_block(m, &mut run, child)?;
        let mut written = std::mem::take(&mut run.out);
        if written.is_empty() {
            continue;
        }
        if tight
            && ty(child) == "thematic_break"
            && matches!(above, Some("paragraph" | "block_quote"))
        {
            written = "***\n\n".into();
        }
        if (tight || above == Some("list"))
            && out.ends_with("\n\n")
            && separator_can_go(&written, above, &above_written)
        {
            out.pop();
        }
        out.push_str(&written);
        above = Some(ty(child));
        above_written = written;
    }
    Ok(out)
}

fn cell_text(m: &mut State<'_, '_>, cell: &Value) -> R {
    let text = single_line(m, |m| {
        let mut parts = Vec::new();
        for child in children(cell) {
            if ty(child) == "cell_paragraph" {
                parts.push(inlines(m, children(child))?);
            } else if ty(child) == "code_block" {
                parts.push(cell_code_text(child));
            } else {
                let written = blocks(m, std::slice::from_ref(child))?;
                let mut folded = String::new();
                let mut breaks = false;
                for c in trim_line(&written).chars() {
                    if c == '\n' {
                        breaks = true;
                        continue;
                    }
                    if breaks {
                        folded.push(' ');
                        breaks = false;
                    }
                    folded.push(c);
                }
                parts.push(folded);
            }
        }
        Ok(parts.join(" "))
    })?;
    Ok(escape_pipes(trim_line(&text.replace(['\r', '\n'], " "))))
}

/// A cell holds one line of inline content, so a code block gives its text without the fence (carve-js#5814).
fn cell_code_text(node: &Value) -> String {
    let value = sv(node, "value").unwrap_or("");
    let mut content = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' => {
                chars.next_if_eq(&'\n');
                content.push(' ');
            }
            '\n' => content.push(' '),
            _ => content.push(c),
        }
    }
    let written = if content.contains(['\\', '`', '*', '~', '[', ']', '_', '<', '&']) {
        escape_text(&content, false)
    } else {
        clean(&content)
    };
    trim_line(&written).to_owned()
}

/// GFM splits a row on every `|` that no backslash escapes, code spans included.
fn escape_pipes(cell: &str) -> String {
    let mut out = String::with_capacity(cell.len());
    for ch in cell.chars() {
        if ch == '|' {
            out.push_str("\\|");
        } else {
            out.push(ch);
        }
    }
    out
}

fn table_cells(
    m: &mut State<'_, '_>,
    row: &Value,
    is_header: bool,
    span_sources: &[Option<&Value>],
) -> Result<Vec<String>, Error> {
    let mut cells = Vec::new();
    for (column, cell) in children(row).iter().enumerate() {
        let source = cell
            .get("span")
            .and_then(|_| span_sources.get(column).copied().flatten());
        if source.is_some()
            || int(cell, "colspan").unwrap_or(1) > 1
            || int(cell, "rowspan").unwrap_or(1) > 1
        {
            m.x.loss(
                source.unwrap_or(cell),
                "table-span-flattened",
                "Flattened a spanned table cell while rendering markdown",
            );
        }
        if !is_header && flag(cell, "header") {
            m.x.loss(
                cell,
                "table-header-cell-demoted",
                "Wrote a header cell as an ordinary cell in Markdown",
            );
        }
        cells.push(if cell.get("span").is_none() {
            cell_text(m, cell)?
        } else {
            String::new()
        });
    }
    Ok(cells)
}

/// The rows of a table in order, comments left out.
fn rows_of(node: &Value) -> impl Iterator<Item = &Value> {
    children(node)
        .iter()
        .filter(|section| ty(section) != "comment")
        .flat_map(children)
        .filter(|row| ty(row) != "comment")
}

/// A table without a header row: each column takes the alignment of its
/// first cell that has one, as 0.1 wrote it (carve#7146).
fn body_aligns(node: &Value) -> Vec<Option<&str>> {
    let mut aligns: Vec<Option<&str>> = Vec::new();
    for row in rows_of(node) {
        for (at, cell) in children(row).iter().enumerate() {
            if aligns.len() <= at {
                aligns.resize(at + 1, None);
            }
            if let Some(slot @ None) = aligns.get_mut(at) {
                *slot = sv(cell, "align");
            }
        }
    }
    aligns
}

/// The alignment row cell of a column.
fn align_cell(column: Option<&Value>, fallback: Option<&str>) -> &'static str {
    let value = column
        .and_then(|c| sv(c, "resolvedAlign").or_else(|| sv(c, "align")))
        .or(fallback);
    match value {
        Some("left") => ":---",
        Some("center") => ":---:",
        Some("right") => "---:",
        _ => "---",
    }
}

fn table(m: &mut State<'_, '_>, node: &Value) -> R {
    table_with_sources(m, node, &[])
}

fn table_with_sources(
    m: &mut State<'_, '_>,
    node: &Value,
    span_sources: &[Vec<Option<&Value>>],
) -> R {
    let mut header: Option<Vec<String>> = None;
    let mut rows: Vec<Vec<String>> = Vec::new();
    {
        for (index, row) in rows_of(node).enumerate() {
            let cells_of = children(row);
            let is_header = !cells_of.is_empty()
                && cells_of
                    .iter()
                    .all(|c| flag(c, "header") || c.get("span").is_some());
            if is_header && (header.is_some() || !rows.is_empty()) {
                m.x.loss(
                    row,
                    "table-header-row-demoted",
                    "Wrote a header row as an ordinary row in Markdown",
                );
            }
            let cells = table_cells(
                m,
                row,
                is_header,
                span_sources.get(index).map_or(&[], Vec::as_slice),
            )?;
            if is_header && header.is_none() && rows.is_empty() {
                header = Some(cells);
            } else {
                rows.push(cells);
            }
        }
    }
    let columns = list(node, "columns");
    let width = rows
        .iter()
        .map(Vec::len)
        .chain([columns.len(), header.as_ref().map_or(0, Vec::len)])
        .max()
        .unwrap_or(0);
    let line = |cells: &[String]| {
        let mut padded: Vec<&str> = cells.iter().map(String::as_str).collect();
        padded.resize(width.max(cells.len()), "");
        format!("| {} |", padded.join(" | "))
    };
    let fallback = if header.is_none() {
        body_aligns(node)
    } else {
        Vec::new()
    };
    let align = |at: usize| align_cell(columns.get(at), fallback.get(at).copied().flatten());
    let mut out = format!(
        "{}\n| {} |\n",
        line(header.as_deref().unwrap_or(&[])),
        (0..width).map(align).collect::<Vec<_>>().join(" | ")
    );
    for row in &rows {
        out.push_str(&line(row));
        out.push('\n');
    }
    out.push('\n');
    let caption = m.caption(node);
    captioned(m, node, out, caption, "\n\n")
}

fn footnote_section(m: &mut State<'_, '_>, document: &Value) -> R {
    let mut definitions = HashMap::new();
    let live = m.x.live_notes.clone();
    for child in footnote_definitions(document, live.as_ref()) {
        let depth = std::mem::take(&mut m.x.link_depth);
        let body = blocks(m, children(child));
        m.x.link_depth = depth;
        let marker = format!("[^{}]: ", escape_html(sv(child, "key").unwrap_or("")));
        definitions.insert(std::ptr::from_ref(child), with_marker(&marker, &body?, 4));
    }
    if definitions.is_empty() && m.inline_notes.is_empty() {
        return Ok(String::new());
    }
    let mut out = String::new();
    let mut written_inline_notes = HashSet::new();
    let mut pending = vec![document];
    while let Some(node) = pending.pop() {
        let id = std::ptr::from_ref(node);
        if let Some(definition) = definitions.get(&id) {
            out.push_str(definition);
        } else if let Some((key, definition)) = m.inline_notes.get(&id) {
            out.push_str(definition);
            written_inline_notes.insert(key.clone());
        }
        let mut next = Vec::new();
        if let Some(map) = node.as_object() {
            for key in ["title", "children"] {
                if let Some(value) = map.get(key) {
                    note_children(value, &mut next);
                }
            }
            for (key, value) in map {
                if !matches!(key.as_str(), "title" | "children" | "pos" | "attrs") {
                    note_children(value, &mut next);
                }
            }
        }
        pending.extend(next.into_iter().rev());
    }
    append_unseen_inline_notes(m, &written_inline_notes, &mut out);
    Ok(out)
}

fn append_unseen_inline_notes(m: &State<'_, '_>, written: &HashSet<String>, out: &mut String) {
    for (_, key, definition) in &m.inline_note_order {
        if !written.contains(key) {
            out.push_str(definition);
        }
    }
}

fn note_children<'v>(value: &'v Value, out: &mut Vec<&'v Value>) {
    match value {
        Value::Array(items) => out.extend(items.iter().filter(|item| item.is_object())),
        Value::Object(_) => out.push(value),
        _ => {}
    }
}

fn frontmatter(document: &Value) -> String {
    let Some(node) = children(document).iter().find(|c| ty(c) == "frontmatter") else {
        return String::new();
    };
    let value = sv(node, "value").unwrap_or("");
    let value = value.strip_suffix('\n').unwrap_or(value);
    let format = sv(node, "format").unwrap_or("");
    format!(
        "---{}\n{value}\n---\n\n",
        if format == "yaml" { "" } else { format }
    )
}

const SLUG_CONTAINERS: [&str; 9] = [
    "section",
    "include",
    "block_quote",
    "div",
    "admonition",
    "directive",
    "list",
    "list_item",
    "footnote",
];

/// GFM's slug of the text of a heading: lower case, punctuation dropped, spaces as hyphens.
fn slug_text(
    x: &Exporter<'_>,
    nodes: &[Value],
    note_keys: &HashMap<*const Value, String>,
) -> String {
    let mut out = String::new();
    for node in nodes {
        if ty(node) == "inline_footnote" {
            if let Some(key) = note_keys.get(&std::ptr::from_ref(node)) {
                let _ = write!(out, "[^{key}]");
            }
        } else if contains_inline_note(children(node)) {
            out.push_str(&slug_text(x, children(node), note_keys));
        } else {
            out.push_str(&gfm_heading_text(x, std::slice::from_ref(node)));
        }
    }
    out
}

fn contains_inline_note(nodes: &[Value]) -> bool {
    nodes
        .iter()
        .any(|node| ty(node) == "inline_footnote" || contains_inline_note(children(node)))
}

fn gfm_slug(
    x: &Exporter<'_>,
    heading: &Value,
    note_keys: &HashMap<*const Value, String>,
) -> String {
    static DROP: Re = LazyLock::new(|| Regex::new(r"[^\p{L}\p{M}\p{N}\p{Pc} -]").ok());
    use unicode_normalization::UnicodeNormalization as _;
    let text: String = slug_text(x, children(heading), note_keys).nfc().collect();
    let lower = text.trim_matches([' ', '\t', '\n']).to_lowercase();
    match DROP.as_ref() {
        Some(r) => r.replace_all(&lower, "").replace(' ', "-"),
        None => lower.replace(' ', "-"),
    }
}

fn holds_slug_heading(nodes: &[Value]) -> bool {
    nodes.iter().any(|child| {
        ty(child) == "heading"
            || (SLUG_CONTAINERS.contains(&ty(child)) && holds_slug_heading(children(child)))
    })
}

/// The GFM slug of each heading with an id, in document order, with GFM's numbering of repeats.
fn heading_slugs(
    x: &Exporter<'_>,
    document: &Value,
    referenced_footnotes: &HashSet<&str>,
    note_keys: &HashMap<*const Value, String>,
) -> HashMap<String, String> {
    fn visit(
        x: &Exporter<'_>,
        nodes: &[Value],
        referenced_footnotes: &HashSet<&str>,
        note_keys: &HashMap<*const Value, String>,
        seen_footnotes: &mut HashSet<String>,
        slugs: &mut HashMap<String, String>,
        counts: &mut HashMap<String, usize>,
    ) {
        for child in nodes {
            if ty(child) == "footnote"
                && (!referenced_footnotes.contains(sv(child, "key").unwrap_or(""))
                    || !seen_footnotes.insert(sv(child, "key").unwrap_or("").to_string()))
            {
                continue;
            }
            if ty(child) == "heading" {
                let id = child
                    .get("attrs")
                    .and_then(|a| sv(a, "id"))
                    .or_else(|| sv(child, "generatedId"));
                let base = gfm_slug(x, child, note_keys);
                let seen = *counts.get(&base).unwrap_or(&0);
                counts.insert(base.clone(), seen + 1);
                if let Some(id) = id
                    && !slugs.contains_key(id)
                {
                    slugs.insert(
                        id.to_string(),
                        if seen == 0 {
                            base
                        } else {
                            format!("{base}-{seen}")
                        },
                    );
                }
            } else if SLUG_CONTAINERS.contains(&ty(child)) {
                visit(
                    x,
                    children(child),
                    referenced_footnotes,
                    note_keys,
                    seen_footnotes,
                    slugs,
                    counts,
                );
            }
        }
    }
    let mut slugs = HashMap::new();
    visit(
        x,
        children(document),
        referenced_footnotes,
        note_keys,
        &mut HashSet::new(),
        &mut slugs,
        &mut HashMap::new(),
    );
    slugs
}

/// Each node of the tree, with the footnote definition it sits in (none at the top level).
fn each_owned_node<'v>(root: &'v Value, visit: &mut impl FnMut(&'v Value, Option<&'v Value>)) {
    let mut pending: Vec<(&Value, Option<&Value>)> = vec![(root, None)];
    while let Some((node, owner)) = pending.pop() {
        if node.get("type").is_some() {
            visit(node, owner);
        }
        let inner = if ty(node) == "footnote" {
            Some(node)
        } else {
            owner
        };
        let Some(map) = node.as_object() else {
            continue;
        };
        for (key, value) in map {
            if key == "pos" || key == "attrs" {
                continue;
            }
            match value {
                Value::Array(items) => {
                    pending.extend(items.iter().filter(|i| i.is_object()).map(|i| (i, inner)));
                }
                Value::Object(_) => pending.push((value, inner)),
                _ => {}
            }
        }
    }
}

/// Only footnotes reached from visible content take part in heading numbering.
/// `refs` holds each footnote reference with the definition it sits in.
fn visible_footnotes<'v>(
    document: &'v Value,
    live: Option<&HashSet<String>>,
    refs: &[(Option<&'v Value>, &'v str)],
) -> HashSet<&'v str> {
    let definitions: HashMap<&str, &Value> = footnote_definitions(document, live)
        .into_iter()
        .map(|def| (sv(def, "key").unwrap_or(""), def))
        .collect();
    if definitions.is_empty() {
        return HashSet::new();
    }
    let mut found = HashSet::new();
    let mut pending = Vec::new();
    let mut inside: HashMap<*const Value, Vec<&str>> = HashMap::new();
    for &(owner, key) in refs {
        match owner {
            None => {
                if found.insert(key) {
                    pending.push(key);
                }
            }
            Some(owner) => inside
                .entry(std::ptr::from_ref(owner))
                .or_default()
                .push(key),
        }
    }
    while let Some(key) = pending.pop() {
        let Some(&definition) = definitions.get(key) else {
            continue;
        };
        for &key in inside
            .get(&std::ptr::from_ref(definition))
            .into_iter()
            .flatten()
        {
            if found.insert(key) {
                pending.push(key);
            }
        }
    }
    found
}

/// The byte length of a list marker and the blanks after it (`[-+*]` or one
/// to nine digits and `.` or `)`, then at least one space or tab).
fn fence_list_prefix(content: &str) -> Option<usize> {
    let bytes = content.as_bytes();
    let marker = match bytes.first()? {
        b'-' | b'+' | b'*' => 1,
        _ => {
            let digits = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
            if !(1..=9).contains(&digits) || !matches!(bytes.get(digits), Some(b'.' | b')')) {
                return None;
            }
            digits + 1
        }
    };
    let blanks = bytes
        .iter()
        .skip(marker)
        .take_while(|b| matches!(b, b' ' | b'\t'))
        .count();
    (blanks > 0).then_some(marker + blanks)
}

fn advance_column(mut column: usize, prefix: &str) -> usize {
    for byte in prefix.bytes() {
        column = if byte == b'\t' {
            (column / 4 + 1) * 4
        } else {
            column + 1
        };
    }
    column
}

fn fence_line(line: &str, allow_list: bool) -> Option<(char, usize, bool, usize, usize)> {
    let mut content = line;
    let mut quotes = 0;
    let mut column = 0;
    loop {
        let trimmed = content.trim_start_matches([' ', '\t']);
        column = advance_column(column, &content[..content.len() - trimmed.len()]);
        content = trimmed;
        if let Some(rest) = content.strip_prefix('>') {
            quotes += 1;
            column += 1;
            content = rest;
        } else if allow_list && let Some(end) = fence_list_prefix(content) {
            column = advance_column(column, &content[..end]);
            content = &content[end..];
        } else {
            break;
        }
    }
    let marker = content.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let count = content.chars().take_while(|c| *c == marker).count();
    (count >= 3).then(|| {
        (
            marker,
            count,
            content[count..].trim().is_empty(),
            quotes,
            column,
        )
    })
}

fn collapse_blank_lines(text: &str) -> String {
    if !text.contains("\n\n\n") {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut run = 0;
    let mut open: Option<(char, usize, usize, usize)> = None;
    for line in text.split_inclusive('\n') {
        let candidate = line.trim_end_matches('\n');
        if let Some((marker, width, quotes, max_column)) = open {
            if let Some((found, count, empty_tail, depth, column)) = fence_line(candidate, false)
                && found == marker
                && count >= width
                && empty_tail
                && depth == quotes
                && column <= max_column
            {
                open = None;
            }
        } else if let Some((marker, width, _, quotes, column)) = fence_line(candidate, true) {
            open = Some((marker, width, quotes, column + 3));
        }
        for c in line.chars() {
            if c == '\n' {
                run += 1;
                if run > 2 && open.is_none() {
                    continue;
                }
            } else {
                run = 0;
            }
            out.push(c);
        }
    }
    out
}

/// The Markdown of a resolved tree.
pub fn export_markdown(x: &mut Exporter<'_>, roundtrip: bool) -> R {
    let document = x.document;
    let mut footnotes = HashSet::new();
    let mut reserved_footnote_keys = HashSet::new();
    let mut referenced = HashSet::new();
    let mut notes_hold_headings = false;
    let mut note_refs = Vec::new();
    each_owned_node(document, &mut |node, owner| match ty(node) {
        "footnote" => {
            let key = sv(node, "key").unwrap_or("");
            footnotes.insert(key);
            reserved_footnote_keys.insert(key.to_string());
            notes_hold_headings = notes_hold_headings || holds_slug_heading(children(node));
        }
        "footnote_ref" => {
            let key = sv(node, "key").unwrap_or("");
            note_refs.push((owner, key));
            reserved_footnote_keys.insert(key.to_string());
        }
        "link" | "image" => {
            if let Some(key) = sv(node, "key").filter(|_| !is_unresolved(node)) {
                referenced.insert(key);
            }
        }
        _ => {}
    });
    // Only a footnote with a heading can shift the slug numbering.
    let referenced_footnotes = if notes_hold_headings {
        visible_footnotes(document, x.live_notes.as_ref(), &note_refs)
    } else {
        HashSet::new()
    };
    let mut slug_note_keys = HashMap::new();
    let mut slug_reserved = reserved_footnote_keys.clone();
    let mut slug_next = 1;
    each_owned_node(document, &mut |node, _| {
        if ty(node) == "inline_footnote" {
            while slug_reserved.contains(&slug_next.to_string()) {
                slug_next += 1;
            }
            let key = slug_next.to_string();
            slug_reserved.insert(key.clone());
            slug_note_keys.insert(std::ptr::from_ref(node), key);
            slug_next += 1;
        }
    });
    let slugs = heading_slugs(x, document, &referenced_footnotes, &slug_note_keys);
    let mut m = State {
        x,
        slugs,
        footnotes,
        reserved_footnote_keys,
        inline_notes: HashMap::new(),
        inline_note_order: Vec::new(),
        next_inline_note: 1,
        referenced,
        abbr_depth: 0,
        inline_level: 0,
        underscore_pairs: None,
        open: Vec::new(),
        html_boundary: false,
        combined_strong: false,
        single_line: 0,
        unwrap_strong: 0,
        uncaptioned: None,
        autolinks: None,
        autolink_line: false,
        verse: VerseMode::Regular,
        quote_depth: 0,
        roundtrip,
        carrier_depth: 0,
        admonition_depth: 0,
    };
    let written = format!(
        "{}{}",
        blocks(&mut m, children(document))?,
        footnote_section(&mut m, document)?
    );
    let body = collapse_blank_lines(&written);
    let body = trim_end_line(body.trim_start_matches('\n'));
    let head = frontmatter(document);
    if body.is_empty() {
        return Ok(if head.is_empty() {
            String::new()
        } else {
            format!("{}\n", head.trim_end())
        });
    }
    Ok(strip_bidi(&format!("{head}{body}\n")))
}
