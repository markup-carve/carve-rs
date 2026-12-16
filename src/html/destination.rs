use crate::{
    ast::{Node, Pos},
    source::Source,
};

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
    Other,
}

impl DestinationOrigin {
    pub(super) fn from_node(node: Option<&Node<'_>>) -> Self {
        match node {
            Some(Node::Link(link)) if link.ref_form.is_none() => {
                let last = link.children.last().and_then(Node::pos);
                Self::Direct(last.map(Pos::end))
            }
            Some(Node::Image(image)) if image.ref_form.is_none() => {
                // C2-I-074 keeps every closing bracket when it decodes image alt text.
                Self::Image(image.alt.unwrap_or_default().matches(']').count())
            }
            _ => Self::Other,
        }
    }
}

impl DestinationLoss {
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
                let (offset, _) = raw.match_indices(']').nth(brackets)?;
                let span = crate::inline::destination_span(raw.get(offset..)?, &self.value)?;
                let base = start + offset;
                return Some(source.pos(base + span.start, base + span.end));
            }
            DestinationOrigin::Attribute => raw.rfind(&self.value),
            DestinationOrigin::Other => raw.find(&self.value),
        }?;
        Some(source.pos(start + at, start + at + self.value.len()))
    }
}
