//! Lists, their items and definition lists (C2-H-007, C2-H-029 to C2-H-040).

use super::walk::{Items, Step};
use super::{El, ListSpacing, Node, Renderer, TASK_STATES, ast, esc, html_type, include_text, visible};
use std::borrow::Cow;

impl<'r, 'a> Renderer<'r, 'a> {
    /// C2-H-029 to C2-H-037.
    pub(super) fn list(&mut self, n: &'r Node<'a>, depth: usize) {
        let Node::List(l) = n else { return };
        let ordered = l.marker.kind == "ordered";
        let mut el = self.el(l.attrs, l.lang, n);
        if ordered {
            if let Some(t) = l.marker.style.and_then(html_type) {
                el.structural.push(("type", Some(t.into())));
            }
            if let Some(s) = l.marker.start.filter(|s| *s != 1) {
                el.structural.push(("start", Some(s.to_string().into())));
            }
            if l.marker.delimiter == Some(")") {
                el.structural.push(("data-delim", Some(")".into())));
            }
        }
        if self.opts.roundtrip {
            if let (false, Some(c)) = (ordered, l.marker.bullet.filter(|c| *c != "-")) {
                el.carriers.push(("data-marker", Some(c.into())));
            }
            if l.spacing == ListSpacing::Tight {
                el.carriers.push(("data-carve-tight", None));
            } else if l.children.len() > 1 {
                // C2-H-138: a one-item list reads as tight (C2-B-062).
                el.carriers.push(("data-carve-loose", None));
            }
        }
        if l.children
            .iter()
            .any(|i| matches!(i, Node::ListItem(i) if i.task.is_some()))
        {
            el.base.push("task-list".into());
        }
        let tag = if ordered { "ol" } else { "ul" };
        let f = self.filter_of(n);
        self.line_with(depth, |_, out| {
            out.push('<');
            out.push_str(tag);
            el.write_into(f, out);
            out.push('>');
            true
        });
        let tight = l.spacing == ListSpacing::Tight;
        let base = self.steps.len();
        self.items(Items {
            nodes: l.children,
            depth,
            tight,
            ordered,
        });
        self.after(base, Step::Line(if ordered { "</ol>" } else { "</ul>" }, depth));
    }

    pub(super) fn items(&mut self, items: Items<'r, 'a>) {
        let Items {
            nodes,
            depth,
            tight,
            ordered,
        } = items;
        self.siblings(
            nodes,
            |r, item| r.list_item_at_depth(item, depth, tight, ordered),
            |nodes| Step::Items(Items { nodes, ..items }),
        );
    }

    fn list_item_at_depth(&mut self, item: &'r Node<'a>, depth: usize, tight: bool, ordered: bool) {
        if !self.show_item(item) {
            if let Node::ListItem(i) = item {
                let outside = !self.profile_allows(item, true);
                self.degrading += usize::from(outside);
                self.report_suppressed(i.children);
                self.degrading -= usize::from(outside);
            }
            return;
        }
        if self.profile_allows(item, true) {
            self.item(item, depth + 1, tight, ordered);
        } else {
            // Gap HTML-007: an item past the bound keeps its `<li>` and degrades its blocks.
            self.degrading += 1;
            let base = self.steps.len();
            self.item(item, depth + 1, tight, ordered);
            self.after(base, Step::Degraded);
        }
    }

    fn show_item(&self, n: &'r Node<'a>) -> bool {
        if self.profile_allows(n, true) {
            return true;
        }
        let Node::ListItem(i) = n else { return true };
        i.task.is_some() || i.children.iter().any(|c| self.shown(c))
    }

    /// C2-H-007, C2-H-032 to C2-H-035.
    fn item(&mut self, n: &'r Node<'a>, depth: usize, tight: bool, ordered: bool) {
        let Node::ListItem(i) = n else { return };
        let open: Cow<'static, str> = if i.task.is_none() && self.bare_el(i.attrs, i.lang, n) {
            Cow::Borrowed("<li>")
        } else {
            let mut el = self.el(i.attrs, i.lang, n);
            let head = self.item_task(i, ordered, &mut el);
            let mut open = String::from("<li");
            el.write_into(self.filter_of(n), &mut open);
            open.push('>');
            open.push_str(&head);
            Cow::Owned(open)
        };
        let mut shown = i.children.iter().enumerate().filter(|(_, c)| self.shown(c));
        let first = shown.next();
        let next = shown.next().map(|(_, c)| c);
        drop(shown);
        if let Some((at, first)) = first {
            let (head, tail) = i.children.split_at(at);
            self.report_suppressed(head);
            let rest = tail.get(1..).unwrap_or_default();
            self.item_visible(first, next, rest, &open, depth, tight);
        } else {
            self.report_suppressed(i.children);
            self.line_with(depth, |_, out| {
                out.push_str(&open);
                out.push_str("</li>");
                true
            });
        }
    }

    /// A first block that a profile degrades to paragraphs. Returns whether the item ends with it.
    fn item_degraded(
        &mut self,
        first: &Node<'_>,
        next: Option<&Node<'_>>,
        open: &str,
        depth: usize,
        tight: bool,
    ) -> bool {
        // Before its text, whose labels may exhaust the budget (C2-H-205).
        self.profile_loss(first, true);
        let paras = self.degraded_written(first).unwrap_or_default();
        let mut it = paras.iter();
        let head = it.next().map_or_else(String::new, |p| {
            if tight {
                p.clone()
            } else {
                format!("<p>{p}</p>")
            }
        });
        if next.is_none() && paras.len() < 2 {
            self.line(depth, &format!("{open}{head}</li>"));
            return true;
        }
        self.line(depth, &format!("{open}{head}"));
        for p in it {
            self.line(depth + 1, &format!("<p>{p}</p>"));
        }
        false
    }

    /// `next` is the second child that is shown, and `rest` all behind `first`.
    fn item_visible(
        &mut self,
        first: &'r Node<'a>,
        next: Option<&'r Node<'a>>,
        rest: &'r [Node<'a>],
        open: &str,
        depth: usize,
        tight: bool,
    ) {
        // C2-H-165 with C2-H-007: a block a profile degrades is paragraphs.
        if self.degrades(first) {
            if self.item_degraded(first, next, open, depth, tight) {
                self.report_suppressed(rest);
                return;
            }
        } else if self.item_captioned_include(first, rest, open, depth, tight) {
            return;
        } else if let Node::Include(i) = first {
            if self.item_include(i, open, depth, tight, next.is_none()) {
                self.report_suppressed(rest);
                return;
            }
        // Gap G-016: a bare block image keeps its own line (C2-H-020).
        } else if matches!(first, Node::Paragraph(p) if crate::resolve::order::caption_of(first).is_none() && !self.bare_image(p))
        {
            let last = next.is_none();
            let bare = self.lead_bare(first, next, tight);
            self.line_with(depth, |r, out| {
                out.push_str(open);
                r.paragraph_into(first, bare, out);
                if last {
                    out.push_str("</li>");
                }
                true
            });
            if last {
                self.report_suppressed(rest);
                return;
            }
        } else {
            self.line(depth, open);
            self.close_item(rest, depth);
            self.steps.push(Step::Blocks(std::slice::from_ref(first), depth + 1));
            return;
        }
        self.close_item(rest, depth);
    }

    /// As steps: the rest may hold the next list.
    fn close_item(&mut self, rest: &'r [Node<'a>], depth: usize) {
        self.steps.push(Step::Line("</li>", depth));
        self.steps.push(Step::ItemRest(rest, depth + 1));
    }

    /// The unwritten children report in source order (C2-H-205).
    pub(super) fn item_rest(&mut self, rest: &'r [Node<'a>], depth: usize) {
        self.siblings(
            rest,
            |r, child| {
                if r.shown(child) {
                    r.open_block(child, depth);
                } else {
                    r.report_suppressed(std::slice::from_ref(child));
                }
            },
            |rest| Step::ItemRest(rest, depth),
        );
    }

    fn item_captioned_include(
        &mut self,
        first: &'r Node<'a>,
        rest: &'r [Node<'a>],
        open: &str,
        depth: usize,
        tight: bool,
    ) -> bool {
        let Node::Include(include) = first else {
            return false;
        };
        if include.children.is_some() || include.caption.is_none() {
            return false;
        }
        self.item_include(include, open, depth, tight, false);
        self.close_item(rest, depth);
        true
    }

    fn item_include(
        &mut self,
        include: &'r ast::Include<'a>,
        open: &str,
        depth: usize,
        tight: bool,
        only: bool,
    ) -> bool {
        self.report_include(include);
        let body = esc::text_str(&include_text(include));
        if let Some(caption) = include.caption.as_deref() {
            self.line(depth, open);
            self.line(depth + 1, &format!("<p>{body}</p>"));
            self.degraded_caption(caption, depth + 1);
            return false;
        }
        let head = if tight && include.caption.is_none() {
            body
        } else {
            format!("<p>{body}</p>")
        };
        if only && include.caption.is_none() {
            self.line(depth, &format!("{open}{head}</li>"));
            return true;
        }
        self.line(depth, &format!("{open}{head}"));
        false
    }

    fn item_task(&self, i: &ast::ListItem, ordered: bool, el: &mut El<'_>) -> String {
        let Some(task) = &i.task else {
            return String::new();
        };
        let state = TASK_STATES.iter().find(|s| s.1.to_string() == task.mark);
        if let Some(v) = state.and_then(|s| s.2) {
            el.structural
                .push(("data-task-state", Some(v.to_string().into())));
        }
        el.base.push("task".into());
        if !ordered {
            el.style_before = Some("list-style: none".into());
        }
        self.task_box(&*i.children, state.is_some_and(|s| s.3))
    }

    /// The checkbox of a task item (C2-H-032, C2-H-174).
    fn task_box(&self, children: &[Node], checked: bool) -> String {
        let label = self.task_label(children);
        if label == "Task" {
            return if checked {
                "<input type=\"checkbox\" checked disabled aria-label=\"Task\"> "
            } else {
                "<input type=\"checkbox\" disabled aria-label=\"Task\"> "
            }
            .to_string();
        }
        let mut s = String::from("<input type=\"checkbox\"");
        if checked {
            s.push_str(" checked");
        }
        s.push_str(" disabled");
        s.push_str(" aria-label=\"");
        esc::attr(&label, &mut s);
        s.push('"');
        s.push_str("> ");
        s
    }

    /// C2-H-038 to C2-H-040.
    pub(super) fn definition_list(&mut self, n: &'r Node<'a>, depth: usize) {
        let Node::DefinitionList(d) = n else { return };
        let el = self.el(d.attrs, d.lang, n);
        let open = format!("<dl{}>", el.write(self.filter_of(n)));
        self.line(depth, &open);
        let base = self.steps.len();
        self.definitions(d.children, depth + 1);
        self.after(base, Step::Line("</dl>", depth));
    }

    pub(super) fn definitions(&mut self, nodes: &'r [Node<'a>], depth: usize) {
        self.siblings(
            nodes,
            |r, c| match c {
                Node::DefinitionTerm(t) => {
                    let f = r.filter_of(c);
                    let inner = r.leaf(t.children);
                    let el = r.el(t.attrs, t.lang, c);
                    let s = format!("<dt{}>{inner}</dt>", el.write(f));
                    r.line(depth, &s);
                }
                Node::DefinitionDescription(x) => r.description(c, x.children, depth),
                _ => {}
            },
            |rest| Step::Definitions(rest, depth),
        );
    }

    fn description(&mut self, n: &'r Node<'a>, children: &'r [Node<'a>], depth: usize) {
        let Node::DefinitionDescription(x) = n else {
            return;
        };
        let el = self.el(x.attrs, x.lang, n);
        let open = format!("<dd{}>", el.write(self.filter_of(n)));
        let vis: Vec<&'r Node<'a>> = children.iter().filter(|c| visible(c)).collect();
        match vis.as_slice() {
            [] => self.line(depth, &format!("{open}</dd>")),
            [p @ Node::Paragraph(x)]
                if crate::resolve::order::caption_of(p).is_none() && !self.bare_image(x) =>
            {
                let bare = self.bare_reads_back(x, None);
                let s = self.paragraph(p, bare).unwrap_or_default();
                self.line(depth, &format!("{open}{s}</dd>"));
            }
            [Node::Include(i)] if i.caption.is_none() => {
                self.report_include(i);
                let text = esc::text_str(&include_text(i));
                self.line(depth, &format!("{open}{text}</dd>"));
            }
            _ => {
                self.line(depth, &open);
                self.steps.push(Step::Line("</dd>", depth));
                self.steps.push(Step::Blocks(children, depth + 1));
            }
        }
    }
}
