//! GFM's extended autolinks in literal text (the 0.1 writer rule PART 11
//! section 8i, carve#7068): the `:` of a bare `http://`, `https://` or
//! `ftp://`, the `.` of a bare `www.` and the `@` of a bare address would turn
//! text into a link. The decision reads the inline line as a whole, so a URL
//! split across nodes is caught as well. Port of carve-js
//! `src/export/markdown-autolinks.ts`; positions are char indices.

use super::common::{children, ty};
use super::places::NodeId;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// The escaped positions of each node's literal text, keyed on the node.
pub(super) type Escapes<'v> = HashMap<NodeId<'v>, HashSet<usize>>;

/// The literal text a node writes without a Markdown or HTML boundary.
pub(super) type Literal<'f> = &'f dyn Fn(&Value) -> Option<String>;
/// The inlines a node writes with no markup of its own around them.
pub(super) type Flattened = fn(&Value) -> Option<&[Value]>;

/// Whether `value` holds a `:`, `.` or `@` that could open an autolink.
pub(super) fn is_candidate(value: &str) -> bool {
    value.starts_with('.') || value.contains("w.") || value.contains('@') || colon_candidate(value)
}

/// `:(?://|/?$)`.
fn colon_candidate(value: &str) -> bool {
    value.match_indices(':').any(|(at, _)| {
        let rest = &value[at + 1..];
        rest.starts_with("//") || rest.is_empty() || rest == "/"
    })
}

struct Spot<'v> {
    node: NodeId<'v>,
    local: usize,
    global: usize,
}

struct LineView<'v, 'f> {
    view: Vec<char>,
    spots: Vec<Spot<'v>>,
    literal: Literal<'f>,
    flattened: Flattened,
}

fn has_candidate(list: &[Value], literal: Literal<'_>, flattened: Flattened) -> bool {
    list.iter().any(|node| {
        // The raw text of the two most common nodes skips the copy `literal` makes.
        if matches!(ty(node), "text" | "literal_inline") {
            return is_candidate(node.get("value").and_then(Value::as_str).unwrap_or(""));
        }
        match literal(node) {
            Some(value) => is_candidate(&value),
            None => has_candidate(
                flattened(node).unwrap_or_else(|| children(node)),
                literal,
                flattened,
            ),
        }
    })
}

fn add_literal<'v>(line: &mut LineView<'v, '_>, node: &'v Value, value: &str) {
    // A symbol keeps its colons: 0.1 wrote `:name:` as it stands.
    if ty(node) != "symbol" && is_candidate(value) {
        for (local, ch) in value.chars().enumerate() {
            if matches!(ch, ':' | '.' | '@') {
                line.spots.push(Spot {
                    node: NodeId::of(node),
                    local,
                    global: line.view.len() + local,
                });
            }
        }
    }
    line.view.extend(value.chars());
}

/// GFM links nothing in link text, so a link's text is one boundary of the line.
fn is_opaque(node: &Value) -> bool {
    matches!(ty(node), "link" | "image" | "autolink")
}

fn add_inline<'v>(line: &mut LineView<'v, '_>, node: &'v Value) {
    if let Some(value) = (line.literal)(node) {
        add_literal(line, node, &value);
        return;
    }
    match ty(node) {
        "soft_break" | "hard_break" => {
            line.view.push('\n');
            return;
        }
        "comment" => return,
        _ => {}
    }
    if let Some(flat) = (line.flattened)(node) {
        for child in flat {
            add_inline(line, child);
        }
        return;
    }
    let kids = node.get("children").and_then(Value::as_array);
    let Some(kids) = kids.filter(|_| !is_opaque(node)) else {
        line.view.push('~');
        return;
    };
    // The delimiter runs the writer spells as Markdown stand in the line between their text and the rest.
    let delimited = matches!(ty(node), "emphasis" | "strong" | "strike" | "delete");
    line.view.push(if delimited { '*' } else { '<' });
    for child in kids {
        add_inline(line, child);
    }
    line.view.push(if delimited { '*' } else { '>' });
}

/// The positions of `list`'s literal text that need an escape, by node. The
/// line view keeps the literal text and stands a boundary character in for
/// every mark or element the writer spells, and for every node whose text GFM
/// never links (code, links and images).
pub(super) fn autolink_escapes<'v>(
    list: &'v [Value],
    literal: Literal<'_>,
    flattened: Flattened,
) -> Option<Escapes<'v>> {
    if !has_candidate(list, literal, flattened) {
        return None;
    }
    let mut line = LineView {
        view: Vec::new(),
        spots: Vec::new(),
        literal,
        flattened,
    };
    for node in list {
        add_inline(&mut line, node);
    }
    let mut escapes: Option<Escapes<'v>> = None;
    for spot in &line.spots {
        if opens_autolink(&line.view, spot.global) {
            escapes
                .get_or_insert_with(HashMap::new)
                .entry(spot.node)
                .or_default()
                .insert(spot.local);
        }
    }
    escapes
}

fn opens_autolink(line: &[char], offset: usize) -> bool {
    match line.get(offset) {
        Some(':') => opens_scheme_autolink(line, offset),
        Some('.') => opens_www_autolink(line, offset),
        _ => opens_email_autolink(line, offset),
    }
}

fn before(line: &[char], at: usize, back: usize) -> Option<char> {
    at.checked_sub(back).and_then(|i| line.get(i)).copied()
}

/// U1: the `:` of `http://`, `https://` or `ftp://` not after an ASCII letter.
fn opens_scheme_autolink(line: &[char], offset: usize) -> bool {
    if line.get(offset + 1..offset + 3) != Some(&['/', '/'][..]) {
        return false;
    }
    let head: String = line
        .get(offset.saturating_sub(5)..offset)
        .unwrap_or_default()
        .iter()
        .collect::<String>()
        .to_ascii_lowercase();
    let Some(scheme) = ["https", "http", "ftp"]
        .into_iter()
        .find(|s| head.ends_with(s))
    else {
        return false;
    };
    !before(line, offset, scheme.len() + 1).is_some_and(|c| c.is_ascii_alphabetic())
}

/// U2: the `.` of `www.` not after an ASCII letter or digit.
fn opens_www_autolink(line: &[char], offset: usize) -> bool {
    if offset < 3 || line.get(offset - 3..offset) != Some(&['w', 'w', 'w'][..]) {
        return false;
    }
    !before(line, offset, 4).is_some_and(|c| c.is_ascii_alphanumeric())
}

fn is_domain_character(c: Option<&char>) -> bool {
    c.is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}

/// E1: a local part of `[A-Za-z0-9._+-]`, then labels of `[A-Za-z0-9_-]`
/// joined by periods, at least one period, and a last character that is
/// neither `-` nor `_`. Walked character by character: the line can hold many
/// addresses.
fn opens_email_autolink(line: &[char], offset: usize) -> bool {
    if !before(line, offset, 1)
        .is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '+' | '-'))
    {
        return false;
    }
    let mut at = offset + 1;
    let mut periods = 0;
    while at < line.len() {
        if is_domain_character(line.get(at)) {
            at += 1;
            continue;
        }
        if line.get(at) == Some(&'.') && at > offset + 1 && is_domain_character(line.get(at + 1)) {
            periods += 1;
            at += 1;
            continue;
        }
        break;
    }
    periods > 0 && !matches!(line.get(at - 1), Some('_' | '-'))
}
