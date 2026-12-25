//! C2-W-166: a repair may take other backslashes than the ones a test states.

/// Compares two sources without the backslashes of their escapes.
#[track_caller]
pub(super) fn assert_same_text(written: &str, expected: &str) {
    assert_eq!(bare(written), bare(expected), "{written}");
}

/// `source` without the backslash before each punctuation character. A literal backslash, written as two, stays one.
pub(super) fn bare(source: &str) -> String {
    let mut out = String::new();
    let mut chars = source.chars().peekable();
    while let Some(c) = chars.next() {
        let escaped = chars.next_if(|next| c == '\\' && next.is_ascii_punctuation());
        out.push(escaped.unwrap_or(c));
    }
    out
}
