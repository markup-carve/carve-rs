//! The continuation of each inline wrapper. An admitted snippet can put
//! several independently parsed inline trees on one path (C2-N-091).
use super::{Node, Renderer, ast, links};

pub(in crate::html) enum Step<'r, 'a> {
    Nodes(&'r [Node<'a>]),
    Close(&'static str),
    Literal(&'static str),
    LeaveAbbr,
    Anchor(Option<Option<usize>>),
    Carrier(usize, String),
    Label(&'r ast::Link<'a>, Option<ast::LinkRefForm>, &'r str),
    Fallback(Option<&'r str>),
}

#[derive(Default)]
pub(super) struct Work<'r, 'a> {
    pending: Vec<Step<'r, 'a>>,
    rest: &'r [Node<'a>],
}

impl<'r, 'a> Work<'r, 'a> {
    /// Suspend siblings only when a node actually has more work.
    pub(super) fn push(&mut self, step: Step<'r, 'a>) {
        if !self.rest.is_empty() {
            self.pending
                .push(Step::Nodes(std::mem::take(&mut self.rest)));
        }
        self.pending.push(step);
    }

    pub(super) fn children(&mut self, nodes: &'r [Node<'a>]) {
        if !self.rest.is_empty() {
            self.pending.push(Step::Nodes(self.rest));
        }
        self.rest = nodes;
    }
}

impl<'r, 'a> Renderer<'r, 'a> {
    pub(in crate::html) fn inlines(&mut self, nodes: &'r [Node<'a>], out: &mut String) {
        let mut work = Work {
            rest: nodes,
            pending: std::mem::take(&mut self.inline_steps),
        };
        loop {
            while let Some((node, rest)) = work.rest.split_first() {
                work.rest = rest;
                self.inline(node, out, &mut work);
            }
            match work.pending.pop() {
                None => break,
                Some(Step::Nodes(rest)) => work.rest = rest,
                Some(Step::Close(tag)) => {
                    out.push_str("</");
                    out.push_str(tag);
                    out.push('>');
                }
                Some(Step::Literal(html)) => out.push_str(html),
                Some(Step::LeaveAbbr) => self.in_abbr -= 1,
                Some(Step::Fallback(file)) => self.fallback_file = file,
                Some(Step::Anchor(outer)) => {
                    self.snippets = outer;
                    self.in_link -= 1;
                    out.push_str("</a>");
                    if self.in_link == 0 {
                        out.push_str(&std::mem::take(&mut self.pending));
                    }
                }
                Some(Step::Carrier(start, tail)) => {
                    if !out.get(start..).is_some_and(|s| s.starts_with("<a ")) {
                        out.insert_str(start, &format!("<span{tail}>"));
                        out.push_str("</span>");
                    }
                }
                Some(Step::Label(link, form, key)) => {
                    out.push(']');
                    links::push_label(out, form, key);
                    out.push_str(&links::attr_text(link.attrs, link.lang));
                }
            }
        }
        self.inline_steps = work.pending;
    }
}
