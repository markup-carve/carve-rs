//! C2-H-126: the `resolveMention`, `resolveTag` and `context` fields of
//! `social`, as `RenderOptions::social_resolvers`. Expected HTML is carve-js next2.
use carve::options::{RenderOptions, Social, SocialKind, SocialResolver, SocialResolvers};
use serde_json::json;
use std::sync::{Arc, Mutex};

fn render(source: &str, social: Option<Social>, resolvers: SocialResolvers) -> String {
    let opts = {
        let mut value = RenderOptions::default();
        value.social = social;
        value.social_resolvers = Some(resolvers);
        value
    };
    carve::api::render(source, &opts).unwrap()
}

#[test]
fn a_resolver_is_final_and_gets_kind_name_and_context() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&seen);
    let html = render(
        "@alice @bob #news\n",
        Some({
            let mut value = Social::default();
            value.mention_url = Some("/t/{name}".into());
            value.tag_url = None;
            value
        }),
        {
            let mut value = SocialResolvers::default();
            value.resolve_mention = Some(SocialResolver::new(move |q| {
                log.lock()
                    .unwrap()
                    .push((q.kind, q.name.to_string(), q.context.cloned()));
                (q.name == "alice").then(|| format!("/u/{}", q.name))
            }));
            value.resolve_tag = Some(SocialResolver::new(|q| {
                assert_eq!(q.kind.as_str(), "tag");
                Some(format!("/tag/{}", q.name))
            }));
            value.context = Some(json!({"site": 1}));
            value
        },
    );
    assert_eq!(
        html,
        "<p><a class=\"mention\" href=\"/u/alice\">@alice</a> <span class=\"mention\"><strong>@bob</strong></span> <a class=\"tag\" href=\"/tag/news\">#news</a></p>"
    );
    assert_eq!(
        *seen.lock().unwrap(),
        vec![
            (
                SocialKind::Mention,
                "alice".to_string(),
                Some(json!({"site": 1}))
            ),
            (
                SocialKind::Mention,
                "bob".to_string(),
                Some(json!({"site": 1}))
            ),
        ]
    );
}

#[test]
fn an_empty_url_or_a_panic_is_the_inert_span() {
    let span = "<p><span class=\"mention\"><strong>@alice</strong></span></p>";
    let empty = {
        let mut value = SocialResolvers::default();
        value.resolve_mention = Some(SocialResolver::new(|_| Some(String::new())));
        value
    };
    assert_eq!(render("@alice\n", None, empty), span);
    let panics = {
        let mut value = SocialResolvers::default();
        value.resolve_mention = Some(SocialResolver::new(|_| panic!("host error")));
        value
    };
    assert_eq!(render("@alice\n", None, panics), span);
}

#[test]
fn inside_a_link_the_resolver_is_not_called() {
    let html = render("[see @alice](/x)\n", None, {
        let mut value = SocialResolvers::default();
        value.resolve_mention = Some(SocialResolver::new(|_| panic!("called inside a link")));
        value
    });
    assert_eq!(
        html,
        "<p><a href=\"/x\">see <span class=\"mention\"><strong>@alice</strong></span></a></p>"
    );
}

#[test]
fn a_template_serves_the_pair_without_a_resolver() {
    let html = render(
        "#tag @al.ice\n",
        Some({
            let mut value = Social::default();
            value.mention_url = None;
            value.tag_url = Some("/t/{name}".into());
            value
        }),
        {
            let mut value = SocialResolvers::default();
            value.resolve_mention = Some(SocialResolver::new(|q| Some(format!("/u/{}", q.name))));
            value
        },
    );
    assert_eq!(
        html,
        "<p><a class=\"tag\" href=\"/t/tag\">#tag</a> <a class=\"mention\" href=\"/u/al.ice\">@al.ice</a></p>"
    );
}
