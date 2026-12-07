//! The opt-in `==x==` highlight and `^x^` superscript pairs, read only in text (carve-js `dialectHtml`).
use comrak::nodes::{Node, NodeValue};

/// One pair in a text value, as byte offsets.
struct Pair {
    start: usize,
    end: usize,
    body: (usize, usize),
    mark: bool,
}

/// The switches of the pass and the text it reads.
#[derive(Clone, Copy)]
pub(in crate::api::hub) struct Pairs {
    pub highlight: bool,
    pub superscript: bool,
}

impl Pairs {
    /// Rewrites each text node of the tree; in an image description only the body stays. A pair
    /// lies within one run of plain source text: an escape or a character reference ends it.
    pub fn rewrite<'a>(
        self,
        arena: &'a comrak::Arena<'a>,
        root: Node<'a>,
        read: &str,
        known: &std::collections::HashMap<usize, bool>,
    ) {
        let starts = super::line_starts(read);
        let texts: Vec<_> = super::super::enclosing(root, super::super::is_image)
            .filter(|(node, _)| matches!(node.data.borrow().value, NodeValue::Text(_)))
            .map(|(node, image)| (node, image.is_some()))
            .collect();
        for (node, in_image) in texts {
            let value = match &node.data.borrow().value {
                NodeValue::Text(text) => text.to_string(),
                _ => continue,
            };
            let id = std::ptr::from_ref(node) as usize;
            let runs = match known.get(&id) {
                Some(&plain) => vec![(0, value.len(), plain)],
                None => super::data_runs(&value, super::source_of(node, read, &starts))
                    .into_iter()
                    .map(|(start, end, run)| (start, end, run == super::Run::Plain))
                    .collect(),
            };
            let mut pieces: Vec<(String, bool)> = Vec::new();
            for (start, end, data) in runs {
                let part = &value[start..end];
                let read = if data {
                    self.pieces(part, in_image)
                } else {
                    vec![(part.to_string(), false)]
                };
                for piece in read {
                    match pieces.last_mut() {
                        Some((text, false)) if !piece.1 => text.push_str(&piece.0),
                        _ => pieces.push(piece),
                    }
                }
            }
            if matches!(pieces.as_slice(), [(text, false)] if *text == value) {
                continue;
            }
            for (text, html) in pieces {
                let value = if html {
                    NodeValue::HtmlInline(text)
                } else {
                    NodeValue::Text(text.into())
                };
                node.insert_before(arena.alloc(value.into()));
            }
            node.detach();
        }
    }

    /// The text as text and HTML pieces; `true` marks HTML.
    fn pieces(self, value: &str, in_image: bool) -> Vec<(String, bool)> {
        let mut out: Vec<(String, bool)> = Vec::new();
        let mut text = String::new();
        let mut from = 0;
        let mut at = 0;
        while let Some(pair) = self.next(value, at) {
            text.push_str(&value[from..pair.start]);
            let body = &value[pair.body.0..pair.body.1];
            let literal = pair.mark
                && (value[..pair.start]
                    .chars()
                    .next_back()
                    .is_some_and(char::is_alphanumeric)
                    || value[pair.end..]
                        .chars()
                        .next()
                        .is_some_and(char::is_alphanumeric));
            if literal {
                text.push('=');
                text.push_str(body);
                text.push('=');
            } else if in_image {
                text.push_str(body);
            } else {
                let tag = if pair.mark { "mark" } else { "sup" };
                if !text.is_empty() {
                    out.push((std::mem::take(&mut text), false));
                }
                out.push((format!("<{tag}>"), true));
                out.push((body.to_string(), false));
                out.push((format!("</{tag}>"), true));
            }
            from = pair.end;
            at = pair.end;
        }
        text.push_str(&value[from..]);
        if !text.is_empty() || out.is_empty() {
            out.push((text, false));
        }
        out
    }

    /// The leftmost pair at or after `from`; at one offset a highlight is tried first.
    fn next(self, value: &str, from: usize) -> Option<Pair> {
        value[from..].char_indices().find_map(|(offset, ch)| {
            let at = from + offset;
            (self.highlight && ch == '=')
                .then(|| highlight(value, at))
                .flatten()
                .or_else(|| {
                    (self.superscript && ch == '^')
                        .then(|| superscript(value, at))
                        .flatten()
                })
        })
    }
}

fn space(ch: char) -> bool {
    ch.is_whitespace() || ch == '\u{feff}'
}

/// `==(?!\s)([^=\n]+?)(?<!\s)==`
fn highlight(value: &str, at: usize) -> Option<Pair> {
    let rest = value[at..].strip_prefix("==")?;
    let first = rest.chars().next()?;
    if space(first) || first == '=' {
        return None;
    }
    let body_start = at + 2;
    let close = body_start + rest.find(['=', '\n'])?;
    let body = &value[body_start..close];
    if !value[close..].starts_with("==") || body.chars().next_back().is_none_or(space) {
        return None;
    }
    Some(Pair {
        start: at,
        end: close + 2,
        body: (body_start, close),
        mark: true,
    })
}

/// `(?<![{\[])\^(?![\s\[])([^^\n]+?)(?<![\s\[])\^(?!\})`
fn superscript(value: &str, at: usize) -> Option<Pair> {
    if value[..at].ends_with(['{', '[']) {
        return None;
    }
    let rest = &value[at + 1..];
    let first = rest.chars().next()?;
    if space(first) || first == '[' || first == '^' {
        return None;
    }
    let body_start = at + 1;
    let close = body_start + rest.find(['^', '\n'])?;
    let body = &value[body_start..close];
    if !value[close..].starts_with('^')
        || body
            .chars()
            .next_back()
            .is_none_or(|ch| space(ch) || ch == '[')
        || value[close + 1..].starts_with('}')
    {
        return None;
    }
    Some(Pair {
        start: at,
        end: close + 1,
        body: (body_start, close),
        mark: false,
    })
}

#[cfg(test)]
mod tests {
    use super::Pairs;

    fn read(value: &str) -> Vec<(String, bool)> {
        Pairs {
            highlight: true,
            superscript: true,
        }
        .pieces(value, false)
    }

    #[test]
    fn pairs_follow_the_released_patterns() {
        let mark = |s: &str| {
            vec![
                ("<mark>".to_string(), true),
                (s.to_string(), false),
                ("</mark>".to_string(), true),
            ]
        };
        assert_eq!(read("==x=="), mark("x"));
        assert_eq!(read("a ==a b==y"), vec![("a =a b=y".to_string(), false)]);
        assert_eq!(read("== x=="), vec![("== x==".to_string(), false)]);
        assert_eq!(read("x^2^").get(1), Some(&("<sup>".to_string(), true)));
        assert_eq!(read("{^2^}"), vec![("{^2^}".to_string(), false)]);
        assert_eq!(read("^[x]^"), vec![("^[x]^".to_string(), false)]);
    }
}
