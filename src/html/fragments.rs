//! Root-block HTML fragments for streaming change detection.

use super::{ExtensionHook, Renderer};
use crate::ast::{Document, Node};
use crate::options::RenderOptions;

/// Each root block's HTML with the complete document's references, notes and
/// cross-reference targets available. The fragments are for change detection;
/// the ordinary renderer still writes the complete document HTML.
pub(crate) fn render_block_fragments<'r>(
    doc: &'r Document<'_>,
    opts: &'r RenderOptions,
    hook: Option<&'r dyn ExtensionHook>,
) -> Vec<String> {
    let mut r = Renderer::new(doc, opts, &crate::STANDARD_SPELLER);
    r.hook = hook;
    let mut fragments = vec![String::new(); doc.children.len()];
    let mut index = 0;
    while let Some(child) = doc.children.get(index) {
        r.out.clear();
        r.started = false;
        let run = if opts.roundtrip && matches!(child, Node::AbbreviationDef(_)) {
            r.abbreviation_run(doc.children.get(index..).unwrap_or_default(), 0)
        } else if opts.roundtrip && matches!(child, Node::SnippetDefinition(_)) {
            r.snippet_run(doc.children.get(index..).unwrap_or_default(), 0)
        } else {
            r.block(child, 0);
            1
        };
        if let Some(fragment) = fragments.get_mut(index) {
            fragment.clone_from(&r.out);
        }
        index += run.max(1);
    }
    fragments
}

/// Prior fragments whose blocks the session proved independent and unchanged.
pub(crate) struct IndependentFragments<'a> {
    pub previous: Vec<Option<&'a str>>,
}

impl IndependentFragments<'_> {
    /// Render changed blocks in the full context and reuse the others.
    pub(crate) fn render(&self, doc: &Document<'_>, opts: &RenderOptions) -> Vec<String> {
        let mut renderer = Renderer::new(doc, opts, &crate::STANDARD_SPELLER);
        doc.children
            .iter()
            .enumerate()
            .map(|(index, child)| {
                if let Some(fragment) = self.previous.get(index).and_then(|part| *part) {
                    return fragment.to_string();
                }
                renderer.out.clear();
                renderer.started = false;
                renderer.block(child, 0);
                renderer.out.clone()
            })
            .collect()
    }
}
