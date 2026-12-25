//! The key of what a check remembers of the last inline list it read.

use super::super::node::{N, id};

/// The address, length and first node of a list. A list is gathered for one question and dropped, so the next one can
/// take its address, and it can start with the same node.
pub(in crate::write) type ListKey = (usize, usize, usize);

pub(in crate::write) fn list_key(es: &[N<'_>]) -> ListKey {
    (
        es.as_ptr() as usize,
        es.len(),
        es.first().map_or(0, |n| id(*n)),
    )
}

#[cfg(test)]
mod tests {
    use super::super::Check;
    use crate::view::V;
    use serde_json::json;

    #[test]
    fn a_shorter_list_at_the_same_address_is_another_list() {
        let [a, bracket] = ["a", "]"].map(|value| json!({"type": "text", "value": value}));
        let mut list = vec![V::Json(&a), V::Json(&bracket)];
        let mut check = Check::default();
        assert!(check.bracket_behind(&list, 0));
        list.truncate(1);
        assert!(!check.bracket_behind(&list, 0));
    }
}
