//! Top-level document and section layout.
use super::{El, Node, Renderer, heading_id};

impl<'r, 'a> Renderer<'r, 'a> {
    pub(super) fn document(&mut self) {
        self.document_with(true);
    }

    /// `key_values` false skips the reserved carrier walk: no node holds a key-value attribute.
    pub(super) fn document_with(&mut self, key_values: bool) {
        let doc = self.doc;
        self.report_shift();
        if key_values {
            self.reserved_attributes(doc.children);
        }
        self.body(doc.children);
        let depth = self.body_depth.unwrap_or(0);
        if self.placing.is_none() && self.shown.contains(&true) {
            self.footnote_section(depth, None);
        }
    }

    /// The blocks of a document or of a body rendered like one.
    pub(super) fn body(&mut self, children: &'r [Node<'a>]) {
        let depth = self.body_depth.unwrap_or(0);
        if self.opts.sections && self.body_depth.is_none() {
            self.sectioned(children);
            return;
        }
        let mut i = 0;
        while let Some(c) = children.get(i) {
            if let Some(run) = self.template_run(children, i, depth) {
                i += run;
            } else {
                self.block(c, depth);
                i += 1;
            }
        }
    }

    /// C2-H-026 to C2-H-028: each top-level heading opens a section.
    fn sectioned(&mut self, children: &'r [Node<'a>]) {
        let mut stack: Vec<i64> = Vec::new();
        let mut i = 0;
        while let Some(c) = children.get(i) {
            if let Some(run) = self.template_run(children, i, stack.len()) {
                i += run;
                continue;
            }
            if let Node::Heading(h) = c
                && self.profile_allows(c, true)
            {
                while stack.last().is_some_and(|l| *l >= h.level) {
                    stack.pop();
                    self.line(stack.len(), "</section>");
                }
                let mut el = El {
                    id: heading_id(c).map(std::borrow::Cow::Borrowed),
                    ..El::default()
                };
                self.id_carriers(c, &mut el);
                let f = self.filter();
                self.line_with(stack.len(), |_, out| {
                    out.push_str("<section");
                    el.write_into(f, out);
                    out.push('>');
                    true
                });
                stack.push(h.level);
                self.level += 1;
                self.heading(c, stack.len(), false);
                self.level -= 1;
                i += 1;
                continue;
            }
            self.block(c, stack.len());
            i += 1;
        }
        while stack.pop().is_some() {
            self.line(stack.len(), "</section>");
        }
    }

    /// `data-carve-explicit-id` or `data-carve-generated-id` (C2-H-114).
    pub(super) fn id_carriers(&self, heading: &Node, el: &mut El<'_>) {
        let Node::Heading(h) = heading else { return };
        if !self.opts.roundtrip {
            return;
        }
        if h.attrs.is_some_and(|a| a.id.is_some()) {
            el.carriers.push(("data-carve-explicit-id", None));
        } else if h.generated_id.is_some() {
            el.carriers.push(("data-carve-generated-id", None));
        }
    }

    /// C2-H-208: the rendered element level minus N, after the id carrier.
    pub(super) fn source_level(&self, heading: &Node, el: &mut El<'_>) {
        let Node::Heading(h) = heading else { return };
        let shift = i64::from(self.opts.heading_shift);
        if self.opts.roundtrip && shift != 0 {
            el.carriers.push((
                "data-carve-source-level",
                Some((h.level - shift).to_string().into()),
            ));
        }
    }
}
