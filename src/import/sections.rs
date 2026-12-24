//! C2-M-026: the headings of an import, and the section a render opens at one.

use super::blocks::html_integer;
use super::dom::{Dom, Id};

pub(super) fn heading_level(dom: &Dom, id: Id) -> Option<u64> {
    let tag = dom.tag(id)?;
    if let Some(d) = tag.strip_prefix('h')
        && d.len() == 1
        && let Some(n) = d.bytes().next().filter(|b| (b'1'..=b'6').contains(b))
    {
        return Some(u64::from(n - b'0'));
    }
    if tag != "div" || dom.attr(id, "role") != Some("heading") {
        return None;
    }
    html_integer(dom.attr(id, "aria-level"))
        .filter(|&l| l > 6)
        .and_then(|l| u64::try_from(l).ok())
}

/// The heading a section opens at, its level and index, so it reads back as the heading and its blocks.
pub(super) fn section_heading(dom: &Dom, id: Id) -> Option<(Id, u64, usize)> {
    let kids = dom.children(id);
    let first = dom.elements(id).first().copied()?;
    let level = heading_level(dom, first)?;
    let index = kids.iter().position(|&k| k == first)?;
    kids.get(..index)
        .unwrap_or(&[])
        .iter()
        .all(|&k| dom.is_blank(k))
        .then_some((first, level, index))
}
