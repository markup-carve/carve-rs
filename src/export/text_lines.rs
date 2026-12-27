//! The lines of the plain-text and ANSI exports: trims, prefixes and the join of blank lines between blocks.

use std::borrow::Cow;

// U+0000 stands for a non-breaking space until the end, so the trims leave it alone.
pub(super) const NBSP_HOLD: char = '\0';

/// Marks an empty code line of the plain target until the end, so that neither the trims nor the join of blank
/// lines takes it. `State::clean` drops U+007F from author text.
const BLANK_HOLD: char = '\u{7f}';

fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r')
}

/// Trims spaces, tabs and line breaks, keeping a held non-breaking space.
pub(super) fn trim(text: &str) -> &str {
    text.trim_matches(is_space)
}

pub(super) fn trim_end(text: &str) -> &str {
    text.trim_end_matches(is_space)
}

pub(super) fn prefix_lines(content: &str, prefix: &str) -> String {
    content
        .split('\n')
        .map(|line| {
            if line.is_empty() || is_held_blank(line) {
                line.to_string()
            } else {
                format!("{prefix}{line}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Folds every run of line breaks, with the spaces around it, into one space.
fn fold_breaks(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut pending = String::new();
    let mut folding = false;
    for c in text.chars() {
        match c {
            ' ' | '\t' | '\r' => pending.push(c),
            '\n' => {
                pending.clear();
                folding = true;
            }
            _ => {
                if folding {
                    out.push(' ');
                    folding = false;
                    pending.clear();
                }
                out.push_str(&pending);
                pending.clear();
                out.push(c);
            }
        }
    }
    if folding {
        out.push(' ');
    } else {
        out.push_str(&pending);
    }
    out
}

/// Blocks on one line.
pub(super) fn one_line(text: &str) -> String {
    fold_breaks(trim(&text.replace(BLANK_HOLD, "")))
}

fn is_held_blank(line: &str) -> bool {
    line.strip_prefix(BLANK_HOLD).is_some_and(str::is_empty)
}

/// Code with its empty lines marked. A single empty line with text on both sides needs no mark: nothing takes it.
pub(super) fn hold_blank_lines(code: &str) -> Cow<'_, str> {
    let head = &code[..code.len() - code.trim_start_matches(is_space).len()];
    let tail = &code[trim_end(code).len()..];
    let trimmed = head.starts_with('\n') || head.contains("\n\n") || tail.contains("\n\n");
    if !(trimmed || code.contains("\n\n\n")) {
        return Cow::Borrowed(code);
    }
    let mut out = String::with_capacity(code.len());
    for line in code.split_inclusive('\n') {
        if line == "\n" {
            out.push(BLANK_HOLD);
        }
        out.push_str(line);
    }
    Cow::Owned(out)
}

/// The finished text without its marks.
pub(super) fn release_holds(text: &str) -> String {
    text.replace(BLANK_HOLD, "").replace(NBSP_HOLD, " ")
}

pub(super) fn collapse_blank_lines(text: &str) -> String {
    if !text.contains("\n\n\n") {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut run = 0;
    for c in text.chars() {
        if c == '\n' {
            run += 1;
            if run > 2 {
                continue;
            }
        } else {
            run = 0;
        }
        out.push(c);
    }
    out
}
