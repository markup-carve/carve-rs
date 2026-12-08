//! `semanticSpan`: the span keys `samp`, `var`, `cite`, `dfn` and `q` beside the
//! core three, for render and lint (carve-js#5060).

use super::{Bundle, HostFields, SemanticKeys, declaration};
use crate::api::Extension;

/// Semantic keys from inside out; `q` wraps the existing elements (C2-X-066).
pub const SEMANTIC_SPAN_KEYS: SemanticKeys = SemanticKeys::new(&[
    ("abbr", Some("title")),
    ("time", Some("datetime")),
    ("samp", None),
    ("var", None),
    ("kbd", None),
    ("cite", None),
    ("dfn", Some("title")),
    ("q", None),
]);

/// The options of [`semantic_span`]; it takes none yet.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct SemanticSpanOptions {}

/// The `carve.semanticSpan` bundle.
#[must_use]
pub fn semantic_span(_options: SemanticSpanOptions) -> Bundle {
    Bundle {
        extensions: vec![Extension {
            trusted_raw: true,
            declaration: declaration("carve.semanticSpan", &[]),
            renderers: Vec::new(),
            transform: None,
        }],
        matchers: Vec::new(),
        host: HostFields {
            semantic_keys: Some(SEMANTIC_SPAN_KEYS),
            quotes: None,
        },
    }
}
