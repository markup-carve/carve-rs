//! carve#7148: the generated heading ids of a parse, which an export's resolve keeps instead of generating its own.

use crate::hash::AddrSet;
use crate::options::HeadingIds;
use std::cell::RefCell;
use std::collections::HashMap;

thread_local! {
    static PARSE_IDS: RefCell<Option<ParseIds>> = const { RefCell::new(None) };
}

/// The heading ids an export keeps, by heading address.
#[derive(Clone)]
pub(crate) struct ParseIds {
    pub kept: HashMap<usize, String>,
    /// The value under which a heading in `unreached` takes an id; `Off` gives it none.
    pub missing: HeadingIds,
    /// The headings that the parse did not reach. Any other heading outside `kept` stays without an id.
    pub unreached: AddrSet<usize>,
}

/// Runs `f` with the generated heading ids of `ids` kept.
pub(crate) fn with_parse_ids<T>(ids: Option<ParseIds>, f: impl FnOnce() -> T) -> T {
    let Some(ids) = ids else {
        return f();
    };
    let _restore = crate::scoped::replace(&PARSE_IDS, Some(ids));
    f()
}

pub(super) fn current() -> Option<ParseIds> {
    PARSE_IDS.with(|ids| ids.borrow().clone())
}
