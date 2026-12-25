//! Which keys of a reference a label can spell, shared by the importer and the writer.

/// Whether one of `brackets` has no backslash before it; a backslash stays in the key (C2-I-079).
pub(crate) fn holds_bracket(key: &str, brackets: &[char]) -> bool {
    let mut chars = key.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            chars.next();
        } else if brackets.contains(&c) {
            return true;
        }
    }
    false
}

/// C2-I-077: `%%` after a space starts a comment, also in a label.
pub(crate) fn holds_comment(key: &str) -> bool {
    key.contains(" %%") || key.contains("\u{a0}%%")
}

/// C2-I-076: an unescaped `]` ends the label of a full reference.
pub(crate) fn unspellable_key(key: &str) -> bool {
    holds_bracket(key, &[']']) || holds_comment(key)
}
