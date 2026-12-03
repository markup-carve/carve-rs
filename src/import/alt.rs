//! carve#7516: the lines of an alt text, and the block images it allows.

use super::dom::Id;
use super::inline::ty;
use super::value::Value;
use super::{Code, Cx};

pub(super) fn wraps(alt: Option<&Value>) -> bool {
    alt.and_then(Value::as_str)
        .is_some_and(|alt| alt.contains('\n'))
}

fn lone_image(children: &[Value]) -> Option<&Value> {
    match children {
        [only] if ty(only) == "image" && only["refForm"] != "shortcut" => Some(only),
        _ => None,
    }
}

/// C2-B-197: a block image is one line, so neither a shortcut reference nor an image whose alt text wraps is one.
pub(super) fn is_block_image(children: &[Value]) -> bool {
    lone_image(children).is_some_and(|image| !wraps(image.get("alt")))
}

/// Whether only its wrapped alt text keeps the image of a paragraph from being a block image (C2-B-197).
pub(super) fn is_wrapped_image(block: &Value) -> bool {
    ty(block) == "paragraph"
        && block["children"]
            .as_array()
            .and_then(|children| lone_image(children))
            .is_some_and(|image| wraps(image.get("alt")))
}

pub(super) fn join_alt_lines(image: &mut Value) -> bool {
    let joined = match image["alt"].as_str() {
        Some(alt) if alt.contains('\n') => alt.replace('\n', " "),
        _ => return false,
    };
    image.set("alt", joined);
    true
}

/// C2-I-002, as the parser's line end: trailing spaces and tabs go, except a space behind an odd run of backslashes.
fn line_end(line: &str) -> &str {
    let kept = line.trim_end_matches([' ', '\t']);
    if !line[kept.len()..].starts_with(' ') {
        return kept;
    }
    let slashes = kept.len() - kept.trim_end_matches('\\').len();
    if slashes % 2 == 1 {
        line.get(..=kept.len()).unwrap_or(kept)
    } else {
        kept
    }
}

/// The lines of `value` without the spaces and tabs that a parse removes at their edges (C2-I-002).
fn edged_lines(value: &str) -> impl Iterator<Item = &str> {
    let mut lines = value.split('\n').enumerate().peekable();
    std::iter::from_fn(move || {
        let (index, line) = lines.next()?;
        let start = if index == 0 {
            line
        } else {
            line.trim_start_matches([' ', '\t'])
        };
        Some(if lines.peek().is_none() {
            start
        } else {
            line_end(start)
        })
    })
}

pub(super) fn line_edges(value: &str) -> String {
    edged_lines(value).collect::<Vec<_>>().join("\n")
}

/// Whether whitespace stands next to a line feed, the only place where [`alt_lines`] changes a text.
fn breaks_at_whitespace(value: &str) -> bool {
    value.as_bytes().windows(2).any(|pair| {
        matches!(
            pair,
            [b'\n', b' ' | b'\t' | b'\n'] | [b' ' | b'\t' | b'\r', b'\n']
        )
    })
}

/// C2-M-050: an alt text is inline content of its paragraph, so it holds no blank line and no space at a line edge.
fn alt_lines(value: &str) -> String {
    let value = value.replace("\r\n", "\n");
    let lines: Vec<&str> = edged_lines(&value).collect();
    let last = lines.len() - 1;
    let kept: Vec<&str> = lines
        .into_iter()
        .enumerate()
        .filter(|&(index, line)| !line.is_empty() || index == 0 || index == last)
        .map(|(_, line)| line)
        .collect();
    kept.join("\n")
}

impl Cx {
    /// C2-M-050: the alt text as a parse reads its lines.
    pub(super) fn spell_alt(&mut self, id: Id, image: &mut super::value::Map) {
        let Some(alt) = image.get("alt").and_then(Value::as_str) else {
            return;
        };
        if !breaks_at_whitespace(alt) {
            return;
        }
        let spelled = alt_lines(alt);
        if spelled != alt {
            image.insert("alt".into(), spelled.into());
            self.report(
                id,
                Code::WhitespaceNormalized,
                "Whitespace around a line ending of an alt text removed",
            );
        }
    }

    /// C2-M-043: only a block image takes a caption, so the alt text of a captioned image stands on one line.
    pub(super) fn join_captioned_alt(&mut self, blocks: &mut [Value], id: Id) {
        let [block] = blocks else { return };
        if !is_wrapped_image(block) {
            return;
        }
        if let Some(image) = block
            .get_mut("children")
            .and_then(Value::as_array_mut)
            .and_then(|children| children.first_mut())
        {
            join_alt_lines(image);
        }
        block.set("role", "image");
        self.report(
            id,
            Code::WhitespaceNormalized,
            "Line break in the alt text of a captioned image read as a space",
        );
    }
}
