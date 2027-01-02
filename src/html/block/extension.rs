//! Rendering a block extension and its unwrapped core fallback.
use super::{Node, Renderer, Step, ast};
use crate::html::{extension_loss::FALLBACK, wraps_fallback};

impl<'r, 'a> Renderer<'r, 'a> {
    pub(super) fn extension_block(
        &mut self,
        n: &'r Node<'a>,
        e: &'r ast::BlockExtension<'a>,
        depth: usize,
    ) {
        match self.hooked(n, true, None, depth) {
            Some(true) => return,
            Some(false) => {}
            None => self.extension_loss(FALLBACK, n),
        }
        let wrapped = wraps_fallback(n);
        if wrapped {
            let el = self.el(e.attrs, e.lang, n);
            let open = format!("<div{}>", el.write(self.filter_of(n)));
            self.line(depth, &open);
        }
        self.steps.push(Step::Fallback(self.fallback_file));
        self.enter_fallback(n);
        if wrapped {
            self.container_children("</div>", Vec::new(), e.fallback, depth);
        } else {
            self.steps.push(Step::Blocks(e.fallback, depth));
        }
    }
}
