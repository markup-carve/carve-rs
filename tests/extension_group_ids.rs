//! The group ids and the slot bodies of the standard renderers (C2-X-048, C2-X-040, C2-H-026).
use serde_json::{Map, json};

fn html(source: &str, extensions: &[&str]) -> String {
    let standard: Map<_, _> = extensions
        .iter()
        .map(|name| ((*name).to_string(), json!("standard")))
        .collect();
    let options = json!({"extensions": extensions, "renderers": standard});
    let request = json!({"call": "render", "source": source, "options": options});
    let reply = carve::api::json::call(&request.to_string());
    let reply: serde_json::Value = serde_json::from_str(&reply).expect("reply");
    let html = reply["ok"]
        .as_str()
        .or_else(|| reply["ok"]["html"].as_str());
    html.unwrap_or_else(|| panic!("{reply}")).to_string()
}

const TABS: &str = "::::: tabs\n:::: tab \"T\"\nx\n::::\n:::::\n";
const GROUP: &str = "::: code-group\n```js\na\n```\n:::\n";
const TOC: &str = ":::: toc \"C\"\n::::\n\n= H\n";
const ALL: [&str; 3] = ["carve.tabs", "carve.codeGroup", "carve.tocPlacement"];

#[test]
fn each_standard_scheme_counts_its_own_groups() {
    for source in [
        format!("{TABS}\n{GROUP}\n{TOC}"),
        format!("{GROUP}\n{TABS}\n{TOC}"),
        format!("{TOC}\n{GROUP}\n{TABS}"),
    ] {
        let html = html(&source, &ALL);
        for id in ["tabs-1-0", "codegroup-1-tab-1", "toc-title-1"] {
            assert!(html.contains(&format!("id=\"{id}\"")), "{id}: {html}");
        }
    }
    let html = html(&format!("{TABS}\n{GROUP}\n{TABS}\n{GROUP}"), &ALL);
    for id in ["tabs-2-0", "codegroup-2-tab-1"] {
        assert!(html.contains(&format!("id=\"{id}\"")), "{id}: {html}");
    }
}

#[test]
fn a_group_skips_a_number_whose_id_is_taken() {
    let html = html(
        &format!("{{#codegroup-1-tab-1}}\np\n\n{GROUP}\n{GROUP}"),
        &ALL,
    );
    for id in ["codegroup-2-tab-1", "codegroup-3-tab-1"] {
        assert!(html.contains(&format!("id=\"{id}\"")), "{id}: {html}");
    }
}

/// Only an id that the group writes counts.
#[test]
fn a_group_keeps_a_number_whose_id_it_does_not_write() {
    let source = format!("{{#codegroup-1-note}}\np\n\n{{#toc-title-1-x}}\nq\n\n{GROUP}\n{TOC}");
    let html = html(&source, &ALL);
    for id in ["codegroup-1-tab-1", "toc-title-1"] {
        assert!(html.contains(&format!("id=\"{id}\"")), "{id}: {html}");
    }
}

#[test]
fn a_heading_in_a_panel_opens_no_section() {
    let html = html("::::: tabs\n:::: tab \"T\"\n= H\n::::\n:::::\n", &ALL);
    assert!(
        html.contains("aria-label=\"T\"><h1 id=\"H\">H</h1></div>"),
        "{html}"
    );
}

/// The title is nonempty in the source, though the claimed link shows no text.
#[test]
fn a_tab_is_named_by_what_its_title_spells() {
    let tabs = "::::: tabs\n:::: tab \":wiki[Page|]\"\nx\n::::\n:::::\n";
    let extensions = ["carve.spoilerBlock", "carve.tabs", "carve.wiki"];
    let alone = html(tabs, &extensions);
    assert!(alone.contains("id=\"tabs-1-0\""), "{alone}");
    let nested = html(
        &format!(":::::: spoiler \"a\"\n{tabs}::::::\n"),
        &extensions,
    );
    assert!(nested.contains(alone.trim()), "{nested}");
    // These show no text, in a container as on their own.
    let extensions = [
        "carve.spoilerBlock",
        "carve.spoiler",
        "carve.tabs",
        "carve.index",
    ];
    for title in [":index[Z]", ":spoiler[[]{}]"] {
        let tabs = tabs.replace(":wiki[Page|]", title);
        let nested = format!(":::::: spoiler \"a\"\n{tabs}::::::\n");
        for source in [tabs, nested] {
            let html = html(&source, &extensions);
            assert!(!html.contains("tabs-1"), "{html}");
        }
    }
}
