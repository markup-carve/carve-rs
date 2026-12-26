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
        self.stays_deeper_than(self.limit, rest)
    }
}

/// One step of the way from the root to an open element.
enum Step {
    /// An element the adoption agency moves together with its content.
    Special,
    /// The `form` element: special, but it can leave the stack before its content does.
    Form,
    Formatting,
    Other,
}

impl Located {
    /// Whether the innermost open element stays deeper than `limit`, whatever `rest`, the unread input, holds.
    fn stays_deeper_than(&self, limit: usize, rest: &str) -> bool {
        self.settled_depth() > limit && !self.may_drop_body(rest)
    }

    /// A `<frameset>` start tag replaces the body of a document and all that is in it, unless there is text in it.
    fn may_drop_body(&self, rest: &str) -> bool {
        const TAG: &[u8] = b"<frameset";
        self.t.context.get().is_none()
            && rest
                .as_bytes()
                .windows(TAG.len())
                .any(|w| w.eq_ignore_ascii_case(TAG))
            && !self.has_body_text()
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

    /// The depth the innermost open element is certain to keep. The adoption agency can still move a special
    /// element out of a formatting element, and drops what lies between the two from its ancestors. So below a
    /// formatting element only the special elements count for good, plus the elements since the last of them.
    fn settled_depth(&self) -> usize {
        let (mut kept, mut run, mut formatting) = (0, 0, false);
        for step in self.steps().into_iter().rev() {
            formatting |= matches!(step, Step::Formatting);
            match step {
                _ if !formatting => kept += 1,
                Step::Special => {
                    kept += 1;
                    run = 0;
                }
                Step::Form => run = 1,
                Step::Formatting | Step::Other => run += 1,
            }
        }
        kept + run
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

/// The elements whose text can stand in the head.
fn is_head_text(local: &LocalName) -> bool {
    matches!(
        local.as_ref(),
        "title" | "style" | "script" | "noscript" | "noframes"
    )
}

fn step(data: &Built) -> Step {
    match data {
        Built::Element { name, .. } if is_formatting_element(&name.local) => Step::Formatting,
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
