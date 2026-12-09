//! carve-rs#5597: micromark tries `^[` before a link label, so a link comrak read right after a `^` gives its
//! brackets back to the inline note.
use comrak::nodes::{Node, NodeValue};

/// Each one-line link right behind an unescaped `^` becomes its label's text between literal brackets, with the rest
/// of its source (`](url)`) as text after it.
pub(super) fn unlink<'a>(
    arena: &'a comrak::Arena<'a>,
    root: Node<'a>,
    read: &str,
    starts: &[usize],
) {
    let links: Vec<_> = root
        .descendants()
        .filter(|node| matches!(node.data.borrow().value, NodeValue::Link(_)))
        .collect();
    for link in links {
        let Some(tail) = after_caret(link, read, starts) else {
            continue;
        };
        let text = |value: &str| arena.alloc(NodeValue::Text(value.to_owned().into()).into());
        link.insert_before(text("["));
        for child in link.children().collect::<Vec<_>>() {
            child.detach();
            link.insert_before(child);
        }
        link.insert_before(text(tail));
        link.detach();
    }
}

/// The source after the label of a link that stands right behind an unescaped `^`.
fn after_caret<'t>(link: Node<'_>, read: &'t str, starts: &[usize]) -> Option<&'t str> {
    let pos = link.data.borrow().sourcepos;
    if pos.start.line != pos.end.line || pos.start.column < 2 {
        return None;
    }
    let line = *starts.get(pos.start.line.checked_sub(1)?)?;
    let start = line + pos.start.column - 1;
    let source = read.get(start..line + pos.end.column)?;
    let before = read.get(..start)?.as_bytes();
    let caret = before.last() == Some(&b'^')
        && before
            .iter()
            .rev()
            .skip(1)
            .take_while(|&&b| b == b'\\')
            .count()
            % 2
            == 0;
    if !caret || !source.starts_with('[') {
        return None;
    }
    let close = crate::api::gfm::closing_bracket(source)?;
    source.get(close..).filter(|tail| tail.starts_with("]("))
}
