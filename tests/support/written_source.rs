//! How a written source compares with the `carve` a case states (C2-W-166;
//! conformance/README.md, "Backslashes of a repair"): byte for byte, except
//! that text that needs a repair may take other backslashes.
#![allow(dead_code)]

use carve::api::{
    Carve, EncodeOptions, FormatOptions, ParseOptions, WriterExtension, encode_tree_with,
};
use serde_json::Value;

/// The calls `conforms` asks; a test replaces them by an engine that writes
/// other backslashes.
pub trait Engine {
    /// Whether `fmt` returns the source unchanged and reports no loss.
    fn stable(&self, source: &str) -> bool;
    fn tree(&self, source: &str) -> Option<Value>;
}

/// This engine under the options of a case.
impl Engine for FormatOptions {
    fn stable(&self, source: &str) -> bool {
        Carve::new()
            .format_with_diagnostics(source, self)
            .is_ok_and(|again| {
                again.source == source
                    && !again
                        .diagnostics
                        .iter()
                        .any(|entry| is_loss(entry.code.as_str()))
            })
    }

    fn tree(&self, source: &str) -> Option<Value> {
        let mut carve = Carve::new();
        for extension in &self.extensions {
            if let WriterExtension::Standard(name) = extension {
                carve.enable_standard(*name, false).ok()?;
            }
        }
        let tree = carve.parse(source, &ParseOptions::default()).ok()?;
        let mut encode = EncodeOptions::default();
        encode.positions = false;
        let mut value = deep(&encode_tree_with(&tree, encode));
        strip(&mut value);
        Some(value)
    }
}

/// The JSON of a tree nested deeper than serde allows by default.
fn deep(text: &str) -> Value {
    let mut de = serde_json::Deserializer::from_str(text);
    de.disable_recursion_limit();
    serde::Deserialize::deserialize(&mut de).unwrap_or(Value::Null)
}

/// Whether a `fmt` or a `write` reports the code for something it lost
/// (C2-W-134). A parse warning beside it is no loss.
pub fn is_loss(code: &str) -> bool {
    matches!(
        code,
        "field-unspellable" | "structure-unspellable" | "writer-refused"
    )
}

/// Drops the source geometry that the tree equality of C2-A-162 skips.
pub fn strip(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            for name in ["pos", "segments", "srcByteLength"] {
                fields.remove(name);
            }
            fields.values_mut().for_each(strip);
        }
        Value::Array(items) => items.iter_mut().for_each(strip),
        _ => {}
    }
}

/// Whether `written` stands for the `expected` source of a case. `same_losses`
/// says that the call reported exactly the losses the case states; without that
/// only the same bytes conform.
pub fn conforms(expected: &str, written: &str, same_losses: bool, engine: &impl Engine) -> bool {
    if written == expected {
        return true;
    }
    if !same_losses || without_backslashes(written) != without_backslashes(expected) {
        return false;
    }
    let Some(tree) = engine.tree(expected) else {
        return false;
    };
    engine.tree(written).as_ref() == Some(&tree)
        && engine.stable(written)
        && !bare_sources(expected, written)
            .iter()
            .any(|bare| engine.tree(bare).as_ref() == Some(&tree))
}

/// `expected` where `written` stands for it, for a comparison that shows both sources where it does not.
pub fn written_as(written: &str, expected: &str) -> String {
    let conforms = conforms(expected, written, true, &FormatOptions::default());
    if conforms { expected } else { written }.to_owned()
}

/// Whether `reported` holds one entry for each of `stated` and no other.
pub fn reports_exactly<T, W>(
    reported: &[T],
    stated: &[W],
    matches: impl Fn(&W, &T) -> bool,
) -> bool {
    reported.len() == stated.len() && reports_each(reported, stated, matches)
}

/// Whether `reported` holds an entry of its own for each of `stated`, beside any others.
pub fn reports_each<T, W>(reported: &[T], stated: &[W], matches: impl Fn(&W, &T) -> bool) -> bool {
    let fits: Vec<Vec<bool>> = stated
        .iter()
        .map(|wanted| {
            reported
                .iter()
                .map(|entry| matches(wanted, entry))
                .collect()
        })
        .collect();
    let mut owner = vec![None; reported.len()];
    (0..stated.len()).all(|wanted| {
        let mut tried = vec![false; reported.len()];
        assign(wanted, &fits, &mut owner, &mut tried)
    })
}

/// Gives the stated entry `wanted` a report it fits. An earlier entry moves to
/// another report where that makes room.
fn assign(
    wanted: usize,
    fits: &[Vec<bool>],
    owner: &mut [Option<usize>],
    tried: &mut [bool],
) -> bool {
    for at in 0..owner.len() {
        if tried[at] || !fits[wanted][at] {
            continue;
        }
        tried[at] = true;
        if owner[at].is_none_or(|earlier| assign(earlier, fits, owner, tried)) {
            owner[at] = Some(wanted);
            return true;
        }
    }
    false
}

fn is_escape(text: &str) -> bool {
    let mut chars = text.chars();
    chars.next() == Some('\\') && chars.next().is_some_and(|c| c.is_ascii_punctuation())
}

fn without_backslashes(source: &str) -> String {
    source
        .char_indices()
        .filter(|&(at, _)| !is_escape(&source[at..]))
        .map(|(_, c)| c)
        .collect()
}

/// The expected source with each part bare in which `written` differs, one at a
/// time, and with all of them bare.
fn bare_sources(expected: &str, written: &str) -> Vec<String> {
    let wanted = parts(expected);
    let mut out = vec![wanted.iter().map(|text| bare_text(text)).collect()];
    let mut lines = written.split_inclusive('\n');
    for (index, text) in wanted.iter().enumerate() {
        let length = text.split_inclusive('\n').count();
        let found: String = lines.by_ref().take(length).collect();
        if *text != found {
            let mut parts = wanted.clone();
            parts[index] = bare_text(text);
            out.push(parts.concat());
        }
    }
    out
}

/// The runs of blank lines, also in a quote, and the lines between them split before each list item.
fn parts(source: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut last = None;
    for line in source.split_inclusive('\n') {
        let blank = line.trim_matches([' ', '\t', '>', '\n']).is_empty();
        match out.last_mut() {
            Some(part) if last == Some(blank) && !starts_item(line) => part.push_str(line),
            _ => out.push(line.to_owned()),
        }
        last = Some(blank);
    }
    out
}

/// Whether the line starts a list item (C2-B-034, C2-B-036) after its
/// indentation and quote marks.
fn starts_item(line: &str) -> bool {
    let line = line.trim_start_matches([' ', '\t', '>']);
    let marker = line.split([' ', '\t', '\n']).next().unwrap_or_default();
    let roman = |value: &str| {
        let upper = value.chars().all(|c| "IVXLCDM".contains(c));
        (2..=9).contains(&value.len()) && (upper || value.chars().all(|c| "ivxlcdm".contains(c)))
    };
    match marker.strip_suffix(['.', ')']) {
        None => matches!(marker, "-" | "*"),
        Some("") => marker == ".",
        Some(value) if value.bytes().all(|b| b.is_ascii_digit()) => value.len() <= 9,
        Some(value) => {
            roman(value) || (value.len() == 1 && value.as_bytes()[0].is_ascii_alphabetic())
        }
    }
}

/// One part without the escapes of its text. A literal backslash, written as
/// two, stays, and so do comment lines, code spans, link destinations and
/// quoted attribute values.
fn bare_text(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let line_start = out.is_empty() || out.ends_with('\n');
        let end = match first {
            _ if line_start && is_comment(rest) => rest.find('\n').unwrap_or(rest.len()),
            '`' => code_end(rest),
            ']' if rest.starts_with("](") => closed_end(rest, ')'),
            '=' if rest.starts_with("=\"") => closed_end(rest, '"'),
            '\\' if is_escape(rest) => 2,
            _ => first.len_utf8(),
        };
        let dropped = usize::from(is_escape(rest) && !rest.starts_with("\\\\"));
        out.push_str(&rest[dropped..end]);
        rest = &rest[end..];
    }
    out
}

/// The end of the destination or value that the first two characters open, or
/// of the first character where `close` does not follow on the line.
fn closed_end(text: &str, close: char) -> usize {
    let mut escaped = false;
    for (at, c) in text.char_indices().skip(2) {
        match c {
            '\n' => break,
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            c if c == close => return at + 1,
            _ => {}
        }
    }
    1
}

fn is_comment(line: &str) -> bool {
    line.trim_start_matches([' ', '\t', '>']).starts_with("%%")
}

/// The end of the code span that the leading backtick run opens, or of the run
/// alone where nothing closes it.
fn code_end(text: &str) -> usize {
    let run = |text: &str| text.len() - text.trim_start_matches('`').len();
    let open = run(text);
    let mut at = open;
    while let Some(next) = text[at..].find('`') {
        let close = run(&text[at + next..]);
        at += next + close;
        if close == open {
            return at;
        }
    }
    open
}
