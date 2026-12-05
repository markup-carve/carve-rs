//! carve-php#6244: Markdown export links a mention or a tag that `social` resolves.

use crate::cli_stdin::WriteStdin;
use carve::api::{self, Error, Options};
use carve::export::{self, ExportOptions, Target};
use carve::options::{Profile, Social, SocialResolver, SocialResolvers};
use std::process::{Command, Stdio};

fn tree(source: &str) -> api::Tree {
    api::parse(source, &Options::default()).unwrap()
}

fn templates() -> Social {
    {
        let mut value = Social::default();
        value.mention_url = Some("/people/{name}".into());
        value.tag_url = Some("/tags/{name}".into());
        value
    }
}

fn markdown(source: &str, options: &ExportOptions) -> String {
    export::to_markdown(&tree(source), options).unwrap().output
}

fn with_templates(social: Social) -> ExportOptions {
    {
        let mut value = ExportOptions::default();
        value.social = Some(social);
        value
    }
}

fn resolver(url: &'static str) -> SocialResolvers {
    {
        let mut value = SocialResolvers::default();
        value.resolve_mention = Some(SocialResolver::new(move |_| Some(url.to_string())));
        value
    }
}

// Port of carve-php 0.1.18 tests/TestCase/Extension/MentionsExtensionTest.php,
// testResolverDestinationReachesTheMarkdownRenderer.
#[test]
fn writes_the_released_0_1_output_for_a_resolver() {
    let options = {
        let mut value = ExportOptions::default();
        value.social = Some({
            let mut value = Social::default();
            value.mention_url = Some("/fallback/{name}".into());
            value.tag_url = None;
            value
        });
        value.social_resolvers = Some(resolver("/people/42"));
        value
    };
    assert_eq!(markdown("@alice", &options), "[@alice](/people/42)\n");
}

#[test]
fn links_through_a_template_and_keeps_the_text_without_a_url() {
    assert_eq!(
        markdown("@alice and #bug", &with_templates(templates())),
        "[@alice](/people/alice) and [#bug](/tags/bug)\n"
    );
    let tags_only = with_templates({
        let mut value = Social::default();
        value.mention_url = None;
        value.tag_url = Some("/t/{name}".into());
        value
    });
    assert_eq!(
        markdown("@alice and #bug", &tags_only),
        "@alice and [#bug](/t/bug)\n"
    );
    assert_eq!(markdown("@alice", &ExportOptions::default()), "@alice\n");
    let none = {
        let mut value = ExportOptions::default();
        value.social_resolvers = Some({
            let mut value = SocialResolvers::default();
            value.resolve_mention = Some(SocialResolver::new(|_| None));
            value
        });
        value
    };
    assert_eq!(markdown("@alice", &none), "@alice\n");
}

#[test]
fn writes_no_nested_link_inside_a_link() {
    assert_eq!(
        markdown("[see @alice](/u)", &with_templates(templates())),
        "[see @alice](/u)\n"
    );
}

#[test]
fn applies_the_url_policy_to_the_resolved_destination() {
    let options = {
        let mut value = ExportOptions::default();
        value.social_resolvers = Some(resolver("javascript:alert(1)"));
        value
    };
    let result = export::to_markdown(&tree("@alice"), &options).unwrap();
    assert_eq!(result.output, "[@alice]()\n");
    let codes: Vec<_> = result.diagnostics.iter().map(|d| d.code.as_str()).collect();
    assert_eq!(codes, ["destination-denied"]);
    let comment = {
        let mut value = options;
        value.profile = Profile::Comment;
        value
    };
    assert_eq!(markdown("@alice", &comment), "[@alice]()\n");
}

#[test]
fn keeps_the_text_under_a_profile_without_links() {
    let minimal = {
        let mut value = with_templates(templates());
        value.profile = Profile::Minimal;
        value
    };
    assert_eq!(markdown("@alice", &minimal), "@alice\n");
    let comment = {
        let mut value = with_templates(templates());
        value.profile = Profile::Comment;
        value
    };
    assert_eq!(markdown("@alice", &comment), "[@alice](/people/alice)\n");
}

#[test]
fn takes_social_on_the_markdown_export_only() {
    for target in [Target::Plain, Target::Ansi] {
        let err = export::export_to(target, &tree("@a"), &with_templates(templates())).unwrap_err();
        assert!(matches!(err, Error::Option { .. }), "{target:?}: {err:?}");
    }
    let render = {
        let mut value = Options::default();
        value.social = Some(templates());
        value
    };
    let writers = api::Writers::default();
    let written = writers
        .get("plain")
        .unwrap()
        .write(&tree("@a"), &{
            let mut value = api::WriteOptions::default();
            value.render = render;
            value
        })
        .unwrap();
    assert_eq!(written.output, "@a\n");
}

#[test]
fn render_to_markdown_passes_social_through_the_cli() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args([
            "render",
            "--to",
            "markdown",
            "--social",
            r#"{"mentionUrl":"/people/{name}","tagUrl":"/t/{name}"}"#,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all_or_broken_pipe(b"@alice #bug\n")
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "[@alice](/people/alice) [#bug](/t/bug)\n"
    );
}
