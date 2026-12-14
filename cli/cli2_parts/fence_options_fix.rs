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
    let suffix_start = suffix_start(source, line_start, start);
    let opener = source.get(line_start..suffix_start)?;
    let prior_end = line_start.saturating_sub(1);
    let prior_start = source.get(..prior_end)?.rfind('\n').map_or(0, |at| at + 1);
    let prior = source.get(prior_start..prior_end)?.trim_end_matches('\r');
    let attrs = prior_attributes(source, prior_start, prior, prefix);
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
    AttributeInsertion {
        source,
        line_start,
        prior_end,
        prior,
        prefix,
        opener,
        end,
        parts,
    }
    .build()
}

struct AttributeInsertion<'a> {
    source: &'a str,
    line_start: usize,
    prior_end: usize,
    prior: &'a str,
    prefix: &'a str,
    opener: &'a str,
    end: usize,
    parts: Vec<String>,
}

impl AttributeInsertion<'_> {
    fn build(self) -> Option<((usize, usize), String)> {
        let br = line_break(self.source, self.end);
        let separator = if self.prefix.is_empty() && !self.prior.is_empty() {
            self.source.get(self.prior_end..self.line_start)?
        } else {
            ""
        };
        let continuation =
            list_continuation(self.prefix).unwrap_or_else(|| self.prefix.to_string());
        let opener = format!("{continuation}{}", self.opener.get(self.prefix.len()..)?);
        Some((
            (self.line_start, self.end),
            format!(
                "{separator}{}{{{}}}{br}{opener}",
                self.prefix,
                self.parts.join(" ")
            ),
        ))
    }
}

fn opener_prefix(before: &str) -> Option<&str> {
    let fence = before.find("```").or_else(|| before.find("~~~"))?;
    let prefix = before.get(..fence)?;
    let rest = before.get(fence..)?.trim_end();
    let run = rest
        .bytes()
        .take_while(|b| *b == rest.as_bytes()[0])
        .count();
    let info = rest.get(run..)?.trim_start();
    let language_end = info.find(char::is_whitespace).unwrap_or(info.len());
    let language = info.get(..language_end)?;
    if language.is_empty()
        || !language
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_+.-".contains(&b))
        || !valid_title_and_label(info.get(language_end..)?.trim())
    {
        return None;
    }
    Some(prefix)
}

fn valid_title_and_label(mut tail: &str) -> bool {
    if let Some(title) = tail.strip_prefix('"') {
        let Some(close) = title.find('"') else {
            return false;
        };
        tail = title.get(close + 1..).unwrap_or_default().trim();
    }
    if let Some(label) = tail.strip_prefix('[') {
        let Some(close) = label.find(']') else {
            return false;
        };
        tail = label.get(close + 1..).unwrap_or_default().trim();
    }
    tail.is_empty()
}

fn suffix_start(source: &str, line_start: usize, mut start: usize) -> usize {
    while start > line_start
        && source
            .as_bytes()
            .get(start - 1)
            .is_some_and(|b| b" \t".contains(b))
    {
        start -= 1;
    }
    start
}

fn prior_attributes(
    source: &str,
    start: usize,
    prior: &str,
    prefix: &str,
) -> Option<crate::attr::AttrBlock> {
    let brace = prior.find('{')?;
    let prior_prefix = prior.get(..brace)?;
    let attached =
        prior_prefix == prefix || list_continuation(prior_prefix).as_deref() == Some(prefix);
    let before = source.get(..start)?.trim_end_matches(['\r', '\n']);
    let preceding = before.rsplit('\n').next().unwrap_or_default();
    if !attached
        || (prior_prefix == prefix
            && (list_continuation(prefix).is_some() || !preceding.trim().is_empty()))
    {
        return None;
    }
    crate::block::shapes::attribute_line(&crate::block::line::Cursor::new(prior.get(brace..)?, 0))
}

fn line_break(source: &str, end: usize) -> &'static str {
    let tail = source.get(end..).unwrap_or_default();
    if tail
        .find('\n')
        .is_some_and(|at| at > 0 && tail.as_bytes()[at - 1] == b'\r')
    {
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
        } else if let Some(end) = ordered_marker_end(bytes, at) {
            out.push_str(&" ".repeat(end - at));
            changed = true;
            at = end;
        } else if bytes[at] == b' ' {
            out.push(' ');
            at += 1;
        } else {
            return None;
        }
    }
    changed.then_some(out)
}

fn ordered_marker_end(bytes: &[u8], at: usize) -> Option<usize> {
    let first = *bytes.get(at)?;
    if !first.is_ascii_digit() && !first.is_ascii_alphabetic() {
        return None;
    }
    let run = bytes[at..]
        .iter()
        .take_while(|b| {
            if first.is_ascii_digit() {
                b.is_ascii_digit()
            } else {
                b.is_ascii_alphabetic()
            }
        })
        .count();
    let end = at + run;
    (bytes.get(end).is_some_and(|b| b".)".contains(b)) && bytes.get(end + 1) == Some(&b' '))
        .then_some(end + 2)
}
