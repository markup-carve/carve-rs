//! The new text of a finding that `lint --fix` and `fix` can fix.
use super::PLUS_BULLET;
use serde_json::Value;

/// C2-W-162: the fix range of a plus is wider than its finding.
pub(super) fn plus_replacement(
    plus: &[(usize, usize, String)],
    at: usize,
) -> Option<((usize, usize), String)> {
    let (start, end, text) = plus.iter().find(|fix| fix.0 == at)?;
    Some(((*start, *end), text.clone()))
}

pub(super) fn fragment_candidate(
    source: &str,
    code: &str,
    start: usize,
    end: usize,
) -> Option<((usize, usize), String)> {
    let slice = source.get(start..end)?;
    let replacement = fix_fragment(code, slice)?;
    if replacement == slice {
        return None;
    }
    let start =
        if code == "heading-closing-hashes" && start > 0 && source.as_bytes()[start - 1] == b' ' {
            start - 1
        } else {
            start
        };
    Some(((start, end), replacement))
}

fn fix_fragment(code: &str, text: &str) -> Option<String> {
    let paired = |open: &str, close: &str, left: &str, right: &str| {
        let start = text.find(open)?;
        let end = text.rfind(close)?;
        (end >= start + open.len()).then(|| {
            format!(
                "{}{}{}{}{}",
                &text[..start],
                left,
                &text[start + open.len()..end],
                right,
                &text[end + close.len()..]
            )
        })
    };
    match code {
        "markdown-strong-double-star" => paired("**", "**", "*", "*"),
        "markdown-strikethrough-double-tilde" => paired("~~", "~~", "{~", "~}"),
        "deprecated-bare-strike" => paired("~", "~", "{~", "~}"),
        "djot-subscript-tilde" => paired("~", "~", "{,", ",}"),
        "deprecated-bare-highlight" => paired("=", "=", "{=", "=}"),
        "djot-emphasis-underscore" => paired("_", "_", "/", "/"),
        "djot-intraword-underscore" => paired("_", "_", "{/", "/}"),
        // C2-T-049 permits the edit only if its replacement parses as the
        // construct it promises. Braces inside a pair need this check.
        "djot-superscript-caret" => paired("^", "^", "{^", "^}").filter(|replacement| {
            let tree = crate::tree_json(replacement, &crate::RenderOptions::default());
            serde_json::from_str::<Value>(&tree)
                .ok()
                .is_some_and(|tree| tree["children"][0]["children"][0]["type"] == "superscript")
        }),
        "heading-closing-hashes" => Some(String::new()),
        "thematic-break-spelling" => Some("***".into()),
        PLUS_BULLET => text
            .find('+')
            .map(|at| format!("{}-{}", &text[..at], &text[at + 1..])),
        _ => None,
    }
}
