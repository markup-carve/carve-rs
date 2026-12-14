//! The authored label of a GFM note definition.

/// The label before an unescaped closer, including authored punctuation escapes.
pub(super) fn source_note_label(text: &str) -> Option<&str> {
    spaced_note_label(text).filter(|label| !label.contains([' ', '\t']))
}

/// The same label when it can also hold spaces, which comrak refuses.
pub(super) fn spaced_note_label(text: &str) -> Option<&str> {
    let rest = text.strip_prefix("[^")?;
    let mut escaped = false;
    for (at, ch) in rest.char_indices() {
        if escaped {
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == ']' {
            let label = rest.get(..at)?;
            let after = rest.get(at + 1..)?;
            return (after.starts_with(':') && !label.is_empty()).then_some(label);
        }
    }
    None
}
