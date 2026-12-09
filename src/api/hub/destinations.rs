//! Link destinations and autolinks as the source spelled them.

use super::{angles, escape, markdown_options};

/// The authored link and image destinations, held apart from comrak, whose
/// HTML writer percent-encodes every URL. The importer keeps a destination as
/// written and encodes only what Carve cannot spell there (carve#7043, the 0.1
/// `encode_markdown_destination`).
pub(super) struct Destinations {
    key: String,
    values: Vec<String>,
}

#[derive(Clone, Copy)]
pub(super) enum Autolink {
    Angle,
    Literal,
}

impl Destinations {
    pub(super) fn new(marker: &str) -> Self {
        Self {
            key: format!("{marker}dest"),
            values: Vec::new(),
        }
    }

    /// Holds every link and image destination that the HTML writes.
    pub(super) fn held<'a>(mut self, root: &'a comrak::nodes::AstNode<'a>, read: &str) -> Self {
        let starts: Vec<usize> = std::iter::once(0)
            .chain(read.match_indices('\n').map(|(at, _)| at + 1))
            .collect();
        let at = |line: usize, column: usize| {
            starts
                .get(line.checked_sub(1)?)?
                .checked_add(column.checked_sub(1)?)
        };
        for super::super::gfm::Outer { node, in_cell, .. } in super::super::gfm::outer_media(root) {
            let pos = node.data.borrow().sourcepos;
            let start = at(pos.start.line, pos.start.column);
            let end = at(pos.end.line, pos.end.column);
            let opener = start.and_then(|s| read.as_bytes().get(s));
            let autolink = match opener {
                Some(b'[' | b'!') => None,
                Some(b'<') => Some(Autolink::Angle),
                _ => Some(Autolink::Literal),
            };
            if autolink.is_none()
                && let Some((s, e)) = start.zip(end)
            {
                Self::untrim(node, read, s, e);
            }
            self.hold(node, autolink, in_cell);
        }
        self
    }

    fn untrim<'a>(node: &'a comrak::nodes::AstNode<'a>, read: &str, start: usize, end: usize) {
        use comrak::nodes::NodeValue;
        if !read.get(start..=end).is_some_and(|r| r.contains('<')) {
            return;
        }
        let mut data = node.data.borrow_mut();
        if let NodeValue::Link(link) | NodeValue::Image(link) = &mut data.value
            && let Some(url) = angles::untrimmed(read, start, end, &link.url)
        {
            link.url = url;
        }
    }

    /// Swaps the node's URL for a key that comrak writes unchanged.
    fn hold<'a>(
        &mut self,
        node: &'a comrak::nodes::AstNode<'a>,
        autolink: Option<Autolink>,
        in_table: bool,
    ) {
        use comrak::nodes::NodeValue;
        let mut data = node.data.borrow_mut();
        let (NodeValue::Link(link) | NodeValue::Image(link)) = &mut data.value else {
            return;
        };
        let value = match autolink {
            Some(Autolink::Literal) => literal_autolink_destination(&link.url, in_table),
            Some(Autolink::Angle) => angle_autolink_destination(&link.url, in_table),
            None => authored_destination(&link.url, in_table),
        };
        link.url = format!("{}{}z", self.key, self.values.len());
        let escaped = if value.contains(['&', '<', '>', '"']) {
            escape(&value)
        } else {
            value
        };
        self.values.push(escaped);
    }

    /// The HTML with each key back to its destination.
    pub(super) fn restore(&self, html: &str) -> String {
        if self.values.is_empty() {
            return html.to_string();
        }
        let mut out = String::with_capacity(html.len());
        let mut at = 0;
        for (pos, _) in html.match_indices(self.key.as_str()) {
            let tail = html.get(pos + self.key.len()..).unwrap_or_default();
            let digits = tail.bytes().take_while(u8::is_ascii_digit).count();
            let value = tail
                .get(..digits)
                .and_then(|d| d.parse::<usize>().ok())
                .filter(|_| tail.as_bytes().get(digits) == Some(&b'z'))
                .and_then(|n| self.values.get(n));
            if let (Some(value), Some(before)) = (value, html.get(at..pos)) {
                out.push_str(before);
                out.push_str(value);
                at = pos + self.key.len() + digits + 1;
            }
        }
        out.push_str(html.get(at..).unwrap_or_default());
        out
    }
}

/// A literal autolink's URL as carve-js writes it: a bracket after an even run
/// of backslashes is encoded too.
pub(super) fn literal_autolink_destination(url: &str, in_table: bool) -> String {
    let mut out = String::with_capacity(url.len());
    let mut slashes = 0;
    for ch in url.chars() {
        match ch {
            '[' if slashes % 2 == 0 => out.push_str("%5B"),
            ']' if slashes % 2 == 0 => out.push_str("%5D"),
            c => push_autolink_char(&mut out, c, in_table),
        }
        slashes = if ch == '\\' { slashes + 1 } else { 0 };
    }
    out
}

/// An angle autolink keeps its authored brackets (carve#7476).
pub(super) fn angle_autolink_destination(url: &str, in_table: bool) -> String {
    let mut out = String::with_capacity(url.len());
    for ch in url.chars() {
        push_autolink_char(&mut out, ch, in_table);
    }
    out
}

/// 0.1 encoded every space, a non-ASCII one included (carve-js#5844).
pub(super) fn push_autolink_char(out: &mut String, ch: char, in_table: bool) {
    if ch.is_control() || ch.is_whitespace() || (in_table && ch == '|') {
        percent_encode(out, ch);
    } else {
        out.push(ch);
    }
}

pub(super) fn percent_encode(out: &mut String, ch: char) {
    use std::fmt::Write as _;
    let mut buffer = [0; 4];
    for byte in ch.encode_utf8(&mut buffer).bytes() {
        let _ = write!(out, "%{byte:02X}");
    }
}

/// Spaces, tabs and control characters have no spelling in a destination; a
/// pipe in a table cell stays encoded as before.
pub(in crate::api) fn authored_destination(url: &str, in_table: bool) -> String {
    let mut out = String::with_capacity(url.len());
    for ch in url.chars() {
        if ch == ' ' || ch.is_control() || (in_table && ch == '|') {
            percent_encode(&mut out, ch);
        } else {
            out.push(ch);
        }
    }
    out
}

pub(super) fn markdown_body_options(input: &str, gfm: bool) -> comrak::Options<'static> {
    let mut options = markdown_options(input, gfm);
    let start = input.strip_prefix('\u{feff}').unwrap_or(input);
    // A rejected leading fence remains Markdown, including its first
    // thematic break. Comrak must not claim it as frontmatter.
    if start.starts_with("---") || start.starts_with("+++") {
        options.extension.front_matter_delimiter = None;
    }
    options
}

/// The directory link audit must parse the same body the hub imports. It uses
/// Comrak's frontmatter option for accepted mappings and reads rejected fence
/// candidates as Markdown, preserving their authored link destinations.
#[cfg(carve_internal)]
pub(in crate::api) fn directory_markdown_options(input: &str) -> comrak::Options<'static> {
    let start = input.strip_prefix('\u{feff}').unwrap_or(input);
    if (start.starts_with("---") || start.starts_with("+++"))
        && super::split_frontmatter(input).is_none()
    {
        markdown_body_options(input, true)
    } else {
        markdown_options(input, true)
    }
}

/// `CommonMark` takes an unescaped parenthesis into a bare destination only as part of a balanced pair.
pub(in crate::api) fn balanced_parentheses(href: &str) -> bool {
    let mut depth = 0usize;
    let mut escaped = false;
    for b in href.bytes() {
        match b {
            _ if escaped => escaped = false,
            b'\\' => escaped = true,
            b'(' => depth += 1,
            b')' => match depth.checked_sub(1) {
                Some(open) => depth = open,
                None => return false,
            },
            _ => {}
        }
    }
    depth == 0
}
