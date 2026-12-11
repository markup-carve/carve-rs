//! C2-X-083 to C2-X-086: the render cases whose host renderers return fixed
//! output, spelled `renderers: { "<name>": { "output": {...}, "trustedRaw"?: true } }`.
use crate::holds;

use carve::api::{
    self, Carve, Channel, Error, Extension, ExtensionDeclaration, Output, RenderContext, Renderer,
};
use holds::{Gate, Holds};
use serde::Deserialize as _;
use serde_json::Value;

/// `(case id, cause)`.
const HELD: Holds = &[(
    "CC-3571",
    "carve#7855 ruling: an output attribute name may start with `_` (C2-X-084); carve-rs line, after carve-js",
)];

/// Whether a case gives a renderer as fixed output.
pub(crate) fn has_fixed_output(case: &Value) -> bool {
    case["options"]["renderers"]
        .as_object()
        .is_some_and(|r| r.values().any(|v| v.get("output").is_some()))
}

struct Fixed(Value);

impl Renderer for Fixed {
    fn render(&self, _: &api::ast::Node, _: &RenderContext<'_>) -> Result<Output, Error> {
        Output::from_value(&self.0)
    }
}

fn host(case: &Value) -> Carve {
    let mut host = Carve::new();
    let declared = case["tree"]["extensions"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    for (name, renderer) in case["options"]["renderers"]
        .as_object()
        .into_iter()
        .flatten()
    {
        let version = declared
            .iter()
            .find(|d| d["name"] == name.as_str())
            .and_then(|d| d["version"].as_str())
            .unwrap_or("1");
        let extension = Extension::new(ExtensionDeclaration::new(name.clone(), version))
            .with_renderer(Channel::Interactive, Fixed(renderer["output"].clone()))
            .with_trusted_raw(renderer["trustedRaw"] == true);
        host.register_extension(extension).expect("registration");
    }
    host
}

#[test]
fn c2_x_083_fixed_renderer_output_cases() {
    let mut gate = Gate::new("fixed renderer output", HELD);
    let text = include_str!("../../spec-conformance/clause-cases.json");
    let mut parser = serde_json::Deserializer::from_str(text);
    parser.disable_recursion_limit();
    let corpus = Value::deserialize(&mut parser).expect("clause corpus");
    let mut seen = 0;
    for case in corpus["cases"].as_array().into_iter().flatten() {
        if !has_fixed_output(case) {
            continue;
        }
        seen += 1;
        let id = case["id"].as_str().unwrap_or("");
        gate.case(id, || {
            let mut options = case["options"].clone();
            options.as_object_mut().map(|o| o.remove("renderers"));
            let mut opts = crate::conformance::options(&options, case.get("files"));
            if let Some(prefix) = options["idPrefix"].as_str() {
                opts.id_prefix = prefix.into();
            }
            let tree =
                api::decode_tree(&case["tree"].to_string(), &api::TreeReadOptions::default())
                    .expect("tree");
            let got = host(case)
                .render_tree_with_diagnostics(&tree, &opts)
                .expect("render");
            let expected = &case["expected"];
            assert_eq!(
                got.html,
                expected["html"].as_str().unwrap_or(""),
                "{id} html"
            );
            let wanted = expected["diagnostics"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            for d in &wanted {
                assert!(
                    got.diagnostics.iter().any(|e| d["code"] == e.code.as_str()
                        && d["channel"].as_str().is_none_or(|c| e.channel == c)
                        && d["severity"].as_str().is_none_or(|s| e.severity == s)),
                    "{id}: expected {d}; got {:?}",
                    got.diagnostics
                );
            }
            if expected["diagnosticsComplete"] == true {
                assert_eq!(
                    got.diagnostics.len(),
                    wanted.len(),
                    "{id}: {:?}",
                    got.diagnostics
                );
            }
        });
    }
    assert!(seen >= 17, "CC-3341 to CC-3357 are in the corpus");
    gate.finish();
}
