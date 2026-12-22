//! Rendering a block extension and its unwrapped core fallback.
use super::{Node, Renderer, addr, ast};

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
            None => {
                self.losses.push("extension-fallback-rendered");
                self.extension_loss_nodes
                    .push((addr(n), e.name.to_string()));
            }
        }
        let wrapped = e.attrs.is_some_and(|attrs| !attrs.is_empty());
        if wrapped {
            let el = self.el(e.attrs, e.lang, n);
            self.line(depth, &format!("<div{}>", el.write(self.filter())));
        }
        self.in_fallback_of(n, |r| {
            if wrapped {
                r.container_children("</div>", Vec::new(), &*e.fallback, depth);
            } else if let [core @ Node::CodeBlock(_)] = &*e.fallback
                && e.source
                    .as_ref()
                    .is_some_and(|s| s.form == ast::ExtensionForm::Fence)
            {
                // The language transferred to the claim has no wrapper to carry it.
                r.block_with_language(core, depth, e.lang);
            } else {
                for child in e.fallback.iter() {
                    r.block(child, depth);
                }
            }
        });
    }
}
