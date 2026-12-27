//! C2-H-019: a paragraph whose content writes nothing once the profile has degraded it writes nothing.

use carve::api::{self, ParseOptions, Profile, RenderOptions};

const REFUSED: &str = "[{# c #}](javascript:1)";

fn options(profile: Profile) -> RenderOptions {
    let mut value = RenderOptions::default();
    value.profile = profile;
    value
}

/// The HTML and the code and path of each report.
fn rendered(source: &str, profile: Profile) -> (String, Vec<(String, String)>) {
    let rendered = api::render_with_diagnostics(source, &options(profile)).unwrap();
    let reports = rendered.diagnostics.into_iter();
    (
        rendered.html,
        reports
            .map(|entry| (entry.code.to_string(), entry.path.unwrap_or_default()))
            .collect(),
    )
}

#[test]
fn a_paragraph_of_a_refused_link_without_text_writes_nothing() {
    for (source, expected) in [
        (REFUSED.to_string(), ""),
        (format!("{{.k}}\n{REFUSED}"), ""),
        (format!("{REFUSED}[]{{.x}}"), ""),
        (format!("x\n\n{REFUSED}\n\ny"), "<p>x</p>\n<p>y</p>"),
        (
            format!("- a\n\n  {REFUSED}\n- b"),
            "<ul>\n  <li>a</li>\n  <li>b</li>\n</ul>",
        ),
        (
            format!("> a\n>\n> {REFUSED}"),
            "<blockquote><p>a</p></blockquote>",
        ),
        (format!("{REFUSED} b"), "<p> b</p>"),
    ] {
        let (html, reports) = rendered(&source, Profile::Comment);
        assert_eq!(html, expected, "{source}");
        let denied = reports
            .iter()
            .filter(|(code, _)| code == "destination-denied");
        assert_eq!(denied.count(), 1, "{source}");
    }
}

#[test]
fn an_emptied_paragraph_reports_the_node_that_the_profile_degraded() {
    for (source, path) in [
        ("[](/u)", "/children/0/children/0"),
        (
            "- a\n\n  [](/u)",
            "/children/0/children/0/children/1/children/0",
        ),
    ] {
        let (_, reports) = rendered(source, Profile::Minimal);
        let expected = ("profile-construct-degraded".to_string(), path.to_string());
        assert_eq!(reports, [expected], "{source}");
    }
}

#[test]
fn the_change_view_writes_no_emptied_paragraph() {
    let [old, next] = ["a", "b"].map(|word| {
        let source = format!("{REFUSED}\n\n{word}\n");
        api::parse(source.as_str(), &ParseOptions::default()).unwrap()
    });
    assert_eq!(
        api::render_diff(&old, &next, &options(Profile::Comment)).unwrap(),
        "<p><del class=\"carve-diff\">a</del><ins class=\"carve-diff\">b</ins></p>"
    );
}
