//! C2-H-126: the URL that `social` gives for a mention or a tag, shared by
//! the HTML render and the Markdown export.

use crate::options::{Social, SocialKind, SocialRequest, SocialResolvers};
use std::fmt::Write as _;

/// The URL of a resolver, which is final, or else of the template of the
/// kind; an empty URL is no URL.
pub(crate) fn social_url(
    social: Option<&Social>,
    resolvers: Option<&SocialResolvers>,
    kind: SocialKind,
    name: &str,
) -> Option<String> {
    let mention = kind == SocialKind::Mention;
    let resolver = resolvers.and_then(|r| {
        if mention {
            r.resolve_mention.as_ref()
        } else {
            r.resolve_tag.as_ref()
        }
    });
    let url = match resolver {
        Some(resolver) => {
            let request = SocialRequest {
                kind,
                name,
                context: resolvers.and_then(|r| r.context.as_ref()),
            };
            // A resolver that panics gives no URL; the panic stays inside the run.
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| resolver.call(&request)))
                .ok()
                .flatten()
        }
        None => social
            .and_then(|s| {
                if mention {
                    s.mention_url.as_deref()
                } else {
                    s.tag_url.as_deref()
                }
            })
            .map(|t| t.replace("{name}", &encode_social_name(name))),
    };
    url.filter(|u| !u.is_empty())
}

/// The unescaped set of JavaScript's encodeURIComponent.
pub(crate) fn encode_social_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}
