//! C2-W-138: a use supplies the path and its winning definition supplies the span.

use super::{Renderer, url};
use crate::{
    ast::{Node, Pos},
    source::Source,
};
use std::borrow::Cow;

pub(crate) struct DestinationLoss {
    pub image: bool,
    pub origin: DestinationOrigin,
    pub pos: Option<crate::ast::Pos>,
    pub value: String,
    pub file: Option<String>,
    pub site: Option<(usize, String)>,
    /// The tree path of `site` (C2-A-173), set once the render is done.
    pub path: Option<String>,
}

pub(crate) enum DestinationOrigin {
    Attribute,
    Direct(Option<usize>),
    Image(usize),
    Reference,
    Definition,
    Other,
}

impl DestinationOrigin {
    pub(crate) fn from_node(node: Option<&Node<'_>>) -> Self {
        match node {
            Some(Node::Link(link)) if link.ref_form.is_none() => {
                Self::Direct(Self::label_end(link.children))
            }
            Some(Node::Image(image)) if image.ref_form.is_none() => {
                // C2-I-074 keeps every closing bracket when it decodes image alt text.
                Self::Image(image.alt.unwrap_or_default().matches(']').count())
            }
            Some(Node::Link(_) | Node::Image(_)) => Self::Reference,
            _ => Self::Other,
        }
    }

    fn label_end(children: &[Node<'_>]) -> Option<usize> {
        let last = children.last()?;
        if let Some(pos) = last.pos() {
            return Some(pos.end());
        }
        // Expanded snippet text has no position. Use the site it replaced.
        crate::snippet::expand::with_side(|side| {
            let origins = side?.kept.get(children)?;
            match origins.get(children.len() - 1)? {
                crate::snippet::origin::Origin::Used { site, .. } => site.pos.map(|p| p.end()),
                _ => None,
            }
        })
        .or_else(|| children.iter().rev().find_map(Node::pos).map(Pos::end))
    }
}

impl DestinationLoss {
    pub(crate) fn is_definition(&self) -> bool {
        matches!(self.origin, DestinationOrigin::Definition)
    }

    pub(crate) fn position(&self, source: &Source<'_>) -> Option<Pos> {
        let node = self.pos?;
        let view = source.render_view();
        let raw = view.slice(node)?;
        let start = view.decoded_offset(node.start());
        let at = match self.origin {
            DestinationOrigin::Direct(label_end) => {
                // A nested image can have the same decoded URL as its enclosing link.
                let base = label_end
                    .filter(|end| (node.start()..node.end()).contains(end))
                    .map_or(start, |end| view.decoded_offset(end));
                let tail = raw.get(base.checked_sub(start)?..)?;
                let span = crate::inline::destination_span(tail, &self.value)?;
                return Some(source.pos(base + span.start, base + span.end));
            }
            DestinationOrigin::Image(brackets) => {
                return self.image_position(source, raw, start, brackets);
            }
            DestinationOrigin::Attribute => raw.rfind(&self.value),
            DestinationOrigin::Definition => {
                let (at, len) = definition_span(raw)?;
                return Some(source.pos(start + at, start + at + len));
            }
            DestinationOrigin::Reference => return None,
            DestinationOrigin::Other => raw.find(&self.value),
        }?;
        Some(source.pos(start + at, start + at + self.value.len()))
    }

    fn image_position(
        &self,
        source: &Source<'_>,
        raw: &str,
        start: usize,
        brackets: usize,
    ) -> Option<Pos> {
        let (offset, _) = raw.match_indices(']').nth(brackets)?;
        let span = crate::inline::destination_span(raw.get(offset..)?, &self.value)?;
        let base = start + offset;
        Some(source.pos(base + span.start, base + span.end))
    }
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
        let (origin, pos, file) = if let Some(def) = definition {
            (
                DestinationOrigin::Definition,
                def.pos,
                def.file.map(str::to_owned),
            )
        } else {
            let pos = node.and_then(Node::pos);
            (
                DestinationOrigin::from_node(node),
                pos.copied(),
                self.file_of(pos),
            )
        };
        let image = matches!(node, Some(Node::Image(_)));
        let field = if image { "/src" } else { "/href" };
        self.losses.push("destination-denied");
        self.destination_losses.push(DestinationLoss {
            image,
            value: if definition.is_some() {
                String::new()
            } else {
                dest.to_owned()
            },
            origin,
            pos,
            file,
            site: node.map(|n| (crate::resolve::order::addr(n), field.to_owned())),
            path: None,
        });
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
