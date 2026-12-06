//! Shared source predicates used before block and inline structure is built.

/// Whether a trimmed line starts a line comment rather than a comment block.
#[must_use]
pub(crate) fn comment_only(line: &str) -> bool {
    line.starts_with("%%") && !line.starts_with("%%%")
}

/// The built-in kind named by a div opener.
pub(crate) fn div_kind(name: &str) -> Option<&'static str> {
    crate::tables::DIV_NAMES
        .iter()
        .find(|(candidate, _)| *candidate == name)
        .map(|(_, kind)| *kind)
}

/// Whether a word can be the language or raw format of a fence.
pub(crate) fn is_fence_word(word: &str, raw: bool) -> bool {
    let bytes = word.as_bytes();
    if word.is_empty() {
        return false;
    }
    if raw {
        return bytes.first().is_some_and(u8::is_ascii_alphabetic)
            && bytes
                .iter()
                .all(|&byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-');
    }
    bytes.first() != Some(&b'=')
        && bytes
            .iter()
            .all(|&byte| byte.is_ascii_alphanumeric() || b"_-#+./".contains(&byte))
}

/// C2-X-025: whether an extension matcher can claim this name.
pub(crate) fn is_claimable_name(form: &str, name: &str, titled: bool) -> bool {
    match form {
        "inline" | "leaf" => {
            let bytes = name.as_bytes();
            bytes
                .first()
                .is_some_and(|byte| byte.is_ascii_alphabetic() || *byte == b'_')
                && !name.ends_with(['-', '_'])
                && bytes
                    .iter()
                    .all(|&byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
        }
        "fence" => is_fence_word(name, false),
        _ => {
            !name.is_empty()
                && name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
                && div_kind(name).is_none_or(|kind| kind == "figure_group" && titled)
        }
    }
}
