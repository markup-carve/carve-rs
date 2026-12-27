//! C2-H-019: a paragraph whose content writes nothing once the profile has degraded it writes nothing.

use carve::api::{self, ParseOptions, Profile, RenderOptions, Tree};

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

/// The HTML of `tree`, which its change view against an empty document holds in both directions.
fn html_and_view(tree: &Tree) -> String {
    let options = options(Profile::Comment);
    let html = api::render_tree(tree, &options).unwrap();
    let empty = api::parse("", &ParseOptions::default()).unwrap();
    for (mark, view) in [
        ("ins", api::render_diff(&empty, tree, &options)),
        ("del", api::render_diff(tree, &empty, &options)),
    ] {
        let expected = if html.is_empty() {
            String::new()
        } else {
            format!("<{mark} class=\"carve-diff\">\n  {html}\n</{mark}>")
        };
        assert_eq!(view.unwrap(), expected);
    }
    html
}

/// C2-H-069: a refused link stands on its line, though it writes nothing there.
#[test]
fn the_breaks_beside_an_emptied_link_are_the_same_in_the_render_and_the_change_view() {
    let critic = "{# c #}";
    let comment = "{% c %}";
    for (source, expected) in [
        (format!("{REFUSED}\\\n{critic}"), ""),
        (format!("{critic}\\\n{REFUSED}"), ""),
        (format!("{REFUSED}\n{critic}"), ""),
        (format!("{REFUSED}\\\n{comment}"), ""),
        (format!("{comment}\n{REFUSED}"), ""),
        (format!("{comment}\n{REFUSED}\n{comment}"), ""),
        (format!("[]{{.x}}\\\n{critic}"), ""),
        (format!("{REFUSED}\\\n{REFUSED}"), "<p><br>\n</p>"),
        (format!("{REFUSED}\\\n{REFUSED}{critic}"), "<p><br>\n</p>"),
        (format!("{REFUSED}{comment}\\\n{REFUSED}"), "<p><br>\n</p>"),
        (format!("x\\\n{REFUSED}{comment}"), "<p>x<br>\n</p>"),
        (format!("x\\\n{comment}"), "<p>x</p>"),
    ] {
        let tree = api::parse(source.as_str(), &ParseOptions::default()).unwrap();
        assert_eq!(html_and_view(&tree), expected, "{source}");
    }
}

#[test]
fn a_paragraph_of_a_refused_autolink_without_text_writes_nothing() {
    let tree = |children: &str| {
        let json = format!(
            r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"paragraph","children":[{children}]}}]}}"#
        );
        api::decode_tree(&json, &api::TreeReadOptions::default()).unwrap()
    };
    let empty = r#"{"type":"autolink","href":"javascript:1","text":""}"#;
    for (children, expected) in [
        (empty, ""),
        (
            r#"{"type":"autolink","href":"javascript:1"}"#,
            "<p>javascript:1</p>",
        ),
        (
            r#"{"type":"autolink","href":"javascript:1","text":"t"}"#,
            "<p>t</p>",
        ),
    ] {
        let tree = tree(children);
        assert_eq!(html_and_view(&tree), expected, "{children}");
        let options = options(Profile::Comment);
        let reports = api::render_tree_with_diagnostics(&tree, &options).unwrap();
        let paths: Vec<_> = reports.diagnostics.iter().map(|e| &e.path).collect();
        assert_eq!(paths, [&Some("/children/0/children/0/href".to_string())]);
    }
    let both = tree(&format!("{empty},{{\"type\":\"hard_break\"}},{empty}"));
    assert_eq!(html_and_view(&both), "<p><br>\n</p>");
}

/// C2-H-205: the one-line form of a quote that does not come about takes its reports back.
#[test]
fn a_quote_reports_each_refused_link_of_it_once_at_its_place() {
    for (rest, second, start) in [
        (
            "> - [second](javascript:2)",
            "/children/0/children/1/children/0/children/0/children/0/href",
            41,
        ),
        (
            "> > [second](javascript:2)\n> >\n> > b",
            "/children/0/children/1/children/0/children/0/href",
            41,
        ),
        (
            "> [second](javascript:2)\n>\n> b",
            "/children/0/children/1/children/0/href",
            39,
        ),
    ] {
        let source = format!("> {REFUSED}\n>\n{rest}");
        let rendered =
            api::render_with_diagnostics(source.as_str(), &options(Profile::Comment)).unwrap();
        let found: Vec<_> = rendered
            .diagnostics
            .into_iter()
            .map(|entry| (entry.path.unwrap(), entry.range.unwrap().start_offset))
            .collect();
        let first = "/children/0/children/0/children/0/href".to_string();
        assert_eq!(
            found,
            [(first, 12), (second.to_string(), start)],
            "{source}"
        );
    }
}
