//! C2-H-165, C2-H-096: a cross-reference in degraded text writes its target's text (#5738).

use carve::api::{self, Profile, RenderOptions};

fn render(src: &str, profile: Profile) -> String {
    let mut opts = RenderOptions::default();
    opts.profile = profile;
    api::render(src, &opts).expect("renders")
}

const EQUATION: &str = "{#e1}\n$$`E=mc^2`\n^ Equation #: Mass\n";

#[test]
fn degraded_block_writes_the_target_text() {
    let src = format!(":: t\n: See </#e1> new\n\n{EQUATION}");
    assert_eq!(
        render(&src, Profile::Comment),
        "<p>t</p>\n<p>See Equation 1 new</p>\n<p>E=mc^2</p>\n<p>Equation 1: Mass</p>"
    );
}

#[test]
fn degraded_block_keeps_an_unresolved_reference_spelled() {
    assert_eq!(
        render(":: t\n: See </#zz> new\n", Profile::Comment),
        "<p>t</p>\n<p>See &lt;/#zz&gt; new</p>"
    );
}

#[test]
fn degraded_link_writes_the_target_text() {
    let src = format!("{EQUATION}\nSee [a </#e1>](https://x.org) z\n");
    assert_eq!(
        render(&src, Profile::Minimal),
        "<p>E=mc^2</p>\n<p>Equation 1: Mass</p>\n<p>See a Equation 1 z</p>"
    );
}

#[test]
fn degraded_text_escapes_the_target_text_once() {
    let src = ":: t\n: See </#e1> new\n\n{#e1}\n```\nx\n```\n^ R&D #: A<b\n";
    assert_eq!(
        render(src, Profile::Comment),
        "<p>t</p>\n<p>See R&amp;D 1 new</p>\n<p>x</p>\n<p>R&amp;D 1: A&lt;b</p>"
    );
}

/// The equation tree of the C2-H-096 display cases, its last paragraph a degraded block or link.
fn display_tree(display: &str, link: bool) -> serde_json::Value {
    let cases: Vec<serde_json::Value> =
        serde_json::from_str(include_str!("../data/xref_display_6807.json")).expect("cases");
    let mut tree = cases[1]["tree"].clone();
    let blocks = tree["children"].as_array_mut().expect("blocks");
    let mut para = blocks.pop().expect("paragraph");
    para["children"][1]["display"] = display.into();
    blocks.push(if link {
        let inner = para["children"].take();
        para["children"] =
            serde_json::json!([{"type":"link","href":"https://x.org","children":inner}]);
        para
    } else {
        serde_json::json!({"type":"definition_list","children":[
            {"type":"definition_term","children":[{"type":"text","value":"t"}]},
            {"type":"definition_description","children":[para]}]})
    });
    tree
}

#[test]
fn degraded_text_follows_the_selected_display_form() {
    for (display, text) in [
        ("title", "Mass"),
        ("full", "Equation 1: Mass"),
        ("number", "Equation 1"),
    ] {
        for (link, profile) in [(false, Profile::Comment), (true, Profile::Minimal)] {
            let tree = api::decode_tree(
                &display_tree(display, link).to_string(),
                &api::TreeReadOptions::default(),
            )
            .expect("tree");
            let mut opts = RenderOptions::default();
            opts.profile = profile;
            opts.xref_display = true;
            let html = api::render_tree(&tree, &opts).expect("renders");
            assert!(
                html.ends_with(&format!("<p>See {text}.</p>")),
                "{display} link={link}: {html}"
            );
        }
    }
}
