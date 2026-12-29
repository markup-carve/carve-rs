//! C2-W-117: a caption paragraph has no place for attributes, and no source holds the break that ends a caption. The
//! comparison of a caption with its parse can stop in front of both.

use super::in_document_order;
use super::independent_losses::{lost_field, lost_node};
use super::lost_attribute_lines::{Block, Named};
use super::lost_captions::caption_at;
use super::node::{children, has, kind};
use super::stray_code::Written;
use crate::api::Entry;
use crate::ast::NodeKind;
use crate::view::V;

/// The reports that the caption of `block` lacks.
fn lost_in_caption(named: &Named<'_>, block: &Block<'_>, lost: &mut Vec<Entry>) {
    let Some((caption, path)) = caption_at(block.node, &block.path) else {
        return;
    };
    let blocks = children(caption);
    let is_lost = named.lost.contains(path.as_str());
    for (at, node) in blocks.iter().enumerate() {
        if kind(node) != NodeKind::Paragraph {
            continue;
        }
        let path = format!("{path}/children/{at}");
        if !is_lost && !named.lost.contains(path.as_str()) {
            let fields = ["attrs", "lang"].into_iter().filter(|field| {
                has(node, field) && !named.all.contains(format!("{path}/{field}").as_str())
            });
            lost.extend(fields.map(|field| lost_field(node, &path, field)));
        }
        if at + 1 == blocks.len() {
            lost.extend(lost_last_break(named, node, &path));
        }
    }
}

/// The report of the break that ends the last paragraph of a caption, where no break of its run has one. The report of
/// the caption stands for the breaks of a paragraph without other content.
fn lost_last_break(named: &Named<'_>, paragraph: V<'_>, path: &str) -> Option<Entry> {
    let inlines = children(paragraph);
    let is_break = |node: &V<'_>| kind(*node) == NodeKind::SoftBreak;
    let run = inlines.iter().rev().take_while(is_break).count();
    let start = inlines.len() - run;
    let path_of = |at: usize| format!("{path}/children/{at}");
    let is_named = (start..inlines.len()).any(|at| named.lost.contains(path_of(at).as_str()));
    let has_content = inlines
        .iter()
        .any(|node| !is_break(&node) && kind(node) != NodeKind::Ruby);
    let last = inlines.iter().next_back().filter(is_break)?;
    (has_content && !is_named).then(|| lost_node(last, &path_of(inlines.len() - 1)))
}

/// `written`, the write of `doc`, with a report for the fields and the last break that a caption loses without one.
pub(crate) fn with_lost_caption_ends(doc: V<'_>, (source, mut entries): Written) -> Written {
    let named = Named::of(&entries);
    let mut lost = Vec::new();
    for block in named.blocks_of(doc) {
        if !block.is_covered && !named.lost.contains(block.path.as_str()) {
            lost_in_caption(&named, &block, &mut lost);
        }
    }
    if lost.is_empty() {
        return (source, entries);
    }
    entries.extend(lost);
    (source, in_document_order(doc, entries))
}
