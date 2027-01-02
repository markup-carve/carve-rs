//! Rendering a claimed code block inside a figure.
use super::{Attrs, Node, Renderer, captioned_fence, extension_options, line_options};
use crate::html::extension_loss::{FAILED, FALLBACK};

impl<'r, 'a> Renderer<'r, 'a> {
    /// C2-X-082: the renderer writes only the inside of the core figure.
    pub(super) fn captioned_extension_html(
        &mut self,
        n: &'r Node<'a>,
        depth: usize,
    ) -> Option<String> {
        captioned_fence(n)?;
        let (classes, keys) = n.attrs().map_or_else(
            || (Vec::new(), Vec::new()),
            |attrs| extension_options(attrs, true),
        );
        let kept = Attrs {
            id: None,
            classes: &classes,
            key_values: &keys,
        };
        let inner_line = self.caption_inner_line(n);
        let inner = crate::html::host_node::caption_free(self.origin().node(n), &kept, inner_line);
        match self
            .hook
            .and_then(|hook| hook.render_owned(&inner, true, depth, true))
        {
            Some(Ok(hooked)) => {
                // The figure around it reported the attributes of the fence.
                let mut html = String::new();
                self.hooked_output(n, &hooked, false, &mut html);
                Some(html)
            }
            Some(Err(())) => {
                self.extension_loss(FAILED, n);
                None
            }
            None => {
                self.extension_loss(FALLBACK, n);
                None
            }
        }
    }

    pub(super) fn captioned_fallback(&mut self, n: &'r Node<'a>, depth: usize) {
        let Node::BlockExtension(ext) = n else { return };
        let Some(core) = ext.fallback.first() else {
            return;
        };
        let (classes, keys) = n.attrs().map(|a| line_options(a, true)).unwrap_or_default();
        let kept = Attrs {
            id: None,
            classes: &classes,
            key_values: &keys,
        };
        let line = self.caption_inner_line(n);
        self.in_fallback_of(n, |r| {
            r.code_block_with(core, depth, Some(&kept), line);
        });
    }
}
