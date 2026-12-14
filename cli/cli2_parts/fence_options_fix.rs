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
    let suffix_start = if source.as_bytes().get(start.wrapping_sub(1)) == Some(&b' ') {
        start - 1
    } else {
        start
    };
    let opener = source.get(line_start..suffix_start)?;
    let prior_end = line_start.saturating_sub(1);
    let prior_start = source.get(..prior_end)?.rfind('\n').map_or(0, |at| at + 1);
    let prior = source.get(prior_start..prior_end)?.trim_end_matches('\r');
    let attrs = prior.strip_prefix(prefix).filter(|line| {
        crate::block::shapes::attribute_line(&crate::block::line::Cursor::new(line, 0)).is_some()
    });
    let parts = options.attributes(attrs.unwrap_or(""));
    if parts.is_empty() {
        return Some(((suffix_start, end), String::new()));
    }
    if attrs.is_some() {
        let at = prior.rfind('}')?;
        let merged = format!("{} {}{}", &prior[..at], parts.join(" "), &prior[at..]);
        let break_text = source.get(prior_end..line_start)?;
        return Some(((prior_start, end), format!("{merged}{break_text}{opener}")));
    }
    let br = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let continuation = list_continuation(prefix).unwrap_or_else(|| prefix.to_string());
    let opener = format!("{continuation}{}", opener.get(prefix.len()..)?);
    Some((
        (line_start, end),
        format!("{prefix}{{{}}}{br}{opener}", parts.join(" ")),
    ))
}

fn list_continuation(prefix: &str) -> Option<String> {
    let trimmed = prefix.trim_end();
    let marker = trimmed.rsplit_once(' ').map_or(trimmed, |(_, end)| end);
    let bullet = marker == "-" || marker == "+" || marker == "*";
    let ordered = marker.ends_with(['.', ')'])
        && marker[..marker.len() - 1]
            .bytes()
            .all(|b| b.is_ascii_digit());
    if !bullet && !ordered {
        return None;
    }
    Some(format!(
        "{}{}",
        &prefix[..prefix.len() - marker.len() - 1],
        " ".repeat(marker.len() + 1)
    ))
}
