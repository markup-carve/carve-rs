//! Ends a parse early once its tree is certain to exceed a depth limit. html5ever walks its open elements for
//! each block start tag, so parsing deep nesting to the end costs quadratic time.

use super::{Built, DOCUMENT, LocalName, Located, is_formatting_element, local_name, ns};

impl Located {
    /// Whether the parse ends here. A stack larger than `check` is looked at, and `check` becomes where to look next.
    pub(super) fn ends_at(&self, check: &mut usize, rest: &str) -> bool {
        let open = self.t.stack.borrow().len();
        if open <= *check {
            return false;
        }
        *check = open + open / 8;
        if !self.stays_deep(rest) {
            return false;
        }
        if !self.may_drop_body(rest) {
            return true;
        }
        self.lose_body(rest);
        false
    }
}

/// One step of the way from the root to an open element.
enum Step {
    /// An element the adoption agency moves together with its content.
    Special,
    /// The `form` element: special, but it can leave the stack before its content does.
    Form,
    Formatting(LocalName),
    Other,
}

/// How many times one tag can move a special element out of a formatting element (the adoption agency).
const MOVES: usize = 8;

/// What the ancestors of the innermost open element say about its depth.
#[derive(Default)]
struct Ancestors {
    depth: usize,
    /// The elements between two special ones that the adoption agency can take away, one entry at a time.
    lost: Vec<usize>,
    /// The names of the formatting elements.
    formatting: Vec<LocalName>,
}

impl Located {
    /// Whether the innermost open element stays deeper than the limit, whatever `rest`, the unread input, holds.
    fn stays_deep(&self, rest: &str) -> bool {
        let Ancestors {
            depth,
            mut lost,
            formatting,
        } = self.ancestors();
        if depth <= self.limit {
            return false;
        }
        lost.sort_unstable_by(|a, b| b.cmp(a));
        let sure = depth - lost.iter().sum::<usize>();
        if sure > self.limit {
            return true;
        }
        let moves = MOVES * moving_tags(rest, &formatting).take(lost.len()).count();
        depth - lost.iter().take(moves).sum::<usize>() > self.limit
    }

    /// The adoption agency can still move a special element out of a formatting element, and drops what lies between
    /// the two from its ancestors. So below a formatting element only the special elements count for good, plus the
    /// elements since the last of them.
    fn ancestors(&self) -> Ancestors {
        let mut found = Ancestors::default();
        // The elements since the last special one, in front of a form and from it on.
        let (mut before_form, mut run) = (0, 0);
        for step in self.steps().into_iter().rev() {
            found.depth += 1;
            if let Step::Formatting(name) = &step
                && !found.formatting.contains(name)
            {
                found.formatting.push(name.clone());
            }
            match step {
                _ if found.formatting.is_empty() => {}
                Step::Special => {
                    found.lost.push(before_form + run);
                    (before_form, run) = (0, 0);
                }
                Step::Form => {
                    before_form += run;
                    run = 1;
                }
                Step::Formatting(_) | Step::Other => run += 1,
            }
        }
        found.lost.push(before_form);
        found
    }

    /// The innermost open element and its ancestors below the root; empty when it is not in the tree.
    fn steps(&self) -> Vec<Step> {
        let sink = &self.tb.sink;
        let nodes = sink.nodes.borrow();
        let owners = sink.template_owners.borrow();
        let root = if self.t.context.get().is_some() {
            nodes
                .get(DOCUMENT)
                .and_then(|document| document.children.first().copied())
        } else {
            Some(DOCUMENT)
        };
        let mut steps = Vec::new();
        let mut at = self.t.stack.borrow().peek();
        while at != root {
            let Some((id, node)) = at.and_then(|id| Some((id, nodes.get(id)?))) else {
                return Vec::new();
            };
            steps.push(step(&node.data));
            at = node.parent.or_else(|| owners.get(&id).copied());
        }
        steps
    }
}

/// The tags in `rest` that start the adoption agency for an element of one of the `names`. A tag name in a comment or
/// in raw text counts as well.
fn moving_tags(rest: &str, names: &[LocalName]) -> impl Iterator<Item = usize> {
    let bytes = rest.as_bytes();
    memchr::memchr_iter(b'<', bytes).filter(move |&at| {
        let tag = bytes.get(at + 1..).unwrap_or_default();
        let (tag, is_end) = tag
            .strip_prefix(b"/")
            .map_or((tag, false), |tag| (tag, true));
        names.iter().any(|name| {
            (is_end || matches!(name.as_ref(), "a" | "nobr"))
                && tag
                    .get(..name.len())
                    .is_some_and(|found| found.eq_ignore_ascii_case(name.as_bytes()))
                && tag
                    .get(name.len())
                    .is_some_and(|&next| next.is_ascii_whitespace() || matches!(next, b'/' | b'>'))
        })
    })
}

fn step(data: &Built) -> Step {
    match data {
        Built::Element { name, .. } if is_formatting_element(&name.local) => {
            Step::Formatting(name.local.clone())
        }
        Built::Element { name, .. } if name.ns != ns!(html) => Step::Other,
        Built::Element { name, .. } if name.local == local_name!("form") => Step::Form,
        Built::Element { name, .. } if !is_special(&name.local) => Step::Other,
        // The content of a template is a node of its own.
        _ => Step::Special,
    }
}

/// html5ever's `special_tag`, which it does not export.
fn is_special(local: &LocalName) -> bool {
    const SPECIAL: &[&str] = &[
        "address",
        "applet",
        "area",
        "article",
        "aside",
        "base",
        "basefont",
        "bgsound",
        "blockquote",
        "body",
        "br",
        "button",
        "caption",
        "center",
        "col",
        "colgroup",
        "dd",
        "details",
        "dir",
        "div",
        "dl",
        "dt",
        "embed",
        "fieldset",
        "figcaption",
        "figure",
        "footer",
        "form",
        "frame",
        "frameset",
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "head",
        "header",
        "hgroup",
        "hr",
        "html",
        "iframe",
        "img",
        "input",
        "isindex",
        "li",
        "link",
        "listing",
        "main",
        "marquee",
        "menu",
        "meta",
        "nav",
        "noembed",
        "noframes",
        "noscript",
        "object",
        "ol",
        "p",
        "param",
        "plaintext",
        "pre",
        "script",
        "section",
        "select",
        "source",
        "style",
        "summary",
        "table",
        "tbody",
        "td",
        "template",
        "textarea",
        "tfoot",
        "th",
        "thead",
        "title",
        "tr",
        "track",
        "ul",
        "wbr",
        "xmp",
    ];
    SPECIAL.binary_search(&local.as_ref()).is_ok()
}

#[cfg(test)]
mod tests {
    use super::is_special;
    use html5ever::LocalName;

    #[test]
    fn the_special_elements_are_found() {
        for name in ["address", "form", "h6", "html", "td", "xmp"] {
            assert!(is_special(&LocalName::from(name)), "{name}");
        }
        for name in ["span", "b", "a", "custom-x", "zzz"] {
            assert!(!is_special(&LocalName::from(name)), "{name}");
        }
    }
}
