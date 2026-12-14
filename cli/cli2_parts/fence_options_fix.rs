//! The bounded C2-T-049 fixer for foreign code fence line options.
use crate::fence_line_options::LineOptions;

pub(super) fn candidate(
    source: &str,
    start: usize,
    end: usize,
) -> Option<((usize, usize), String)> {
    let options = LineOptions::parse(source.get(start..end)?)?;
    let line_start = source.get(..start)?.rfind('\n').map_or(0, |at| at + 1);
    let before = source.get(line_start..start)?;
    let prefix = opener_prefix(before)?;
    let suffix_start =
        start - usize::from(source.as_bytes().get(start.wrapping_sub(1)) == Some(&b' '));
    let opener = source.get(line_start..suffix_start)?;
    let prior_end = line_start.saturating_sub(1);
    let prior_start = source.get(..prior_end)?.rfind('\n').map_or(0, |at| at + 1);
    let prior = source.get(prior_start..prior_end)?.trim_end_matches('\r');
    let attrs = if list_continuation(prefix).is_some() {
        None
    } else {
        prior.strip_prefix(prefix).and_then(|line| {
            crate::block::shapes::attribute_line(&crate::block::line::Cursor::new(line, 0))
        })
    };
    let empty = crate::ast::owned::Attrs::default();
    let parts = options.attributes(attrs.as_ref().map_or(&empty, |block| &block.attrs));
    if parts.is_empty() {
        return Some(((suffix_start, end), String::new()));
    }
    if attrs.is_some() {
        let at = prior.rfind('}')?;
        let merged = format!("{} {}{}", &prior[..at], parts.join(" "), &prior[at..]);
        let break_text = source.get(prior_end..line_start)?;
        return Some(((prior_start, end), format!("{merged}{break_text}{opener}")));
    }
    let br = line_break(source);
    let continuation = list_continuation(prefix).unwrap_or_else(|| prefix.to_string());
    let opener = format!("{continuation}{}", opener.get(prefix.len()..)?);
    Some((
        (line_start, end),
        format!("{prefix}{{{}}}{br}{opener}", parts.join(" ")),
    ))
}

fn opener_prefix(before: &str) -> Option<&str> {
    let fence = before.find("```").or_else(|| before.find("~~~"))?;
    let prefix = before.get(..fence)?;
    let rest = before.get(fence..)?.trim_end();
    let run = rest
        .bytes()
        .take_while(|b| *b == rest.as_bytes()[0])
        .count();
    let language = rest.get(run..)?.trim_start();
    if language.is_empty()
        || !language
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_+.-".contains(&b))
    {
        return None;
    }
    Some(prefix)
}

fn line_break(source: &str) -> &'static str {
    if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    }
}

fn list_continuation(prefix: &str) -> Option<String> {
    let bytes = prefix.as_bytes();
    let mut out = String::new();
    let mut at = 0;
    let mut changed = false;
    while at < bytes.len() {
        if bytes[at] == b'>' && bytes.get(at + 1) == Some(&b' ') {
            out.push_str("> ");
            at += 2;
        } else if b"-+*".contains(&bytes[at]) && bytes.get(at + 1) == Some(&b' ') {
            out.push_str("  ");
            changed = true;
            at += 2;
        } else if bytes[at].is_ascii_digit() {
            let end = at
                + bytes[at..]
                    .iter()
                    .take_while(|b| b.is_ascii_digit())
                    .count();
            if bytes.get(end).is_some_and(|b| b".)".contains(b))
                && bytes.get(end + 1) == Some(&b' ')
            {
                out.push_str(&" ".repeat(end + 2 - at));
                changed = true;
                at = end + 2;
            } else {
                return None;
            }
        } else if bytes[at] == b' ' {
            out.push(' ');
            at += 1;
        } else {
            return None;
        }
    }
    changed.then_some(out)
}
