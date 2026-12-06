//! `plus-attach` and `plus-refused` (C2-W-162, C2-W-163): read from the
//! plus forms the block pass records.

use crate::block::plus::{Outcome, PlusForm};
use crate::diagnostic::Diagnostic;
use crate::source::Source;

fn forms(parsed: &Source<'_>) -> Vec<PlusForm> {
    crate::block::plus::forms(parsed)
}

/// Adds `plus-attach` and `plus-refused`, and drops `deprecated-continuation-marker`
/// on an effective plus, which only `plus-attach` reports (C2-W-163).
pub(super) fn scan(parsed: &Source<'_>, opts: &super::LintOptions, out: &mut Vec<Diagnostic>) {
    let attach = super::active("plus-attach", opts);
    let refused = super::active("plus-refused", opts);
    let deprecated = out
        .iter()
        .any(|d| d.code == "deprecated-continuation-marker");
    if !(attach || refused || deprecated) {
        return;
    }
    let forms = forms(parsed);
    if deprecated {
        out.retain(|d| {
            d.code != "deprecated-continuation-marker"
                || !d.pos.is_some_and(|p| {
                    forms.iter().any(|f| {
                        f.plus == p.start_offset as usize
                            && matches!(f.outcome, Outcome::Attached { .. })
                    })
                })
        });
    }
    for form in forms {
        let pos = Some(parsed.pos(form.plus, form.plus + 1));
        match form.outcome {
            Outcome::Attached { .. } if attach => {
                out.push(Diagnostic::nth("plus-attach", 0, &[], None, pos));
            }
            Outcome::Refused(why) if refused => {
                out.push(Diagnostic::nth(
                    "plus-refused",
                    why.message(),
                    &[],
                    None,
                    pos,
                ));
            }
            _ => {}
        }
    }
}

/// The fix of each effective plus: the offset of its `+`, the fix range and
/// the plus-free text that replaces it (C2-W-162).
#[must_use]
pub fn fixes(source: &str) -> Vec<(usize, usize, usize, String)> {
    forms(&Source::new(source))
        .into_iter()
        .filter_map(|form| match form.outcome {
            Outcome::Attached { start, end, text } => Some((form.plus, start, end, text)),
            Outcome::Refused(_) => None,
        })
        .collect()
}
