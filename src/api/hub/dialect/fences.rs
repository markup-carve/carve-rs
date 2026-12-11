//! `fencedDivs`: a `:::` line opens or closes a div as Carve reads it (C2-B-108, C2-B-119, C2-B-125).
//! Each fence line is read as a level-6 heading sentinel, so that, like a micromark flow construct,
//! it interrupts a paragraph and is never a lazy line; the sentinels then pair into the HTML the
//! Carve renderer writes for the opener.
use comrak::nodes::{Node, NodeHtmlBlock, NodeValue};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

const HEADING: &str = "###### ";

/// The fence lines of an input, masked as sentinels.
pub(in crate::api::hub) struct Fences {
    marker: String,
    lines: Vec<String>,
    divs: HashMap<String, Option<(String, String)>>,
}

impl Fences {
    /// The input with each fence line outside code and HTML blocks replaced by a sentinel.
    pub fn mask(
        input: &str,
        options: &comrak::Options<'_>,
        marker: &str,
    ) -> Option<(String, Self)> {
        if !input.contains(":::") {
            return None;
        }
        let arena = comrak::Arena::new();
        let root = comrak::parse_document(&arena, input, options);
        let mut literal = HashSet::new();
        for node in root.descendants() {
            let data = node.data.borrow();
            if matches!(
                data.value,
                NodeValue::CodeBlock(_) | NodeValue::HtmlBlock(_)
            ) {
                literal.extend(data.sourcepos.start.line..=data.sourcepos.end.line);
            }
        }
        let marker = format!("{marker}fence");
        let mut lines = Vec::new();
        let mut out = String::with_capacity(input.len());
        for (index, line) in input.split_inclusive('\n').enumerate() {
            let body = line.trim_end_matches('\n');
            match fence_at(body).filter(|_| !literal.contains(&(index + 1))) {
                Some(at) => {
                    let (prefix, fence) = body.split_at(at);
                    let ending = line.get(body.len()..).unwrap_or_default();
                    let _ = write!(out, "{prefix}{HEADING}{marker}{}{ending}", lines.len());
                    lines.push(fence.to_string());
                }
                None => out.push_str(line),
            }
        }
        (!lines.is_empty()).then(|| {
            let fences = Self {
                marker,
                lines,
                divs: HashMap::new(),
            };
            (out, fences)
        })
    }

    fn sentinel(&self, node: Node<'_>) -> Option<usize> {
        if !matches!(&node.data.borrow().value, NodeValue::Heading(h) if h.level == 6) {
            return None;
        }
        let child = node.first_child().filter(|c| c.next_sibling().is_none())?;
        let NodeValue::Text(text) = &child.data.borrow().value else {
            return None;
        };
        text.strip_prefix(&self.marker)?.parse().ok()
    }

    /// Pairs the sentinels of every container and puts each fence line that read as text back.
    pub fn group<'a>(&mut self, arena: &'a comrak::Arena<'a>, root: Node<'a>) {
        let parents: Vec<_> = root
            .descendants()
            .filter(|node| node.children().any(|child| self.sentinel(child).is_some()))
            .collect();
        for parent in parents {
            self.group_children(arena, parent);
        }
        for node in root.descendants() {
            if let NodeValue::Text(text) = &mut node.data.borrow_mut().value
                && text.contains(&self.marker)
            {
                *text = self.unmask(text).into();
            }
        }
    }

    /// A text that holds sentinels that read as text, with each fence line put back.
    fn unmask(&self, text: &str) -> String {
        let sentinel = format!("{HEADING}{}", self.marker);
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(at) = rest.find(&sentinel) {
            let after = rest.get(at + sentinel.len()..).unwrap_or_default();
            let digits = after.bytes().take_while(u8::is_ascii_digit).count();
            let line = after
                .get(..digits)
                .and_then(|n| n.parse::<usize>().ok())
                .and_then(|n| self.lines.get(n));
            out.push_str(rest.get(..at).unwrap_or_default());
            match line {
                Some(line) => out.push_str(line),
                None => out.push_str(&sentinel),
            }
            rest = after
                .get(if line.is_some() { digits } else { 0 }..)
                .unwrap_or_default();
        }
        out.push_str(rest);
        out
    }

    fn group_children<'a>(&mut self, arena: &'a comrak::Arena<'a>, parent: Node<'a>) {
        let mut stack: Vec<(usize, String, Node<'a>)> = Vec::new();
        for child in parent.children().collect::<Vec<_>>() {
            let Some(index) = self.sentinel(child) else {
                continue;
            };
            let Some(line) = self.lines.get(index).cloned() else {
                continue;
            };
            let size = run_length(&line);
            let bare = line.get(size..).unwrap_or_default().trim().is_empty();
            let closes = bare
                .then(|| stack.iter().rposition(|(open, _, _)| *open <= size))
                .flatten();
            if let Some(closes) = closes {
                for (_, open_line, opener) in stack.drain(closes..).rev() {
                    self.close(arena, &open_line, opener, Some(child));
                }
                child.detach();
            } else if self.div(&line).is_some() {
                stack.push((size, line, child));
            } else {
                text_paragraph(arena, child, &line);
            }
        }
        while let Some((_, line, opener)) = stack.pop() {
            self.close(arena, &line, opener, None);
        }
    }

    fn close<'a>(
        &mut self,
        arena: &'a comrak::Arena<'a>,
        line: &str,
        opener: Node<'a>,
        closer: Option<Node<'a>>,
    ) {
        let Some((head, tail)) = self.div(line) else {
            text_paragraph(arena, opener, line);
            return;
        };
        let block = |html: String| {
            let node = arena.alloc(NodeValue::HtmlBlock(NodeHtmlBlock::new(html)).into());
            node.data.borrow_mut().sourcepos = opener.data.borrow().sourcepos;
            node
        };
        let tail = block(tail);
        match closer {
            Some(closer) => closer.insert_before(tail),
            None => opener.parent().map_or((), |parent| parent.append(tail)),
        }
        opener.insert_before(block(head));
        opener.detach();
    }

    /// The HTML the Carve renderer writes before and after the body of a div this line opens.
    fn div(&mut self, line: &str) -> Option<(String, String)> {
        if let Some(found) = self.divs.get(line) {
            return found.clone();
        }
        let mark = format!("{}body", self.marker);
        let colons = ":".repeat(run_length(line));
        let options = crate::api::RenderOptions {
            roundtrip: true,
            ..crate::api::RenderOptions::default()
        };
        let html = crate::api::render(format!("{line}\n{mark}\n{colons}\n").as_str(), &options)
            .ok()
            .and_then(|html| {
                let body = format!("<p>{mark}</p>");
                let (head, tail) = html.split_once(&body)?;
                (head.starts_with('<') && !tail.contains(&mark))
                    .then(|| (format!("{}\n", head.trim()), format!("{}\n", tail.trim())))
            });
        self.divs.insert(line.to_string(), html.clone());
        html
    }
}

fn run_length(line: &str) -> usize {
    line.bytes().take_while(|&b| b == b':').count()
}

/// Where the fence of a line starts after its container markers: three or more colons, then a
/// space, a tab or the line end.
fn fence_at(line: &str) -> Option<usize> {
    let bytes = line.as_bytes();
    let mut at = 0;
    loop {
        while matches!(bytes.get(at), Some(b' ' | b'\t')) {
            at += 1;
        }
        let rest = bytes.get(at..).unwrap_or_default();
        let marker = match rest {
            [b'>', ..] | [b'-' | b'*' | b'+', b' ' | b'\t', ..] => 1,
            _ => {
                let digits = rest.iter().take_while(|b| b.is_ascii_digit()).count();
                let ordered = (1..=9).contains(&digits)
                    && matches!(rest.get(digits), Some(b'.' | b')'))
                    && matches!(rest.get(digits + 1), Some(b' ' | b'\t'));
                if ordered { digits + 1 } else { 0 }
            }
        };
        if marker == 0 {
            break;
        }
        at += marker;
    }
    let size = run_length(&line[at..]);
    (size >= 3 && matches!(bytes.get(at + size), None | Some(b' ' | b'\t'))).then_some(at)
}

/// A paragraph holding `line` as text, in place of `node`.
fn text_paragraph<'a>(arena: &'a comrak::Arena<'a>, node: Node<'a>, line: &str) {
    let paragraph = arena.alloc(NodeValue::Paragraph.into());
    paragraph.append(arena.alloc(NodeValue::Text(line.to_string().into()).into()));
    node.insert_before(paragraph);
    node.detach();
}

#[cfg(test)]
mod tests {
    use super::fence_at;

    #[test]
    fn fence_lines_after_container_markers() {
        assert_eq!(fence_at("::: note"), Some(0));
        assert_eq!(fence_at("   :::"), Some(3));
        assert_eq!(fence_at("- ::: note"), Some(2));
        assert_eq!(fence_at("> 1. :::"), Some(5));
        assert_eq!(fence_at("::"), None);
        assert_eq!(fence_at(":::x"), None);
    }
}
