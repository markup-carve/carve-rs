//! C2-X-072: an extension registers its members with it, so `renderers` may
//! name a member without listing it (EXT-175, EXT-176).
use carve::api::json::call;
use serde_json::{Value, json};

type Checked = Result<(), Box<dyn std::error::Error>>;

fn render(source: &str, extensions: &[&str], renderers: &[&str]) -> serde_json::Result<Value> {
    let renderers: serde_json::Map<String, Value> = renderers
        .iter()
        .map(|name| ((*name).to_string(), json!("standard")))
        .collect();
    let request = json!({
        "call": "renderWithDiagnostics",
        "source": source,
        "options": {"extensions": extensions, "renderers": renderers},
    });
    serde_json::from_str(&call(&request.to_string()))
}

#[test]
fn a_brought_member_takes_its_standard_renderer() -> Checked {
    for (source, extension, member) in [
        (":term[a]\n", "carve.glossary", "carve.term"),
        (":index[a]\n", "carve.index", "carve.indexTerm"),
        (
            "::: spoiler \"T\"\nx\n:::\n",
            "carve.spoiler",
            "carve.spoilerBlock",
        ),
        (":spoiler[x]\n", "carve.spoilerBlock", "carve.spoiler"),
    ] {
        let listed = render(source, &[extension, member], &[extension, member])?;
        assert!(listed.pointer("/ok/html").is_some(), "{listed}");
        for renderers in [&[extension, member][..], &[member][..]] {
            let brought = render(source, &[extension], renderers)?;
            assert_eq!(brought, listed, "{extension} {renderers:?}");
        }
    }
    Ok(())
}

/// `carve.references` brings `carve.cite` with its matcher, which is claimed once.
#[test]
fn a_member_of_the_citation_bundle_registers_once() -> Checked {
    let source = "a :cite[doe]\n\n::: references\n:: doe\n: Doe 2020.\n:::\n";
    let own = ["carve.references"];
    let whole = render(source, &own, &own)?;
    assert!(whole.pointer("/ok/html").is_some(), "{whole}");
    let both = render(source, &own, &["carve.references", "carve.cite"])?;
    assert_eq!(both, whole);
    let member = render(source, &own, &["carve.cite"])?;
    assert!(member.pointer("/ok/html").is_some(), "{member}");
    Ok(())
}

#[test]
fn a_duplicate_id_in_a_copied_description_is_reported_once() -> Checked {
    let source = "::: glossary\n:: a\n: [x]{#o}\n:: b\n: [y]{#o}\n:::\n";
    let reply = render(
        source,
        &["carve.glossary"],
        &["carve.glossary", "carve.term"],
    )?;
    let found: Vec<_> = reply
        .pointer("/ok/diagnostics")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|d| {
            (
                d["code"].as_str(),
                d.pointer("/range/startOffset").and_then(Value::as_u64),
            )
        })
        .collect();
    assert_eq!(found, [(Some("duplicate-id"), Some(39))], "{reply}");
    Ok(())
}

#[test]
fn a_name_no_enabled_extension_brought_is_refused() -> Checked {
    for (extension, renderer) in [
        ("carve.details", "carve.term"),
        ("carve.glossary", "carve.indexTerm"),
        ("carve.tabs", "carve.tab"),
        ("carve.codeCallouts", "carve.codeCallouts.code"),
        ("carve.glossary", "carve.nothing"),
    ] {
        let reply = render("a\n", &[extension], &[renderer])?;
        assert_eq!(
            reply.pointer("/error/message"),
            Some(&json!(format!(
                "option renderers: {renderer} is not among the enabled extensions"
            ))),
            "{reply}"
        );
    }
    Ok(())
}
