//! Rendering a block extension and its unwrapped core fallback.
use super::{Node, Renderer, ast};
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
            self.line(depth, &format!("<div{}>", el.write(self.filter())));
        }
        self.in_fallback_of(n, |r| {
            if wrapped {
                r.container_children("</div>", Vec::new(), &*e.fallback, depth);
            } else {
                for child in e.fallback.iter() {
                    r.block(child, depth);
                }
            }
        });
    }
}
