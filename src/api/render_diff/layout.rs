//! Moving fragment HTML to the depth render writes it at.
//!
//! Only block lines move. Inline text lines, `<pre>` content included, stay at
//! column 0 as render writes them, so a diff never changes the code it shows.

use crate::scoped;
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::LazyLock;

thread_local! {
    /// Whether a compared tree has an authored `role=heading`, whose container can hold raw HTML only.
    static AUTHORED_ROLE: Cell<bool> = const { Cell::new(false) };
}

/// Notes for the layout of one diff whether the encoded `trees` have an authored `role=heading`.
pub(super) fn heading_roles(trees: [&str; 2]) -> scoped::RestoreCell<bool> {
    let authored = |tree: &str| tree.contains(r#"["role","heading"]"#);
    scoped::set(&AUTHORED_ROLE, trees.into_iter().any(authored))
}

/// Elements whose content lines are all block lines.
const BLOCK_PARENTS: &[&str] = &[
    "blockquote",
    "colgroup",
    "details",
    "div",
    "dl",
    "figure",
    "aside",
    "nav",
    "ol",
    "section",
    "table",
    "tbody",
    "tfoot",
    "thead",
    "tr",
    "ul",
];
/// Elements that hold inline text or blocks: their block lines are indented, their text lines are not.
const MIXED_PARENTS: &[&str] = &["caption", "dd", "dt", "figcaption", "li", "td", "th"];
const VOID_ELEMENTS: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

static TAG: LazyLock<regex::Regex> = LazyLock::new(|| {
    #[allow(clippy::expect_used)]
    regex::Regex::new(r"<(/?)([A-Za-z][\w-]*)\b[^>]*?(/?)>").expect("fixed tag regex")
});

/// Whether `tag` is the `div` of a heading below level six (C2-H-021).
fn is_low_heading(tag: &str) -> bool {
    const LEVEL: &str = " role=\"heading\" aria-level=\"";
    tag.find(LEVEL)
        .and_then(|at| tag.get(at + LEVEL.len()..))
        .and_then(|rest| rest.split_once('"'))
        .and_then(|(level, _)| level.parse::<u32>().ok())
        .is_some_and(|level| level >= 7)
}

/// For each line that a `div` tag ends, the line that holds its balanced closing tag.
fn closing_lines(lines: &[&str]) -> HashMap<Option<usize>, usize> {
    let mut open: Vec<Option<usize>> = Vec::new();
    let mut closing = HashMap::new();
    for (at, line) in lines.iter().enumerate() {
        for caps in TAG.captures_iter(line) {
            let (Some(tag), Some(slash), Some(name)) = (caps.get(0), caps.get(1), caps.get(2))
            else {
                continue;
            };
            if !name.as_str().eq_ignore_ascii_case("div") {
                continue;
            }
            if slash.as_str().is_empty() {
                open.push((tag.end() == line.len()).then_some(at));
            } else {
                closing.insert(open.pop().flatten(), at);
            }
        }
    }
    closing
}

/// Whether `line`, opened inside `parent`, is block layout rather than inline text or `<pre>` content.
fn is_block_line(line: &str, parent: Option<&str>) -> bool {
    match parent {
        None => line.trim_start().starts_with('<'),
        Some(parent) if BLOCK_PARENTS.contains(&parent) => line.trim_start().starts_with('<'),
        Some(parent) if MIXED_PARENTS.contains(&parent) => {
            let rest = line.trim_start();
            (rest.len() < line.len() && rest.starts_with('<'))
                || line
                    .strip_prefix("</")
                    .and_then(|tail| tail.strip_prefix(parent))
                    .is_some_and(|tail| tail.starts_with('>'))
        }
        Some(_) => false,
    }
}

/// The elements open at a line; the generated `<ins>` and `<del>` belong to their parent.
struct OpenElements<'h> {
    lines: Vec<&'h str>,
    names: Vec<String>,
    /// Where the `div` of a heading below level six stands (C2-H-021), which holds inline text.
    heading: Option<usize>,
    closing: Option<HashMap<Option<usize>, usize>>,
    /// The lines that start with a space, in order.
    indented: Option<Vec<usize>>,
}

impl<'h> OpenElements<'h> {
    fn new(html: &'h str) -> Self {
        Self {
            lines: html.split('\n').collect(),
            names: Vec::new(),
            heading: None,
            closing: None,
            indented: None,
        }
    }

    fn is_block_line(&self, line: &str) -> bool {
        let top = self.names.len().checked_sub(1);
        (top.is_none() || top != self.heading)
            && is_block_line(line, self.names.last().map(String::as_str))
    }

    fn follow(&mut self, at: usize) {
        let line = self.lines[at];
        for caps in TAG.captures_iter(line) {
            let name = caps
                .get(2)
                .map_or(String::new(), |m| m.as_str().to_ascii_lowercase());
            let self_closing = caps.get(3).is_some_and(|m| !m.as_str().is_empty());
            if name == "ins"
                || name == "del"
                || VOID_ELEMENTS.contains(&name.as_str())
                || self_closing
            {
                continue;
            }
            let Some(tag) = caps.get(0) else { continue };
            let ends_line = tag.end() == line.len();
            if caps.get(1).is_some_and(|m| !m.as_str().is_empty()) {
                let ends_block = ends_line && self.ends_block(at);
                self.close(&name, ends_block);
            } else {
                if self.heading.is_none()
                    && name == "div"
                    && self.opens_heading(tag.as_str(), at, ends_line)
                {
                    self.heading = Some(self.names.len());
                }
                self.names.push(name);
            }
        }
    }

    /// An authored `role` gives a block container the same name, but its content starts on the next line.
    fn opens_heading(&mut self, tag: &str, at: usize, ends_line: bool) -> bool {
        tag.contains(" role=\"heading\"")
            && (!ends_line || (is_low_heading(tag) && self.holds_text(at)))
    }

    /// Whether the `div` that ends line `at` is a heading whose first line writes nothing. The
    /// blocks of a container are indented, except raw HTML, and its closing tag stands alone at
    /// the indent of the opening one, as that of a heading at column 0 whose last line writes
    /// nothing does.
    fn holds_text(&mut self, at: usize) -> bool {
        if self
            .lines
            .get(at + 1)
            .is_none_or(|next| next.starts_with(' '))
        {
            return false;
        }
        let lines = &self.lines;
        let end = self
            .closing
            .get_or_insert_with(|| closing_lines(lines))
            .get(&Some(at))
            .copied();
        let line = self.lines[at];
        let indent = &line[..line.len() - line.trim_start_matches(' ').len()];
        end.is_none_or(|end| {
            end == at + 1
                || self.lines[end] != format!("{indent}</div>")
                || (indent.is_empty() && !AUTHORED_ROLE.get() && !self.holds_indented(at, end))
        })
    }

    /// Whether a line between `at` and `end` starts with a space, which no text line does.
    fn holds_indented(&mut self, at: usize, end: usize) -> bool {
        let lines = &self.lines;
        let indented = self.indented.get_or_insert_with(|| {
            let starts = |at: &usize| lines[*at].starts_with(' ');
            (0..lines.len()).filter(starts).collect()
        });
        let next = indented.partition_point(|line| *line <= at);
        indented.get(next).is_some_and(|line| *line < end)
    }

    /// Whether block layout can follow line `at`: text of a heading behind a raw `div` starts at
    /// column 0, where it may lead with an em space (C2-H-005); block indents are spaces.
    fn ends_block(&self, at: usize) -> bool {
        self.lines
            .get(at + 1)
            .is_none_or(|next| next.starts_with(' ') || next.starts_with("</"))
    }

    fn close(&mut self, name: &str, ends_block: bool) {
        // The heading ends its line, and raw HTML in it can leave a div of its own open.
        let at = match self.heading {
            Some(heading) if name == "div" && ends_block => Some(heading),
            _ => self.names.iter().rposition(|open| open == name),
        };
        let Some(at) = at else { return };
        if Some(at) == self.heading && !ends_block {
            return;
        }
        self.names.truncate(at);
        if self.heading.is_some_and(|heading| at <= heading) {
            self.heading = None;
        }
    }
}

/// Moves the block lines of `html` by `level` steps of two spaces; a negative level removes them.
pub(super) fn indent_html(html: &str, level: i32) -> String {
    if level == 0 {
        return html.to_string();
    }
    let pad = "  ".repeat(usize::try_from(level).unwrap_or(0));
    let strip = usize::try_from(-2 * level).unwrap_or(0);
    let mut open = OpenElements::new(html);
    let mut out = String::with_capacity(html.len() + 16);
    for at in 0..open.lines.len() {
        let line = open.lines[at];
        if at > 0 {
            out.push('\n');
        }
        let block = open.is_block_line(line);
        open.follow(at);
        if !block {
            out.push_str(line);
        } else if level > 0 {
            out.push_str(&pad);
            out.push_str(line);
        } else {
            let leading = line.len() - line.trim_start_matches(' ').len();
            out.push_str(&line[strip.min(leading)..]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::indent_html;

    #[test]
    fn code_lines_and_text_lines_stay_in_place() {
        let html = "<li>a\n  <pre><code>x\n  y\n</code></pre>\n</li>";
        assert_eq!(
            indent_html(html, 1),
            "  <li>a\n    <pre><code>x\n  y\n</code></pre>\n  </li>"
        );
        assert_eq!(indent_html(&indent_html(html, 1), -1), html);
    }

    #[test]
    fn a_heading_div_holds_text_and_a_container_with_its_role_holds_blocks() {
        let heading = "<div role=\"heading\" aria-level=\"7\">a\n\u{2003}<b>b</b></div>";
        let html = format!("<section>\n  {heading}\n</section>");
        assert_eq!(
            indent_html(&html, 1),
            format!("  <section>\n    {heading}\n  </section>")
        );
        assert_eq!(indent_html(&format!("  {heading}"), -1), heading);
        assert_eq!(
            indent_html("<div role=\"heading\">\n  <p>a</p>\n</div>", 1),
            "  <div role=\"heading\">\n    <p>a</p>\n  </div>"
        );
    }

    #[test]
    fn a_soft_break_before_markup_is_text() {
        let html = "<blockquote>\n  <p>a\n<code>b</code></p>\n</blockquote>";
        assert_eq!(
            indent_html(html, 1),
            "  <blockquote>\n    <p>a\n<code>b</code></p>\n  </blockquote>"
        );
    }
}
