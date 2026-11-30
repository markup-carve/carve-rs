//! Input rewrites that need comrak's first reading of the input. Each puts a
//! key into the input; the second reading carries it, and [`Keys::settle`]
//! turns it back into what cmark-gfm or the 0.1 importer gave.

use comrak::nodes::{AstNode, NodeValue, Sourcepos};

mod quote_cap;

pub(super) struct Keys {
    /// A table pipe after an even backslash run (carve#7101).
    pipe: String,
    /// The escaped plus of an email in angle brackets (carve#7113).
    email: String,
}

impl Keys {
    pub(super) fn new(marker: &str) -> Self {
        Self {
            pipe: format!("{marker}pipe"),
            email: format!("{marker}mail"),
        }
    }

    /// The input to read again, or `None` when the first reading stands.
    pub(super) fn rewrite<'a>(&self, input: &str, root: &'a AstNode<'a>) -> Option<String> {
        let table = input.contains("\\\\|");
        let email = input.contains("\\+") && input.contains('<') && input.contains('@');
        let deep = quote_cap::may_reach(input);
        if !table && !email && !deep {
            return None;
        }
        let starts = line_starts(input);
        let mut edits = Vec::new();
        if deep {
            quote_cap::edits(input, &starts, root, &mut edits);
        }
        if table || email {
            node_edits(input, &starts, root, (table, email), &mut edits);
        }
        self.apply(input, edits)
    }

    fn apply(&self, input: &str, mut edits: Vec<(usize, usize, Edit)>) -> Option<String> {
        if edits.is_empty() {
            return None;
        }
        edits.sort_unstable();
        edits.dedup();
        let mut out = String::with_capacity(input.len() + edits.len() * self.pipe.len());
        let mut at = 0;
        for (start, end, edit) in edits {
            out.push_str(input.get(at..start)?);
            out.push_str(match edit {
                Edit::Pipe => &self.pipe,
                Edit::Email => &self.email,
                Edit::Drop => "",
                Edit::Insert(text) => text,
            });
            at = end;
        }
        out.push_str(input.get(at..)?);
        Some(out)
    }

    /// The second reading with every key read back.
    pub(super) fn settle<'a>(
        &self,
        arena: &'a comrak::Arena<'a>,
        input: &str,
        root: &'a AstNode<'a>,
    ) {
        let starts = line_starts(input);
        let escaped_pipe = format!("\\{}", self.pipe);
        let pipe = |text: &str| text.replace(&escaped_pipe, "|").replace(&self.pipe, "|");
        let nodes: Vec<_> = root.descendants().collect();
        for node in nodes {
            let mut data = node.data.borrow_mut();
            let email = match &mut data.value {
                NodeValue::Text(text) => {
                    *text = pipe(text).replace(&self.email, "+").into();
                    false
                }
                NodeValue::Code(code) => {
                    code.literal = pipe(&code.literal);
                    false
                }
                NodeValue::HtmlInline(html) => {
                    *html = pipe(html);
                    false
                }
                NodeValue::Link(link) | NodeValue::Image(link) => {
                    link.url = pipe(&link.url);
                    link.title = pipe(&link.title);
                    let email = link.url.contains(&self.email);
                    link.url = link.url.replace(&self.email, "+");
                    // An extended autolink already stands between literal brackets.
                    email
                        && span(&starts, data.sourcepos, input.len())
                            .is_some_and(|(at, _)| input.as_bytes().get(at) == Some(&b'<'))
                }
                _ => false,
            };
            drop(data);
            if email {
                let text = |t: &'static str| arena.alloc(NodeValue::Text(t.into()).into());
                node.insert_before(text("<"));
                node.insert_after(text(">"));
            }
        }
    }
}

fn node_edits<'a>(
    input: &str,
    starts: &[usize],
    root: &'a AstNode<'a>,
    (table, email): (bool, bool),
    edits: &mut Vec<(usize, usize, Edit)>,
) {
    for node in root.descendants() {
        let data = node.data.borrow();
        match data.value {
            NodeValue::TableRow(_) if table => pipe_edits(input, starts, data.sourcepos, edits),
            NodeValue::Text(_) if email && !in_link(node) => {
                email_edits(input, starts, data.sourcepos, edits);
            }
            _ => {}
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Edit {
    Pipe,
    Email,
    /// The backslash of an escaped `<` that opens such an email.
    Drop,
    /// Text put in front of a quote marker past the container cap (carve#7114).
    Insert(&'static str),
}

fn line_starts(input: &str) -> Vec<usize> {
    let mut starts = vec![0];
    starts.extend(
        input
            .bytes()
            .enumerate()
            .filter(|&(_, b)| b == b'\n')
            .map(|(at, _)| at + 1),
    );
    starts
}

/// The byte range of `pos`, end exclusive.
fn span(starts: &[usize], pos: Sourcepos, len: usize) -> Option<(usize, usize)> {
    let start = starts.get(pos.start.line.checked_sub(1)?)? + pos.start.column.checked_sub(1)?;
    let end = starts.get(pos.end.line.checked_sub(1)?)? + pos.end.column;
    (start < end).then_some((start, end.min(len)))
}

fn in_link<'a>(node: &'a AstNode<'a>) -> bool {
    node.ancestors().any(|n| {
        matches!(
            n.data.borrow().value,
            NodeValue::Link(_) | NodeValue::Image(_)
        )
    })
}

fn backslashes_before(bytes: &[u8], at: usize) -> usize {
    bytes
        .get(..at)
        .map_or(0, |b| b.iter().rev().take_while(|&&c| c == b'\\').count())
}

/// cmark-gfm drops one backslash before a table pipe at every run length,
/// comrak only after an odd run. A pipe after an even run becomes the key,
/// which splits no cell; a backslash and the key read back as the pipe, in
/// literal content and in escaped content alike.
fn pipe_edits(
    input: &str,
    starts: &[usize],
    pos: Sourcepos,
    edits: &mut Vec<(usize, usize, Edit)>,
) {
    let row = pos.start.line..=pos.end.line;
    let bytes = input.as_bytes();
    for line in row {
        let (Some(&start), end) = (
            starts.get(line - 1),
            starts.get(line).copied().unwrap_or(bytes.len()),
        ) else {
            continue;
        };
        for at in start..end {
            if bytes.get(at) == Some(&b'|') {
                let run = backslashes_before(bytes, at);
                if run >= 2 && run % 2 == 0 {
                    edits.push((at, at + 1, Edit::Pipe));
                }
            }
        }
    }
}

/// The 0.1 importer kept `<a\+b@c.d>` as a link inside literal angle
/// brackets. Without the escape the span is an autolink, so the plus becomes
/// a key of the address.
fn email_edits(
    input: &str,
    starts: &[usize],
    pos: Sourcepos,
    edits: &mut Vec<(usize, usize, Edit)>,
) {
    let Some((start, end)) = span(starts, pos, input.len()) else {
        return;
    };
    let Some(text) = input.get(start..end) else {
        return;
    };
    for (offset, _) in text.match_indices("\\+") {
        let at = start + offset;
        if backslashes_before(input.as_bytes(), at) % 2 != 0 {
            continue;
        }
        let open = input[..at].rfind('<');
        let close = input[at + 2..].find('>').map(|n| at + 2 + n);
        if let (Some(open), Some(close)) = (open, close)
            && escaped_email(&input[open..=close])
        {
            if backslashes_before(input.as_bytes(), open) % 2 != 0 {
                edits.push((open - 1, open, Edit::Drop));
            }
            edits.push((at, at + 2, Edit::Email));
        }
    }
}

/// `<local\+local@domain>`, the shape of the 0.1 test.
fn escaped_email(candidate: &str) -> bool {
    let local = |s: &str| {
        s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".!#$%&'*+/=?^_`{|}~-".contains(&b))
    };
    let Some(inner) = candidate
        .strip_prefix('<')
        .and_then(|s| s.strip_suffix('>'))
    else {
        return false;
    };
    let Some((before, rest)) = inner.split_once("\\+") else {
        return false;
    };
    let Some((after, domain)) = rest.split_once('@') else {
        return false;
    };
    let labels: Vec<&str> = domain.split('.').collect();
    local(before)
        && local(after)
        && labels.len() >= 2
        && labels.iter().all(|l| {
            // A CommonMark email autolink label starts and ends alphanumeric.
            let b = l.as_bytes();
            b.first().is_some_and(u8::is_ascii_alphanumeric)
                && b.last().is_some_and(u8::is_ascii_alphanumeric)
                && b.iter().all(|&c| c.is_ascii_alphanumeric() || c == b'-')
        })
}
