//! `allowLosses` and `maxLosses` of the importer (CC-1260, CC-1261) and the
//! `path` of an error on the JSON boundary (CC-507, C2-A-167).

use crate::holds;

use carve::api::{self, ImportOptions, LossOptions, json::call};
use holds::{Gate, Holds};
use serde_json::{Value, json};

fn reply(request: &Value) -> Value {
    serde_json::from_str(&call(&request.to_string())).unwrap()
}

fn corpus() -> Value {
    let path = format!(
        "{}/spec-conformance/clause-cases.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(path).unwrap();
    let mut de = serde_json::Deserializer::from_str(&text);
    de.disable_recursion_limit();
    serde::Deserialize::deserialize(&mut de).unwrap()
}

#[test]
fn cc_1260_an_allowed_code_fails_no_strict_import() {
    let r = reply(&json!({
        "call": "importDocument", "from": "html", "source": "<p>a<wbr>b</p>",
        "options": {"allowLosses": ["import-element-dropped"], "strictLosses": true},
    }));
    assert_eq!(r["ok"]["source"], "ab\n");
    assert_eq!(r["ok"]["diagnostics"], json!([]));
    let strict = reply(&json!({
        "call": "importDocument", "from": "html", "source": "<p>a<wbr>b</p>",
        "options": {"strictLosses": true},
    }));
    assert_eq!(strict["error"]["name"], "CarveRenderError");
}

#[test]
fn cc_1261_max_losses_caps_the_import_record() {
    let r = reply(&json!({
        "call": "importDocument", "from": "html", "source": "<p>a<wbr>b<wbr>c</p>",
        "options": {"maxLosses": 1},
    }));
    let codes: Vec<&str> = r["ok"]["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["code"].as_str().unwrap())
        .collect();
    assert_eq!(codes, ["import-element-dropped"]);
    assert_eq!(r["ok"]["suppressedDiagnostics"], 1);
}

#[test]
fn loss_options_in_rust() {
    let limits = {
        let mut value = LossOptions::default();
        value.max_losses = 0;
        value
    };
    let mut options = ImportOptions::default();
    options.max_losses = limits.max_losses;
    let imported = api::Carve::default()
        .import_document("<p>a<wbr>b</p>", &options)
        .unwrap();
    assert_eq!(imported.diagnostics.len(), 0);
    assert_eq!(imported.suppressed_diagnostics, 1);
    assert_eq!(LossOptions::default().max_losses, 100);
}

#[test]
fn cc_507_an_option_error_names_its_path() {
    let r = reply(&json!({"call": "format", "source": "a\n", "options": {"profile": "comment"}}));
    assert_eq!(r["error"]["name"], "CarveOptionError");
    assert_eq!(r["error"]["path"], "/profile");
}

/// C2-A-167: an error that names the node at `path` or a field below it agrees.
/// `(case id, cause)`.
const HELD: Holds = &[];

#[test]
fn c2_a_167_refusal_paths_of_the_clause_cases() {
    let mut gate = Gate::new("refusal paths", HELD);
    let calls = [
        ("parse", "parseWithDiagnostics"),
        ("render", "renderWithDiagnostics"),
        ("format", "formatWithDiagnostics"),
        ("tree", "validateTree"),
    ];
    let mut checked = 0;
    for c in corpus()["cases"].as_array().unwrap() {
        let Some(want) = c["expected"].get("refusal") else {
            continue;
        };
        let kind = c["kind"].as_str().unwrap_or("render");
        // C2-T-005 maps render cases to the diagnostic call. Older pinned cases
        // that expect a strict render-loss refusal describe the source-only call.
        if kind == "render"
            && c["options"]["strictLosses"] == true
            && want["error"] == "CarveRenderError"
        {
            continue;
        }
        let Some((_, name)) = calls.iter().find(|(k, _)| *k == kind) else {
            continue;
        };
        if c.get("files").is_some() || c.get("host").is_some() || c.get("json").is_some() {
            continue;
        }
        checked += 1;
        let id = c["id"].as_str().unwrap_or("");
        gate.case(id, || {
            let mut request = json!({"call": name, "options": c["options"]});
            if let Some(annotations) = c.get("annotations") {
                request["annotations"] = annotations.clone();
            }
            match c.get("tree") {
                Some(tree) => request["tree"] = tree.clone(),
                None => request["source"] = c["input"].clone(),
            }
            let error = reply(&request)["error"].clone();
            assert_eq!(error["name"], want["error"], "{}: {error}", c["id"]);
            if let Some(path) = want["path"].as_str() {
                let got = error["path"].as_str().unwrap_or("<none>");
                assert!(
                    got == path || got.starts_with(&format!("{path}/")),
                    "{}: want {path}, got {got}",
                    c["id"]
                );
            }
        });
    }
    gate.finish();
    assert!(checked >= 20, "{checked}");
}

/// carve#7732, C2-H-204: the typed fields refuse a code outside the render-loss
/// channel as the JSON boundary does, for the render and every import format.
#[test]
fn typed_allow_losses_refuse_a_code_outside_the_render_loss_channel() {
    let refused = |result: Result<(), api::Error>| {
        assert!(
            matches!(result, Err(api::Error::Option { ref option, .. }) if option == "allowLosses"),
            "{result:?}"
        );
    };
    for code in ["no-such-code", "markdown-strong-double-star"] {
        let mut render = api::Options::default();
        render.allow_losses = vec![code.into()];
        refused(api::render("[a](javascript:x)\n", &render).map(drop));
        refused(api::render_with_diagnostics("a\n", &render).map(drop));
        let tree = api::parse("a\n", &api::Options::default()).unwrap();
        refused(api::render_tree(&tree, &render).map(drop));
        for from in [
            api::ImportFormat::Html,
            api::ImportFormat::Bbcode,
            api::ImportFormat::Gfm,
        ] {
            let mut import = ImportOptions::default();
            import.from = from;
            import.allow_losses = vec![code.into()];
            refused(api::import_document("<p>a<wbr>b</p>", &import).map(drop));
        }
        let mut limits = LossOptions::default();
        limits.allow_losses = vec![code.into()];
        refused(
            api::Carve::default()
                .import_from(
                    "a",
                    api::ImportFormat::Djot,
                    &ImportOptions::default(),
                    &limits,
                )
                .map(drop),
        );
    }
    let mut ok = ImportOptions::default();
    ok.allow_losses = vec!["import-element-dropped".into()];
    assert_eq!(
        api::import_document("<p>a<wbr>b</p>", &ok).unwrap().source,
        "ab\n"
    );
}
