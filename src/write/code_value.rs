//! C2-W-016, C2-W-117: a blank line ends the block, so a code span is written without one.

use super::node::text;
use super::state::{Writer, lose};
use crate::view::V;
use std::borrow::Cow;

/// `value` with a space in place of each line feed of its blank lines. The first line stands behind the opening run and
/// the last one before the closing run, so neither is blank.
pub(crate) fn join_blank_lines(value: &str) -> Cow<'_, str> {
    if !holds_blank_line(value) {
        return Cow::Borrowed(value);
    }
    let mut joined = String::with_capacity(value.len());
    let mut lines = value.split('\n').peekable();
    joined.extend(lines.next());
    let mut behind_blank = false;
    while let Some(line) = lines.next() {
        let blank = lines.peek().is_some() && is_blank(line);
        joined.push(if behind_blank || blank { ' ' } else { '\n' });
        joined.push_str(line);
        behind_blank = blank;
    }
    Cow::Owned(joined)
}

/// The value of the code span `node` as it is written, which is reported where a blank line is joined. C2-W-124: in a line
/// block a line feed that stays loses the whole span.
pub(super) fn code_value<'v>(w: &mut Writer<'_>, node: V<'v>) -> Cow<'v, str> {
    let value = join_blank_lines(text(node));
    if matches!(value, Cow::Owned(_)) {
        let is_lost = w.sources.in_line_block && value.contains('\n');
        lose(w, node, (!is_lost).then_some("value"));
    }
    value
}

/// The value `run` of the code spans that `first` starts, written as one span. The spans behind it are reported.
pub(super) fn run_value(w: &mut Writer<'_>, first: V<'_>, run: &str) -> String {
    let value = join_blank_lines(run);
    if w.sources.in_line_block && value.contains('\n') {
        lose(w, first, None);
    } else {
        code_value(w, first);
    }
    value.into_owned()
}

/// Whether a line of `value` between its first and its last one is blank.
pub(super) fn holds_blank_line(value: &str) -> bool {
    let inner = value
        .split_once('\n')
        .and_then(|(_, rest)| rest.rsplit_once('\n'));
    inner.is_some_and(|(inner, _)| inner.split('\n').any(is_blank))
}

fn is_blank(line: &str) -> bool {
    let line = line.strip_suffix('\r').unwrap_or(line);
    line.trim_matches([' ', '\t']).is_empty()
}
