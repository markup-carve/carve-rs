//! Rendering a claimed code block inside a figure.
use super::{Attrs, Node, Renderer, addr, captioned_fence, extension_options, line_options};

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
        let mut inner = serde_json::to_value(n).ok()?;
        if let Some(map) = inner.as_object_mut() {
            map.remove("attrs");
            map.remove("lang");
            map.remove("dir");
            if !kept.is_empty() {
                map.insert(
                    "attrs".into(),
                    serde_json::to_value(kept).unwrap_or_default(),
                );
            }
            if let Some(fallback) = map
                .get_mut("fallback")
                .and_then(serde_json::Value::as_array_mut)
                && let Some(code) = fallback
                    .first_mut()
                    .and_then(serde_json::Value::as_object_mut)
            {
                code.remove("caption");
            }
            if let Some(line) = self.caption_inner_line(n)
                && let Some(pos) = map
                    .get_mut("pos")
                    .and_then(serde_json::Value::as_object_mut)
            {
                pos.insert("startLine".into(), line.into());
            }
        }
        let origin = self.origin();
        let inner_line = self.caption_inner_line(n);
        let typed = || crate::html::host_node::caption_free(origin.node(n), &kept, inner_line);
        match self
            .hook
            .and_then(|hook| hook.render(&inner, Some(&typed), true, depth, true))
        {
            Some(Ok(hooked)) => Some(self.hooked_html(n, &hooked)),
            Some(Err(())) => None,
            None => {
                self.losses.push("extension-fallback-rendered");
                if let Node::BlockExtension(ext) = n {
                    self.extension_loss_nodes
                        .push((addr(n), ext.name.to_string()));
                }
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
            r.code_block_with(core, depth, Some(&kept), line, None);
        });
    }
}
