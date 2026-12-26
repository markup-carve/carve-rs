//! A `<frameset>` start tag replaces the body of a document and all that is in it. So a body that is too deep is
//! refused only when none follows.

use super::{Built, LocalName, Located, local_name};
use html5ever::tokenizer::{Tag, TagKind};
use std::cell::Cell;

/// The tags of a body that is dropped or refused, which the tree builder does not need to see.
#[derive(Default)]
pub(super) struct Lost {
    on: Cell<bool>,
    /// `</body>` or `</html>` came last, at most with `<html>` tags behind it: any other tag leads back into the body.
    after_body: Cell<bool>,
}

impl Lost {
    /// Whether the tree builder can do without `tag`.
    pub(super) fn holds(&self, tag: &Tag) -> bool {
        if !self.on.get() {
            return false;
        }
        let was_after_body = self.after_body.get();
        let is_after_body = match tag.kind {
            TagKind::StartTag => was_after_body && tag.name == local_name!("html"),
            TagKind::EndTag => matches!(tag.name, local_name!("body") | local_name!("html")),
        };
        self.after_body.set(is_after_body);
        !was_after_body && !is_after_body && only_nests(&tag.name)
    }
}

/// An element that only nests: its tags leave the tokenizer and the question whether a frameset is allowed alone.
fn only_nests(name: &LocalName) -> bool {
    matches!(
        name.as_ref(),
        "a" | "abbr"
            | "address"
            | "article"
            | "aside"
            | "b"
            | "bdo"
            | "big"
            | "blockquote"
            | "center"
            | "cite"
            | "code"
            | "del"
            | "details"
            | "dfn"
            | "dialog"
            | "dir"
            | "div"
            | "dl"
            | "em"
            | "fieldset"
            | "figcaption"
            | "figure"
            | "font"
            | "footer"
            | "form"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "header"
            | "hgroup"
            | "i"
            | "ins"
            | "kbd"
            | "label"
            | "main"
            | "mark"
            | "menu"
            | "nav"
            | "nobr"
            | "ol"
            | "p"
            | "q"
            | "s"
            | "samp"
            | "search"
            | "section"
            | "small"
            | "span"
            | "strike"
            | "strong"
            | "sub"
            | "summary"
            | "sup"
            | "tt"
            | "u"
            | "ul"
            | "var"
    )
}

impl Located {
    /// Whether a `<frameset>` in `rest`, the unread input, can still replace the body. There is none in a fragment,
    /// and none once the body holds text.
    pub(super) fn may_drop_body(&self, rest: &str) -> bool {
        self.t.context.get().is_none()
            && tags(rest, "frameset").next().is_some()
            && !self.has_body_text()
    }

    /// From here on the body is dropped or refused. In HTML alone the open elements do not matter for that, so the
    /// tags that only nest are left out: html5ever walks its open elements for them. SVG, `MathML` and templates read
    /// a `<frameset>` in other ways, so with one of them all tags count. White space behind the `</html>` of a
    /// frameset opens the formatting elements of the lost body again, so all tags count there as well.
    pub(super) fn lose_body(&self, rest: &str) {
        let mut framesets = tags(rest, "frameset");
        let first = framesets.next();
        let last = framesets.next_back().or(first);
        let in_other_ways = ["svg", "math", "template"]
            .iter()
            .filter_map(|name| tags(rest, name).next())
            .any(|at| Some(at) < last)
            || tags(rest, "/html").next_back() > first;
        self.lost.on.set(!in_other_ways && self.is_open_html());
    }

    fn is_open_html(&self) -> bool {
        let sink = &self.tb.sink;
        self.t.stack.borrow().open().all(|id| {
            sink.html_local(id)
                .is_some_and(|name| name != local_name!("template"))
        })
    }

    fn has_body_text(&self) -> bool {
        let nodes = self.tb.sink.nodes.borrow();
        nodes.iter().any(|node| {
            matches!(&node.data, Built::Text(text) if text.contains(|c: char| !c.is_ascii_whitespace()))
                && !matches!(
                    node.parent.and_then(|parent| nodes.get(parent)).map(|parent| &parent.data),
                    Some(Built::Element { name, .. }) if is_head_text(&name.local)
                )
        })
    }
}

/// Where each `<name` of `source` starts, whatever follows the name.
fn tags(source: &str, name: &str) -> impl DoubleEndedIterator<Item = usize> {
    let bytes = source.as_bytes();
    memchr::memchr_iter(b'<', bytes).filter(move |&at| {
        bytes
            .get(at + 1..at + 1 + name.len())
            .is_some_and(|found| found.eq_ignore_ascii_case(name.as_bytes()))
    })
}

/// The elements whose text can stand in the head.
fn is_head_text(local: &LocalName) -> bool {
    matches!(
        local.as_ref(),
        "title" | "style" | "script" | "noscript" | "noframes"
    )
}
