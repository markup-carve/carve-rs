//! Moving fragment HTML to the depth render writes it at.
//!
//! Only block lines move. Inline text lines, `<pre>` content included, stay at
//! column 0 as render writes them, so a diff never changes the code it shows.

use std::sync::LazyLock;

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

/// Follows the open elements through `line`; the generated `<ins>` and `<del>` belong to their parent.
fn track_elements(line: &str, open: &mut Vec<String>) {
    for caps in TAG.captures_iter(line) {
        let name = caps
            .get(2)
            .map_or(String::new(), |m| m.as_str().to_ascii_lowercase());
        let self_closing = caps.get(3).is_some_and(|m| !m.as_str().is_empty());
        if name == "ins" || name == "del" || VOID_ELEMENTS.contains(&name.as_str()) || self_closing
        {
            continue;
        }
        if caps.get(1).is_none_or(|m| m.as_str().is_empty()) {
            open.push(name);
        } else if let Some(at) = open.iter().rposition(|tag| *tag == name) {
            open.truncate(at);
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
    let mut open: Vec<String> = Vec::new();
    let mut out = String::with_capacity(html.len() + 16);
    for (i, line) in html.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
        }
        let block = is_block_line(line, open.last().map(String::as_str));
        track_elements(line, &mut open);
        if !block {
            out.push_str(line);
        } else if level > 0 {
            out.push_str(&pad);
            out.push_str(line);
        } else {
            let leading = line.len() - line.trim_start().len();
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
    fn a_soft_break_before_markup_is_text() {
        let html = "<blockquote>\n  <p>a\n<code>b</code></p>\n</blockquote>";
        assert_eq!(
            indent_html(html, 1),
            "  <blockquote>\n    <p>a\n<code>b</code></p>\n  </blockquote>"
        );
    }
}
