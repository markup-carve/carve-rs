//! Reserved attributes and denied destinations (C2-H-116).
use super::{
    CarrierLoss, DestinationLoss, DestinationOrigin, Node, OwnSource, Renderer, attrs, destination, url,
};
use crate::resolve::order::{caption_of, captioned_fence};

impl Renderer<'_, '_> {
    /// Reports the attributes of `nodes` and of what the core writes below them. The slots of a node with a renderer
    /// are reported where the renderer places them, and its fallback only when the renderer fails.
    pub(super) fn reserved_attributes(&mut self, nodes: &[Node<'_>]) {
        let hook = self.hook;
        let bare = self.bare_table;
        let block = self.profile_allows_type("block_extension", true);
        let inline = self.profile_allows_type("inline_extension", false);
        let hooked = |node: &Node<'_>| {
            let admitted = match node {
                Node::BlockExtension(_) => block,
                Node::InlineExtension(_) => inline,
                _ => false,
            };
            admitted && hook.is_some_and(|hook| hook.takes(node))
        };
        let mut walk = Reserved {
            losses: &mut self.losses,
            destinations: &mut self.destination_losses,
            carriers: &mut self.carrier_losses,
            policy: &self.opts.url_policy,
            files: self.files,
            arena: self.arena,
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
                if hooked(node) {
                    if hook.is_some_and(|hook| hook.writes_tabs(node)) {
                        walk.tabs(node);
                    }
                    pending.extend(caption_of(node));
                    continue;
                }
                let start = pending.len();
                match node {
                    // The core writes the fallback, not the children it stands for.
                    Node::InlineExtension(e) if e.fallback.is_some() => pending.extend(e.fallback.as_deref().unwrap_or_default()),
                    // The renderer writes the caption apart, where it is reported.
                    Node::Table(t) if bare == Some(crate::resolve::order::addr(node)) => pending.extend(t.children.iter()),
                    _ => node.for_each_child(&mut |child| pending.push(child)),
                }
                if let Some(children) = pending.get_mut(start..) {
                    children.reverse();
                }
            }
        }
    }

    /// The attributes of the fallback a failed renderer leaves to the core. The caption of a fence is reported already.
    pub(super) fn fallback_attributes(&mut self, node: &Node<'_>) {
        if captioned_fence(node).is_some() {
            return;
        }
        match node {
            Node::BlockExtension(e) => self.reserved_attributes(e.fallback),
            Node::InlineExtension(e) => self.reserved_attributes(e.fallback.as_deref().unwrap_or_default()),
            _ => {}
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
    arena: Option<&'w crate::Arena>,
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

    /// The carriers of each tab, whose panel takes its attributes (C2-X-047). The output of the
    /// renderer reports a denied destination.
    fn tabs(&mut self, node: &Node<'_>) {
        for tab in crate::api::extension::places::slot(node, "tabs").unwrap_or_default() {
            if let (Node::BlockExtension(_), Some(attrs)) = (tab, tab.attrs()) {
                for (key, value) in attrs.key_values {
                    self.carrier(tab, key, value);
                }
            }
        }
    }

    fn carrier(&mut self, node: &Node<'_>, key: &str, value: &str) {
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
                site: Some(crate::resolve::order::addr(node)),
                path: None,
            });
        }
    }

    fn file_of(&self, node: &Node<'_>) -> Option<String> {
        super::file_name(self.files, self.arena, node.pos())
    }

    fn key_value(&mut self, node: &Node<'_>, index: usize, key: &str, value: &str) {
        let site = crate::resolve::order::addr(node);
        self.carrier(node, key, value);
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
