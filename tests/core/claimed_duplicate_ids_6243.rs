//! C2-A-039, C2-X-032: a duplicate id is compared in the view of an extension that is visited,
//! and its path names the node there.
use carve::api::json::call;
use serde_json::{Value, json};

fn duplicates(name: &str, source: &str, extension: &str, rendered: bool) -> Vec<String> {
    let mut options = json!({"extensions": [extension]});
    if rendered {
        options["renderers"] = json!({extension: "standard"});
    }
    let request = json!({"call": name, "source": source, "options": options});
    let answer: Value = serde_json::from_str(&call(&request.to_string())).unwrap();
    let found = answer
        .pointer("/ok/diagnostics")
        .or_else(|| answer.get("ok"))
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("{answer}"));
    found
        .iter()
        .filter(|entry| entry["code"] == "duplicate-id" || entry["rule"] == "duplicate-id")
        .map(|entry| entry["path"].as_str().unwrap_or_default().to_string())
        .collect()
}

const INDEX: &str = "A :index[*x*{#i}] here :index[*x*{#i}].\n\n::: index\n:::\n";
const TERMS: &str = ":term[*x*{#i}] :term[*x*{#i}]\n";
const TABS: &str = ":::: tabs\n::: tab \"A\"\n*b*{#i}\n:::\n::: tab \"B\"\n*c*{#i}\n:::\n::::\n";
const TITLE: &str = "*b*{#i}\n\n::: details \"*a*{#i}\"\nx\n:::\n";

#[test]
fn a_duplicate_id_stands_in_the_fallback_without_a_renderer() {
    for (source, extension, paths) in [
        (INDEX, "carve.index", vec![]),
        (":index[*x*{#i}] *y*{#i}\n", "carve.index", vec![]),
        (
            "*x*{#i} :index[*x*{#i}] *y*{#i}\n",
            "carve.index",
            vec!["/children/0/children/4"],
        ),
        (
            TERMS,
            "carve.glossary",
            vec!["/children/0/children/2/fallback/0"],
        ),
        (
            TABS,
            "carve.tabs",
            vec!["/children/0/fallback/3/children/0"],
        ),
        (
            TITLE,
            "carve.details",
            vec!["/children/1/fallback/0/children/0/children/0"],
        ),
    ] {
        for name in [
            "renderWithDiagnostics",
            "parseWithDiagnostics",
            "parseWithLayout",
            "lint",
        ] {
            assert_eq!(
                duplicates(name, source, extension, false),
                paths,
                "{name} {source}"
            );
        }
    }
}

#[test]
fn a_duplicate_id_stands_in_the_slot_with_a_renderer() {
    for (source, extension, path) in [
        (INDEX, "carve.index", "/children/0/children/3/slots/term/0"),
        (
            TERMS,
            "carve.glossary",
            "/children/0/children/2/slots/text/0",
        ),
        (
            TABS,
            "carve.tabs",
            "/children/0/slots/tabs/1/slots/body/0/children/0",
        ),
        (TITLE, "carve.details", "/children/1/slots/title/0"),
    ] {
        assert_eq!(
            duplicates("renderWithDiagnostics", source, extension, true),
            [path],
            "{source}"
        );
    }
}

/// A file included twice gives two nodes at one place, which only the include tells apart.
#[test]
fn the_duplicate_ids_of_a_file_included_twice_keep_their_paths() {
    use carve::api::{Carve, RenderOptions, extensions};
    let resolver = std::sync::Arc::new(|request: &carve::include::Request<'_>| {
        let text = b":term[*x*{#i}]\n".to_vec();
        Ok(carve::api::IncludeAnswer::new(
            text,
            request.path.to_string(),
        ))
    });
    let mut opts = RenderOptions::default();
    opts.includes = Some(carve::include::Includes::new(resolver));
    let mut host = Carve::new();
    host.register(extensions::glossary(extensions::GlossaryOptions::default()))
        .unwrap();
    let result = host
        .render_with_diagnostics("*a*{#i}\n\n{{ f.crv }}\n\n{{ f.crv }}\n", &opts)
        .unwrap();
    let paths: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|entry| entry.code.as_str() == "duplicate-id")
        .map(|entry| entry.path.clone().unwrap_or_default())
        .collect();
    assert_eq!(
        paths,
        [1, 2].map(|at| format!("/children/{at}/children/0/children/0/slots/text/0"))
    );
}

/// The title of a rendered details block comes before its body, as in its source.
#[test]
fn a_duplicate_id_in_a_rendered_body_is_the_later_one() {
    use carve::api::{Carve, RenderOptions, extensions};
    let source = "::: details \"*a*{#i}\"\n*b*{#i}\n:::\n";
    let expected = "/children/0/slots/body/0/children/0";
    assert_eq!(
        duplicates("renderWithDiagnostics", source, "carve.details", true),
        [expected]
    );
    let resolver = std::sync::Arc::new(|request: &carve::include::Request<'_>| {
        Ok(carve::api::IncludeAnswer::new(
            b"x\n".to_vec(),
            request.path.to_string(),
        ))
    });
    let mut opts = RenderOptions::default();
    opts.includes = Some(carve::include::Includes::new(resolver));
    let mut host = Carve::new();
    host.register(extensions::details(extensions::DetailsOptions::default()))
        .unwrap();
    let result = host.render_with_diagnostics(source, &opts).unwrap();
    let paths: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|entry| entry.code.as_str() == "duplicate-id")
        .map(|entry| entry.path.as_deref())
        .collect();
    assert_eq!(paths, [Some(expected)]);
}
