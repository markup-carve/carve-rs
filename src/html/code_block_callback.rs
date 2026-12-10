//! The typed node given to the host code-block callback.

use crate::ast::{Attrs, CodeBlock};
use crate::options::CodeBlockRenderer;

pub(super) fn render(
    host: &CodeBlockRenderer,
    node: &CodeBlock<'_>,
    origin: &super::NodeOrigin<'_, '_>,
    captioned: bool,
    kept: Option<&Attrs<'_>>,
    default_html: &str,
) -> Option<String> {
    if !captioned {
        return host.call(&origin.code_block(node), default_html);
    }
    // C2-H-206: the callback sees the code block inside the figure. Its
    // caption and figure attributes stay outside the callback's node.
    let mut inner = origin.code_block(node);
    inner.caption = None;
    inner.attrs = kept.map(|attrs| Box::new(attrs.owned()));
    inner.lang = None;
    inner.dir = None;
    host.call(&inner, default_html)
}

