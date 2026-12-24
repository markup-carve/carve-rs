//! Reserved attributes and denied destinations (C2-H-116).
use super::{
    CarrierLoss, DestinationLoss, DestinationOrigin, Node, OwnSource, Renderer, attrs, destination, url,
};

impl Renderer<'_, '_> {
    pub(super) fn reserved_attributes(&mut self, nodes: &[Node<'_>]) {
        let mut walk = Reserved {
            losses: &mut self.losses,
            destinations: &mut self.destination_losses,
            carriers: &mut self.carrier_losses,
            policy: &self.opts.url_policy,
            files: self.files,
        };
        let mut pending = Vec::new();
        for root in nodes {
            pending.push(root);
            while let Some(node) = pending.pop() {
                // A definition renders only through its copies (C2-N-091).
                if matches!(node, Node::SnippetDefinition(_)) {
                    continue;
                }
                walk.node(node);
                let start = pending.len();
                node.for_each_child(&mut |child| pending.push(child));
                if let Some(children) = pending.get_mut(start..) {
                    children.reverse();
                }
            }
        }
    }
}

/// C2-H-116: each authored reserved carrier is a render loss.
struct Reserved<'w, 'f> {
    losses: &'w mut Vec<&'static str>,
    destinations: &'w mut Vec<DestinationLoss>,
    carriers: &'w mut Vec<CarrierLoss>,
    policy: &'w crate::options::UrlPolicy,
    files: Option<&'w crate::resolve::files::Files<'f>>,
}

impl Reserved<'_, '_> {
    fn node(&mut self, node: &Node<'_>) {
        if let Some(attrs) = node
            .attrs()
            .filter(|_| !matches!(node, Node::AbbreviationDef(_) | Node::Frontmatter(_)))
        {
            for (index, (key, value)) in attrs.key_values.iter().enumerate() {
                self.key_value(node, index, key, value);
            }
        }
    }

    fn file_of(&self, node: &Node<'_>) -> Option<String> {
        self.files
            .and_then(|files| node.pos().and_then(|pos| files.file_of_pos(pos)))
            .map(str::to_string)
    }

    fn key_value(&mut self, node: &Node<'_>, index: usize, key: &str, value: &str) {
        let site = crate::resolve::order::addr(node);
        if attrs::RESERVED
            .iter()
            .any(|name| name.eq_ignore_ascii_case(key))
        {
            self.losses.push("carrier-attribute-dropped");
            self.carriers.push(CarrierLoss {
                key: key.to_string(),
                pos: node.pos().copied(),
                value: value.to_string(),
                own: OwnSource::of(node),
                file: self.file_of(node),
                site: Some(site),
                path: None,
            });
        }
        if !url::filter_value_in(key, value, None).is_empty()
            && url::filter_value_in(key, value, Some(self.policy)).is_empty()
        {
            self.losses.push("destination-denied");
            self.destinations.push(DestinationLoss {
                image: false,
                origin: DestinationOrigin::Attribute(value.to_owned()),
                pos: node.pos().copied(),
                file: self.file_of(node),
                site: Some((site, destination::DestinationField::Attribute(index))),
                path: None,
            });
        }
    }
}
