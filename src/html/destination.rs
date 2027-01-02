//! C2-W-138: a use supplies the path and its winning definition supplies the span.

use super::{Renderer, url};
use crate::{
    ast::{Node, Pos},
    source::Source,
};
use std::{borrow::Cow, fmt};

pub(crate) enum DestinationField {
    WholeNode,
    /// A value in the output of the renderer of an extension node.
    Output,
    Href,
    Src,
    Attribute(usize),
}

impl fmt::Display for DestinationField {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WholeNode | Self::Output => Ok(()),
            Self::Href => out.write_str("/href"),
            Self::Src => out.write_str("/src"),
            Self::Attribute(index) => write!(out, "/attrs/keyValues/{index}/1"),
        }
    }
}

pub(crate) struct DestinationLoss {
    pub image: bool,
    pub origin: DestinationOrigin,
    pub pos: Option<crate::ast::Pos>,
    pub file: Option<String>,
    pub site: Option<(usize, DestinationField)>,
    /// The tree path of `site` (C2-A-173), set once the render is done.
    pub path: Option<String>,
}

pub(crate) enum DestinationOrigin {
    Attribute(String),
    Direct {
        label_end: Option<usize>,
        value: String,
    },
    Image {
        brackets: usize,
        value: String,
    },
    Reference,
    Definition,
    /// The attribute of the definition with this key.
    DefinitionAttribute(String),
    Generated,
    Other(String),
}

impl DestinationOrigin {
    fn from_node(node: &Node<'_>, value: &str) -> Self {
        match node {
            Node::Link(link) if link.ref_form.is_none() => Self::Direct {
                label_end: Self::label_end(link.children),
                value: value.to_owned(),
            },
            Node::Image(image) if image.ref_form.is_none() => {
                // C2-I-074 keeps every closing bracket when it decodes image alt text.
                Self::Image {
                    brackets: image.alt.unwrap_or_default().matches(']').count(),
                    value: value.to_owned(),
                }
            }
            Node::Link(_) | Node::Image(_) => Self::Reference,
            Node::Mention(_) | Node::Tag(_) => Self::Generated,
            _ => Self::Other(value.to_owned()),
        }
    }

    pub(crate) fn relocate(&mut self, node: &Node<'_>) {
        if let Self::Direct { value, .. } = self {
            *self = Self::from_node(node, value);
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
    pub(crate) fn whole_node(&self) -> bool {
        matches!(self.origin, DestinationOrigin::Generated)
    }

    /// Whether a renderer returned the value, so that the loss has the place of its extension node.
    pub(crate) fn of_output(&self) -> bool {
        matches!(self.site, Some((_, DestinationField::Output)))
    }

    pub(crate) fn is_definition(&self) -> bool {
        matches!(
            self.origin,
            DestinationOrigin::Definition | DestinationOrigin::DefinitionAttribute(_)
        )
    }

    /// The key of a denied attribute of a definition.
    pub(crate) fn definition_key(&self) -> Option<&str> {
        match &self.origin {
            DestinationOrigin::DefinitionAttribute(key) => Some(key),
            _ => None,
        }
    }

    pub(crate) fn position(&self, source: &Source<'_>) -> Option<Pos> {
        let node = self.pos?;
        let view = source.render_view();
        let raw = view.slice(node)?;
        let start = view.decoded_offset(node.start());
        let span = match &self.origin {
            DestinationOrigin::Direct { label_end, value } => {
                // A nested image can have the same decoded URL as its enclosing link.
                let base = label_end
                    .filter(|end| (node.start()..node.end()).contains(end))
                    .map_or(start, |end| view.decoded_offset(end));
                let tail = raw.get(base.checked_sub(start)?..)?;
                let span = crate::inline::destination_span(tail, value)?;
                return Some(source.pos(base + span.start, base + span.end));
            }
            DestinationOrigin::Image { brackets, value } => image_span(raw, *brackets, value)?,
            DestinationOrigin::Attribute(value) => {
                let at = raw.rfind(value)?;
                at..at + value.len()
            }
            DestinationOrigin::Definition => crate::resolve::files::definition_span(raw)?,
            DestinationOrigin::Generated
            | DestinationOrigin::Reference
            | DestinationOrigin::DefinitionAttribute(_) => return None,
            DestinationOrigin::Other(value) => {
                let at = raw.find(value)?;
                at..at + value.len()
            }
        };
        Some(source.pos(start + span.start, start + span.end))
    }
}

fn image_span(raw: &str, brackets: usize, value: &str) -> Option<std::ops::Range<usize>> {
    let (offset, _) = raw.match_indices(']').nth(brackets)?;
    let span = crate::inline::destination_span(raw.get(offset..)?, value)?;
    Some(offset + span.start..offset + span.end)
}

impl<'a> Renderer<'_, 'a> {
    pub(super) fn destination<'d>(&mut self, dest: &'d str, node: &Node<'a>) -> Cow<'d, str> {
        if url::allowed(dest, &self.opts.url_policy) {
            Cow::Borrowed(dest)
        } else {
            self.record_denied(dest, node);
            Cow::Borrowed("")
        }
    }

    pub(super) fn record_denied(&mut self, dest: &str, node: &Node<'a>) {
        let key = match node {
            Node::Link(link) => link.key,
            Node::Image(image) => image.key,
            _ => None,
        };
        let definition = key.and_then(|k| self.link_definition(node, k));
        let (origin, pos, file) = if let Some(def) = definition {
            (
                DestinationOrigin::Definition,
                def.pos,
                def.file.map(str::to_owned),
            )
        } else {
            (
                DestinationOrigin::from_node(node, dest),
                node.pos().copied(),
                self.file_of(node.pos()),
            )
        };
        let image = matches!(node, Node::Image(_));
        let field = match origin {
            DestinationOrigin::Generated => DestinationField::WholeNode,
            _ if image => DestinationField::Src,
            _ => DestinationField::Href,
        };
        self.losses.push("destination-denied");
        self.destination_losses.push(DestinationLoss {
            image,
            origin,
            pos,
            file,
            site: Some((crate::resolve::order::addr(node), field)),
            path: None,
        });
    }
}
