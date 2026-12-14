//! Preserve recognized foreign fence line options through the Markdown HTML bridge.
use crate::fence_line_options::LineOptions;
use comrak::nodes::{NodeHtmlBlock, NodeValue};
use std::fmt::Write as _;

pub(super) fn restore(root: comrak::nodes::Node<'_>) {
    for node in root.descendants() {
        let html = {
            let data = node.data.borrow();
            let NodeValue::CodeBlock(block) = &data.value else {
                continue;
            };
            if !block.fenced {
                continue;
            }
            let Some((language, options)) = LineOptions::from_info(&block.info) else {
                continue;
            };
            let mut pre = String::from("<pre");
            if options.line_numbers {
                pre.push_str(" class=\"line-numbers\"");
            }
            if let Some(value) = &options.highlight {
                let _ = write!(pre, " data-highlight=\"{}\"", super::escape(value));
            }
            if let Some(value) = &options.start {
                let _ = write!(pre, " data-line-start=\"{}\"", super::escape(value));
            }
            format!(
                "{pre}><code class=\"language-{}\">{}</code></pre>\n",
                super::escape(language),
                super::escape(&block.literal)
            )
        };
        node.data.borrow_mut().value = NodeValue::HtmlBlock(NodeHtmlBlock::new(html));
    }
}
