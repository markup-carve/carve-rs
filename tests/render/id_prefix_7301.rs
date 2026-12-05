//! C2-H-223 staged IP cases: identifier mapping at the HTML emission boundary.

use carve::api::{Options, json as api_json};
use serde_json::{Value, json};

#[test]
fn staged_ip_cases_match_the_spec() {
    let rows: Value =
        serde_json::from_str(include_str!("../../spec-conformance/id-prefix.json")).unwrap();
    for row in rows["cases"].as_array().unwrap() {
        let mut req = json!({"call":"render", "options":row["options"]});
        if let Some(tree) = row.get("tree") {
            req["tree"] = tree.clone();
        } else {
            req["source"] = row["input"].clone();
        }
        let response: Value = serde_json::from_str(&api_json::call(&req.to_string())).unwrap();
        assert_eq!(
            response["ok"]["html"], row["expected"]["html"],
            "{}: {response}",
            row["id"]
        );
        req["options"]["idPrefix"] = json!("");
        let response: Value = serde_json::from_str(&api_json::call(&req.to_string())).unwrap();
        assert_eq!(
            response["ok"]["html"], row["before"]["html"],
            "{} default: {response}",
            row["id"]
        );
    }
}

#[test]
fn invalid_prefix_is_refused_by_json_boundary() {
    for value in [
        json!("bad%"),
        json!("a b"),
        json!("é"),
        json!(5),
        Value::Null,
    ] {
        let req = json!({"call":"render", "source":"= H\n", "options":{"idPrefix":value}});
        let response: Value = serde_json::from_str(&api_json::call(&req.to_string())).unwrap();
        assert_eq!(response["error"]["name"], "CarveOptionError", "{response}");
    }
}

#[test]
fn invalid_prefix_is_refused_by_typed_api() {
    let mut options = Options::default();
    options.id_prefix = "bad%".into();
    let error = carve::api::render("= H\n", &options).unwrap_err();
    assert!(error.to_string().contains("idPrefix"), "{error}");
    let tree = carve::api::parse("= H\n", &Options::default()).unwrap();
    let error = carve::api::render_tree(&tree, &options).unwrap_err();
    assert!(error.to_string().contains("idPrefix"), "{error}");
}

#[test]
fn simple_heading_uses_prefix_outside_fast_path() {
    let mut options = Options::default();
    options.id_prefix = "u-".into();
    assert_eq!(
        carve::api::render("# H\n", &options).unwrap(),
        "<section id=\"u-H\">\n  <h1>H</h1>\n</section>"
    );
    assert_eq!(
        carve::api::render("# H\n", &Options::default()).unwrap(),
        "<section id=\"H\">\n  <h1>H</h1>\n</section>"
    );
}

#[test]
fn non_html_json_exports_refuse_the_option() {
    for target in ["markdown", "plain", "ansi"] {
        let req =
            json!({"call":"write", "target":target, "source":"= H\n", "options":{"idPrefix":"u-"}});
        let response: Value = serde_json::from_str(&api_json::call(&req.to_string())).unwrap();
        assert_eq!(
            response["error"]["name"], "CarveOptionError",
            "{target}: {response}"
        );
    }
}

#[test]
fn typed_non_html_writers_refuse_the_option() {
    use carve::api::{Carve, WriteOptions};
    let host = Carve::new();
    let tree = carve::api::parse("# H\n", &Options::default()).unwrap();
    let mut options = WriteOptions::default();
    options.render.id_prefix = "u-".into();
    for target in ["carve", "markdown", "plain", "ansi"] {
        let error = host.write_to(target, &tree, &options).unwrap_err();
        assert!(error.to_string().contains("idPrefix"), "{target}: {error}");
    }
    let error = host.format("# H\n", &options).unwrap_err();
    assert!(error.to_string().contains("idPrefix"), "{error}");
    let html = host.write_to("html", &tree, &options).unwrap().output;
    assert!(html.contains("id=\"u-H\""), "{html}");
}

#[test]
fn raw_html_keeps_its_literal_identifiers() {
    let mut options = Options::default();
    options.id_prefix = "u-".into();
    options.raw_html = true;
    let got = carve::api::render("`<a id=\"raw\" href=\"#raw\">x</a>`{=html}\n", &options).unwrap();
    assert!(got.contains("<a id=\"raw\" href=\"#raw\">x</a>"), "{got}");
}

#[test]
fn attribute_mapping_covers_reference_tokens_and_named_elements() {
    use carve::html::attrs::prefix_value;
    for name in [
        "aria-describedby",
        "aria-labelledby",
        "aria-controls",
        "aria-owns",
        "aria-activedescendant",
        "aria-details",
        "aria-errormessage",
        "aria-flowto",
        "for",
        "headers",
        "list",
        "form",
        "itemref",
    ] {
        assert_eq!(
            prefix_value("u-", name, "a\t b\n c", None),
            "u-a\t u-b\n u-c",
            "{name}"
        );
        assert_eq!(prefix_value("u-", name, "", None), "", "{name}");
    }
    assert_eq!(prefix_value("u-", "href", "#target", None), "#u-target");
    assert_eq!(prefix_value("u-", "href", "#", None), "#");
    assert_eq!(
        prefix_value("u-", "href", "other.crv#target", None),
        "other.crv#target"
    );
    for element in ["a", "img", "form", "embed", "iframe", "object"] {
        assert_eq!(
            prefix_value("u-", "name", "config", Some(element)),
            "u-config",
            "{element}"
        );
    }
    assert_eq!(prefix_value("u-", "name", "config", Some("p")), "config");
}

#[test]
fn standard_wikilink_uses_the_same_mapping() {
    use carve::api::{Carve, extensions};
    let mut host = Carve::new();
    host.register(extensions::wikilinks(
        extensions::WikilinksOptions::default(),
    ))
    .unwrap();
    let mut options = Options::default();
    options.id_prefix = "u-".into();
    let got = host
        .render(":wiki[#config]{name=cookie}\n", &options)
        .unwrap();
    assert_eq!(
        got,
        "<p><a href=\"#u-config\" class=\"wikilink\" data-wikilink=\"\" name=\"u-cookie\">#config</a></p>"
    );
}

#[test]
fn image_fence_named_property_uses_the_same_mapping() {
    for (syntax, extension) in [
        ("img", "carve.imgFence.img"),
        ("image", "carve.imgFence.image"),
    ] {
        let req = json!({
            "call":"render",
            "source":format!("{{name=foo #bar}}\n```{syntax}\n<svg/>\n```\n"),
            "options":{
                "extensions":[extension],
                "renderers":{(extension):"standard"},
                "idPrefix":"u-"
            }
        });
        let response: Value = serde_json::from_str(&api_json::call(&req.to_string())).unwrap();
        let html = response["ok"]["html"].as_str().unwrap_or_default();
        assert!(html.starts_with("<img "), "{syntax}: {response}");
        assert!(html.contains(" id=\"u-bar\""), "{syntax}: {html}");
        assert!(html.contains(" name=\"u-foo\""), "{syntax}: {html}");
    }
}
