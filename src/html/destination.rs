//! C2-W-138: the use supplies the path, the authored destination supplies the range.

use super::{DestinationLoss, Renderer, url};
use crate::ast::{Node, Pos};
use crate::source::Source;
use std::borrow::Cow;

pub(super) enum Origin {
    Inline(String),
    Definition,
    Attribute(String),
}

impl<'a> Renderer<'_, 'a> {
    pub(super) fn destination<'d>(
        &mut self,
        dest: &'d str,
        node: Option<&Node<'a>>,
    ) -> Cow<'d, str> {
        if url::allowed(dest, &self.opts.url_policy) {
            Cow::Borrowed(dest)
        } else {
            self.record_denied(dest, node);
            Cow::Borrowed("")
        }
    }

    pub(super) fn record_denied(&mut self, dest: &str, node: Option<&Node<'a>>) {
        let definition = node.and_then(|n| {
            let key = match n {
                Node::Link(link) => link.key?,
                Node::Image(image) => image.key?,
                _ => return None,
            };
            self.link_definition(n, key)
        });
        let (origin, pos, file) = match definition {
            Some(def) => (Origin::Definition, def.pos, def.file.map(str::to_owned)),
            None => {
                let pos = node.and_then(Node::pos);
                (
                    Origin::Inline(dest.to_owned()),
                    pos.copied(),
                    self.file_of(pos),
                )
            }
        };
        let image = matches!(node, Some(Node::Image(_)));
        let field = if image { "/src" } else { "/href" };
        self.losses.push("destination-denied");
        self.destination_losses.push(DestinationLoss {
            image,
            origin,
            pos,
            file,
            site: node.map(|n| (crate::resolve::order::addr(n), field.to_owned())),
            path: None,
        });
    }
}

impl DestinationLoss {
    pub(crate) fn is_definition(&self) -> bool {
        matches!(self.origin, Origin::Definition)
    }

    pub(crate) fn position(&self, source: &Source<'_>) -> Option<Pos> {
        let node = self.pos?;
        let view = source.render_view();
        let start = view.decoded_offset(node.start());
        let raw = view.slice(node)?;
        let (at, len) = match &self.origin {
            Origin::Attribute(value) => (raw.rfind(value)?, value.len()),
            Origin::Inline(value) => (Self::inline_offset(raw, value)?, value.len()),
            Origin::Definition => definition_span(raw)?,
        };
        Some(source.pos(start + at, start + at + len))
    }

    fn inline_offset(raw: &str, value: &str) -> Option<usize> {
        if let Some(mark) = raw.rfind("](") {
            let from = mark + 2;
            let to = from + raw.get(from..)?.find(')')?;
            Some(from + raw.get(from..to)?.find(value)?)
        } else {
            raw.find(value)
        }
    }
}

/// Skip attribute lines and measure the authored spelling before unescaping.
fn definition_span(raw: &str) -> Option<(usize, usize)> {
    let mut offset = 0;
    for line in raw.split_inclusive('\n') {
        if let Some((_, after)) = crate::block::shapes::def_label(line, false) {
            let text = line
                .strip_suffix("\r\n")
                .or_else(|| line.strip_suffix('\n'))
                .unwrap_or(line);
            let rest = text.get(after..)?.trim_start_matches(' ');
            let len = rest.find([' ', '\t']).unwrap_or(rest.len());
            return Some((offset + text.len() - rest.len(), len));
        }
        offset += line.len();
    }
    None
}
