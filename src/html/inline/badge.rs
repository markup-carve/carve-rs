//! Mention and tag presentation with the original source node for diagnostics.

use super::{Badge, El, Node, Renderer, esc};
use std::fmt::Write as _;

impl<'a> Renderer<'_, 'a> {
    /// C2-H-100, C2-H-126: an inert span, or a link when `social` gives a
    /// URL template for the kind.
    pub(super) fn badge(
        &mut self,
        node: &Node<'a>,
        b: &Badge<'_>,
        prefix: &str,
        body: &str,
        out: &mut String,
    ) {
        if b.attrs.is_none()
            && b.lang.is_none()
            && b.dir.is_none()
            && self.opts.social.is_none()
            && self.opts.social_resolvers.is_none()
        {
            out.push_str("<span class=\"");
            out.push_str(b.class);
            out.push_str("\"><strong>");
            out.push_str(prefix);
            esc::text(body, out);
            out.push_str("</strong></span>");
            return;
        }
        let mut el = El::new(b.attrs, b.lang).with_dir(b.dir);
        el.base.push(b.class.to_string());
        el.class_first = true;
        // Gap G-022: inside a link the badge stays a span, as no anchor nests.
        let social = self.opts.social.is_some() || self.opts.social_resolvers.is_some();
        let url = if social && self.in_link == 0 && self.profile_allows_type("link", false) {
            self.social_url(b)
        } else {
            None
        };
        let tag = match url {
            Some(full) => {
                let href = self
                    .destination(
                        &full,
                        node.pos().copied(),
                        false,
                        self.file_of(node.pos()),
                        Some(node),
                    )
                    .into_owned();
                el.structural.push(("href", Some(href.into())));
                self.rel(&mut el);
                "a"
            }
            None => "span",
        };
        if tag == "a" {
            el.element = Some("a");
        }
        let _ = write!(out, "<{tag}{}>", el.write(self.filter()));
        if tag == "span" {
            out.push_str("<strong>");
        }
        out.push_str(prefix);
        esc::text(body, out);
        if tag == "span" {
            out.push_str("</strong>");
        }
        let _ = write!(out, "</{tag}>");
    }

    /// C2-H-126: the URL `social` gives for the badge.
    fn social_url(&self, b: &Badge<'_>) -> Option<String> {
        let kind = if b.class == "mention" {
            crate::options::SocialKind::Mention
        } else {
            crate::options::SocialKind::Tag
        };
        crate::social::social_url(
            self.opts.social.as_ref(),
            self.opts.social_resolvers.as_ref(),
            kind,
            b.name,
        )
    }
}
