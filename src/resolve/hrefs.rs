//! The `#id` destinations of one resolution.

use crate::Arena;
use crate::hash::AddrMap;
use std::cell::RefCell;

/// References to one id share one string: a short key can name a heading whose
/// generated id is long, so a string for each would outgrow the source.
#[derive(Default)]
pub(super) struct Hrefs<'a> {
    /// By the address and length of the id, which every reference to it borrows.
    by_id: RefCell<AddrMap<(usize, usize), &'a str>>,
}

impl<'a> Hrefs<'a> {
    pub(super) fn of(&self, id: &str, arena: &'a Arena) -> &'a str {
        self.by_id
            .borrow_mut()
            .entry((id.as_ptr().addr(), id.len()))
            .or_insert_with(|| arena.str(&format!("#{id}")))
    }
}

#[cfg(test)]
mod tests {
    use crate::ast::Node;
    use crate::options::RenderOptions;

    #[test]
    fn references_to_one_heading_share_their_destination() -> Result<(), Box<dyn std::error::Error>>
    {
        let arena = crate::Arena::new();
        let source = "{#long-id}\n= A\n\n[x][A] </#long-id> [y][A] </#long-id>\n";
        let doc = crate::parse_resolved_in(source, &RenderOptions::default(), &arena)?;
        let hrefs: Vec<&str> = crate::resolve::nodes_where(doc.children, |_| true)
            .into_iter()
            .filter_map(|n| match n {
                Node::Link(l) => l.href,
                Node::Xref(x) => x.href,
                _ => None,
            })
            .collect();
        assert_eq!(hrefs, ["#long-id"; 4]);
        assert!(
            hrefs
                .iter()
                .zip(hrefs.iter().skip(1))
                .all(|(a, b)| std::ptr::eq(*a, *b))
        );
        Ok(())
    }
}
