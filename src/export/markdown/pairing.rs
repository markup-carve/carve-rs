//! Private Markdown export pairing stage.

use super::{
    Exporter, HashSet, Literal, NodeId, R, State, Value, VerseMode, autolink_escapes, children,
    clean, cleaned_len, delimited_node, element, escape_text_autolinks, flanking_fallback,
    flanking_safe, flanks, has_attributes, inline, inline_underscore_pairs, is_joining,
    is_skipped_break, is_word, may_flank, merged_underscore_pairs, pairs_of, strip_bidi, sv, ty,
};

/// The list of inlines to write: in a title, each strong without attributes
/// gives way to its children.
pub(super) fn flattened<'n>(m: &State<'_, '_>, nodes: &'n [Value]) -> Vec<&'n Value> {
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
pub(super) fn inline_literal(node: &Value) -> Option<String> {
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
pub(super) fn flattened_inlines(node: &Value) -> Option<&[Value]> {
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

/// Runs `read` with the literal text of a node: C2-H-163 makes a refused link of `comment` literal text too.
fn with_literal<T>(x: &Exporter<'_>, read: impl FnOnce(Literal<'_>) -> T) -> T {
    read(&|node| inline_literal(node).or_else(|| refused_literal(x, node)))
}

/// The text that stands for a refused link, without the characters that the export drops at its end.
fn refused_literal(x: &Exporter<'_>, node: &impl crate::view::JsonTree) -> Option<String> {
    x.refused_link_text(node)
        .map(|text| strip_bidi(&clean(&text)))
}

/// The outermost inline list outside link text decides the autolink escapes
/// for every list it writes.
pub(super) fn enter_autolink_line<'v>(m: &mut State<'_, 'v>, nodes: &'v [Value]) -> bool {
    if m.autolink_line || m.x.link_depth > 0 {
        return false;
    }
    m.autolink_line = true;
    m.autolinks = with_literal(m.x, |literal| {
        autolink_escapes(nodes, literal, flattened_inlines)
    });
    true
}

pub(super) fn leave_autolink_line(m: &mut State<'_, '_>, root: bool) {
    if root {
        m.autolink_line = false;
        m.autolinks = None;
    }
}

pub(super) fn autolinks_of<'s>(
    m: &'s State<'_, '_>,
    node: &'s Value,
) -> Option<&'s HashSet<usize>> {
    if m.x.link_depth > 0 {
        return None;
    }
    m.autolinks.as_ref()?.get(&NodeId::of(node))
}

pub(super) fn verse_lead_text(list: &[&Value]) -> Option<usize> {
    for (at, node) in list.iter().enumerate() {
        let kind = ty(node);
        if kind != "comment" && (kind != "text" || sv(node, "value") != Some("")) {
            return (kind == "text").then_some(at);
        }
    }
    None
}

pub(super) fn inlines<'v>(m: &mut State<'_, 'v>, nodes: &'v [Value]) -> R {
    let star_children = std::mem::take(&mut m.star_children);
    m.x.enter()?;
    let autolink_root = enter_autolink_line(m, nodes);
    let inside = m.inline_level > 0;
    let list = flattened(m, nodes);
    // A title's unwrapped strong moves other nodes to the list's edges.
    let star_edge = std::mem::replace(&mut m.star_edge, star_children && list.len() == nodes.len());
    let lead_text = if matches!(m.verse, VerseMode::Line) && !inside {
        verse_lead_text(&list)
    } else {
        None
    };
    let prior_pairs = if list.len() > 1 {
        with_literal(m.x, |literal| inline_underscore_pairs(&list, literal)).map(|local| {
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
                m.star_edge = star_edge;
                if let Some(prior) = prior_pairs {
                    m.underscore_pairs = prior;
                }
                leave_autolink_line(m, autolink_root);
                return Err(e);
            }
        };
        let written = if mark_delimiter(node).is_some() {
            seam_safe(m.x, node, written, &out, &list, at)
        } else {
            written
        };
        let before = out.chars().last();
        let safe = flanking_safe(node, written, before, || {
            first_character(m, &list, at + 1, node)
        });
        bang_before_link(&mut out, &safe);
        let safe = adjacent_tilde_fallback(node, &out, safe);
        last_break = hard_break_at(node, &safe, out.len()).or(last_break);
        out.push_str(&safe);
        at += 1;
    }
    m.inline_level -= 1;
    m.star_edge = star_edge;
    if let Some(prior) = prior_pairs {
        m.underscore_pairs = prior;
    }
    leave_autolink_line(m, autolink_root);
    m.x.leave();
    Ok(terminal_break(out, last_break))
}

/// A literal `!` right before a link would turn the pair into an image, so it takes an escape.
fn bang_before_link(out: &mut String, next: &str) {
    if !next.starts_with('[') || !out.ends_with('!') {
        return;
    }
    let slashes = out[..out.len() - 1]
        .bytes()
        .rev()
        .take_while(|b| *b == b'\\')
        .count();
    if slashes % 2 == 0 {
        out.insert(out.len() - 1, '\\');
    }
}

/// `at` when `node` is a hard break written as a backslash line end.
pub(super) fn hard_break_at(node: &Value, written: &str, at: usize) -> Option<usize> {
    (ty(node) == "hard_break" && written == "\\\n").then_some(at)
}

/// A backslash at the end of the content reads as text, so the last hard
/// break that only whitespace follows in its inline list is `<br>`; with
/// nothing visible before it, an empty comment keeps a lone `<br>` from
/// opening an HTML block.
pub(super) fn terminal_break(out: String, at: Option<usize>) -> String {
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

pub(super) fn write_text_run(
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
pub(super) fn verse_text(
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
pub(super) fn slot_inlines<'v>(m: &mut State<'_, 'v>, nodes: &'v [Value]) -> R {
    let unwrap = std::mem::take(&mut m.unwrap_strong);
    let out = inlines(m, nodes);
    m.unwrap_strong = unwrap;
    out
}

/// The first character the inlines from `from` on would write.
/// Two deletions with no emitted text between them would join their GFM tilde runs.
pub(super) fn inline_at<'v>(m: &mut State<'_, 'v>, list: &[&'v Value], at: usize) -> R {
    let Some(&node) = list.get(at) else {
        return Ok(String::new());
    };
    let kind = ty(node);
    if kind == "delete" && adjacent_deletion(m.x, list, at) {
        return element(m, "del", node, &["critic-delete"]);
    }
    if !matches!(kind, "emphasis" | "strong") || m.open.is_empty() {
        return inline(m, node);
    }
    let text = |node: Option<&&_>| {
        let node = node?;
        match ty(node) {
            "text" => Some(sv(node, "value").unwrap_or("").to_owned()),
            "smart_punctuation" => Some(m.x.smart_text(node).to_owned()),
            _ => None,
        }
    };
    let content = children(node);
    let sides = StarSides {
        before: at.checked_sub(1).and_then(|i| text(list.get(i))),
        after: text(list.get(at + 1)),
        first: text(content.first().as_ref()),
        last: text(content.last().as_ref()),
        opens_with_outer: m.star_edge && at == 0,
        closes_with_outer: m.star_edge && at + 1 == list.len(),
    };
    let separated = sides.separated(kind == "strong");
    if kind == "emphasis" {
        delimited_node(m, node, "*", "em", separated)
    } else {
        delimited_node(m, node, "**", "strong", separated)
    }
}

/// What stands beside a nested star run and inside its edges: plain text, or `None` for other inlines.
struct StarSides {
    before: Option<String>,
    after: Option<String>,
    first: Option<String>,
    last: Option<String>,
    opens_with_outer: bool,
    closes_with_outer: bool,
}

impl StarSides {
    /// carve#8039, #8057 and #8190: text on both sides, or text on one side and the enclosing delimiter on the
    /// other (`**a *b***`), keeps a nested opposite star run from pairing with the enclosing one. Both sides
    /// touching keeps the element (carve#7048).
    fn separated(&self, strong: bool) -> bool {
        let (Some(first), Some(last)) = (self.first.as_deref(), self.last.as_deref()) else {
            return false;
        };
        let (before, after) = (self.before.as_deref(), self.after.as_deref());
        match (self.opens_with_outer, self.closes_with_outer, before, after) {
            (true, false, _, Some(text)) => touching_star_text(text, first, last, true),
            (false, true, Some(text), _) => touching_star_text(text, first, last, false),
            (false, false, Some(before), Some(after)) => {
                separated_by_text(before, after, first, last, strong)
            }
            _ => false,
        }
    }
}

/// The inner run touches the enclosing delimiter on one side. The text side must be non-blank, and the inner run
/// there must pair only one way for every reader, or it could close or open the enclosing run instead.
fn touching_star_text(text: &str, first: &str, last: &str, at_opening: bool) -> bool {
    if text
        .chars()
        .filter(|&c| exported_char(c))
        .all(char::is_whitespace)
    {
        return false;
    }
    let (Some(first), Some(last)) = (first_exported(first), last_exported(last)) else {
        return false;
    };
    let pairs_one_way = |before: Option<char>, after: Option<char>, opening: bool| {
        flanks(before, after, opening) && !may_flank(before, after, !opening)
    };
    if at_opening {
        let after = first_exported(text);
        !first.is_whitespace()
            && !after.is_some_and(is_joining)
            && pairs_one_way(Some(last), after, false)
    } else {
        !last.is_whitespace() && pairs_one_way(last_exported(text), Some(first), true)
    }
}

/// Whitespace on one side joins the runs; on both sides only a strong inside emphasis reads back (`***b***`,
/// carve#8069).
pub(super) fn separated_by_text(
    before_text: &str,
    after_text: &str,
    first: &str,
    last: &str,
    strong: bool,
) -> bool {
    let blank = |text: &str| {
        text.chars()
            .filter(|&c| exported_char(c))
            .all(char::is_whitespace)
    };
    let (blank_before, blank_after) = (blank(before_text), blank(after_text));
    if (blank_before || blank_after) && !(strong && blank_before && blank_after) {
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

pub(super) fn exported_char(c: char) -> bool {
    c != '\r' && !('\u{7f}'..='\u{9f}').contains(&c)
}

pub(super) fn first_exported(text: &str) -> Option<char> {
    text.chars().find(|&c| exported_char(c))
}

pub(super) fn last_exported(text: &str) -> Option<char> {
    text.chars().rev().find(|&c| exported_char(c))
}

/// Whether `node` leaves no character between its neighbors: a comment, or a text or refused link without text.
fn is_silent(x: &Exporter<'_>, node: &Value) -> bool {
    match ty(node) {
        "comment" => true,
        "text" => sv(node, "value").unwrap_or("").is_empty(),
        _ => refused_literal(x, node).is_some_and(|text| text.is_empty()),
    }
}

pub(super) fn adjacent_deletion(x: &Exporter<'_>, list: &[&Value], at: usize) -> bool {
    let is_delete = |node: Option<&&Value>| node.is_some_and(|n| ty(n) == "delete");
    is_delete(list.iter().take(at).rev().find(|n| !is_silent(x, n)))
        || is_delete(list.iter().skip(at + 1).find(|n| !is_silent(x, n)))
}

/// Two emitted tilde runs would join into one GFM delimiter run, even across a node that wrote nothing.
pub(super) fn adjacent_tilde_fallback(node: &Value, before: &str, written: String) -> String {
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
pub(super) fn first_character(
    m: &State<'_, '_>,
    list: &[&Value],
    from: usize,
    previous: &Value,
) -> Option<char> {
    let node = list.iter().skip(from).find(|n| !is_silent(m.x, n))?;
    // The right of two adjacent marks on one delimiter character takes its HTML element where the run fails (`seam_safe`).
    if mark_delimiter(node).is_some() && shares_run(node, Some(previous)) {
        return Some('<');
    }
    leading_character(m, node)
}

/// The delimiter run of each mark the export can write with one.
pub(super) fn mark_delimiter(node: &Value) -> Option<&'static str> {
    match ty(node) {
        "emphasis" => Some("*"),
        "strong" => Some("**"),
        "strike" | "delete" => Some("~~"),
        _ => None,
    }
}

/// Whether `node` and `previous` are marks whose delimiters are made of one character.
pub(super) fn shares_run(node: &Value, previous: Option<&Value>) -> bool {
    let first = |n: &Value| mark_delimiter(n).and_then(|d| d.chars().next());
    previous.is_some_and(|p| first(p).is_some() && first(p) == first(node))
}

/// carve#2045: touching delimiter runs of one character read as one run. The right of two adjacent marks takes its
/// HTML element, unless they are an emphasis and a strong whose joined run can both close the left and open the right.
pub(super) fn seam_safe(
    x: &Exporter<'_>,
    node: &Value,
    written: String,
    out: &str,
    list: &[&Value],
    at: usize,
) -> String {
    let previous = list
        .iter()
        .take(at)
        .rev()
        .find(|n| !is_silent(x, n))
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
pub(super) fn joined_run_flanks(before: Option<char>, after: Option<char>) -> bool {
    flanks(before, after, true) && flanks(before, after, false)
}

pub(super) fn leading_character(m: &State<'_, '_>, node: &Value) -> Option<char> {
    Some(match ty(node) {
        "text" => return sv(node, "value").and_then(|v| v.chars().next()),
        "soft_break" | "hard_break" => '\n',
        "code" => '`',
        "smart_punctuation" => return m.x.smart_text(node).chars().next(),
        "link" | "autolink" => {
            let refused = refused_literal(m.x, node);
            return refused.map_or(Some('['), |text| text.chars().next());
        }
        "image" => '[',
        // Every other inline starts with markup or a letter of its own; a letter stands for both.
        _ => 'a',
    })
}
