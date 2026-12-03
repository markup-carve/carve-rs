//! C2-W-117, C2-W-124: a caption line holds text only, so a block written into it is lost at its node, while its one
//! paragraph may read back as the caption's (carve-js `suppressSurvivingCaptionParagraphs`).
use super::check::Chunk;
use super::node::{N, caption, children, id, s, text, trees_equal, ty};
use super::state::{Writer, lose};
use crate::hash::AddrSet;
use crate::view::V;

/// The text last written for a caption block that is no paragraph.
#[derive(Clone)]
pub struct Part<'t> {
    pub block: N<'t>,
    pub text: String,
    /// The block is the whole caption.
    pub sole: bool,
}

/// Reports each flattened block and drops the report of a paragraph that reads back.
pub(super) fn report(w: &mut Writer<'_>) {
    if w.caption_parts.is_empty() {
        return;
    }
    let parts: Vec<Part<'_>> = std::mem::take(&mut w.caption_parts).into_values().collect();
    for part in &parts {
        lose(w, part.block, None);
    }
    let lost: AddrSet<usize> =
        w.sp.losses
            .iter()
            .filter(|loss| loss.code == "structure-unspellable")
            .filter_map(|loss| loss.node)
            .collect();
    let mut surviving = AddrSet::default();
    for part in &parts {
        if !part.sole || part.text.trim().is_empty() || !lost.contains(&id(part.block)) {
            continue;
        }
        if let Some(paragraph) = sole_paragraph(part.block)
            && lost.contains(&id(paragraph))
            && reads_back(w, paragraph, &part.text)
        {
            surviving.insert(id(paragraph));
        }
    }
    if surviving.is_empty() {
        return;
    }
    w.sp.losses.retain(|loss| {
        loss.code != "structure-unspellable" || !loss.node.is_some_and(|n| surviving.contains(&n))
    });
    w.sp.lost.retain(|n| !surviving.contains(n));
}

/// The only paragraph below `block`; with two, their boundary is lost.
fn sole_paragraph(block: N<'_>) -> Option<N<'_>> {
    let mut found = None;
    let mut pending: Vec<N<'_>> = children(block).iter().collect();
    while let Some(node) = pending.pop() {
        if ty(node) != "paragraph" {
            pending.extend(children(node));
        } else if found.replace(node).is_some() {
            return None;
        }
    }
    found
}

fn reads_back(w: &Writer<'_>, paragraph: N<'_>, part: &str) -> bool {
    if w.abbreviations.is_empty()
        && w.extensions.is_empty()
        && let Some(plain) = plain_text(paragraph)
    {
        return plain == part;
    }
    let chunk = Chunk::new(format!("![](x)\n^ {}\n", part.replace('\n', "\n  ")));
    let read = children(chunk.read_written(w))
        .first()
        .and_then(caption)
        .and_then(|cap| children(cap).first());
    read.is_some_and(|read| trees_equal(paragraph, read))
}

/// The text of a paragraph of one plain word, which needs no parse.
fn plain_text(paragraph: N<'_>) -> Option<&str> {
    let only = children(paragraph).first()?;
    let plain = children(paragraph).len() == 1
        && ty(only) == "text"
        && holds_only(paragraph, "children")
        && holds_only(only, "value")
        && s(only, "value").is_some_and(|v| !v.is_empty())
        && text(only).bytes().all(|b| b.is_ascii_alphanumeric());
    plain.then(|| text(only))
}

fn holds_only(node: V<'_>, field: &str) -> bool {
    let mut only = true;
    node.each(&mut |key, _| only &= matches!(key, "type" | "pos") || key == field);
    only
}
