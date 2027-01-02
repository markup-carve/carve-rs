//! The `import` entries of the shared corpus (`spec-conformance/`) through
//! `carve::api::import_document`, compared as `conformance.rs` compares
//! trees and records, and the written `carve` source where an entry has one.
use crate::common;
use crate::holds;
use crate::written_source::{conforms, reports_exactly};

use carve::api::{self, Entry, Error, ImportOptions, Imported};
use common::{parse_json, sorted};
use holds::Gate;
use serde_json::{Value, json};

/// `(entry id, checked field)` of the import clause cases held, each with the clause or cause.
const HELD: &[(&str, &str)] = &[
    // carve#8906: a cell that spans rows and columns.
    ("CC-1456", "carve"),
    ("CC-1456", "diagnosticsComplete"),
    // carve#8933: text beside the code of a pre.
    ("CC-9695", "diagnostic:import-structure-repaired"),
    ("CC-9695", "diagnosticsComplete"),
    ("CC-9696", "diagnostic:import-structure-repaired"),
    ("CC-9696", "diagnosticsComplete"),
    ("CC-9698", "carve"),
    ("CC-9698", "children"),
    ("CC-9699", "carve"),
    ("CC-9699", "children"),
    ("CC-9703", "carve"),
    ("CC-9703", "children"),
    ("CC-9703", "diagnostic:import-structure-repaired"),
    ("CC-9703", "diagnosticsComplete"),
    ("CC-9708", "carve"),
    ("CC-9708", "children"),
    ("CC-9709", "carve"),
    ("CC-9709", "children"),
    ("CC-9710", "carve"),
    ("CC-9710", "children"),
    ("CC-9710", "diagnostic:import-structure-repaired"),
    ("CC-9710", "diagnosticsComplete"),
    ("CC-9711", "carve"),
    ("CC-9711", "children"),
    ("CC-9712", "carve"),
    ("CC-9712", "children"),
    ("CC-9712", "diagnostic:import-attribute-dropped"),
    ("CC-9712", "diagnosticsComplete"),
    // carve#8736: a generated import case.
    ("CC-9800", "carve"),
];

/// `(entry id, checked field)` of the import examples held.
const EXAMPLES_HELD: &[(&str, &str)] = &[];

/// The import entries that carry an expected `carve` source.
const WITH_CARVE_CLAUSE: &[&str] = &[
    "CC-907", "CC-1044", "CC-1260", "CC-1419", "CC-1420", "CC-1421", "CC-1422", "CC-1423",
    "CC-1424", "CC-1425", "CC-1426", "CC-1427", "CC-1428", "CC-1429", "CC-1430", "CC-1431",
    "CC-1432", "CC-1433", "CC-1434", "CC-1450", "CC-1451", "CC-1452", "CC-1453", "CC-1454",
    "CC-1455", "CC-1456", "CC-1525", "CC-1526", "CC-1527", "CC-1528", "CC-1529", "CC-1530",
    "CC-2010", "CC-2011", "CC-2046", "CC-2047", "CC-2048", "CC-2049", "CC-2050", "CC-2051",
    "CC-2052", "CC-2053", "CC-2054", "CC-2055", "CC-2056", "CC-2057", "CC-2058", "CC-2059",
    "CC-2060", "CC-2061", "CC-2062", "CC-2063", "CC-2064", "CC-2073", "CC-2074", "CC-2075",
    "CC-2076", "CC-2077", "CC-2078", "CC-2100", "CC-2101", "CC-2102", "CC-2103", "CC-2104",
    "CC-2107", "CC-2108", "CC-2109", "CC-2110", "CC-2149", "CC-2150", "CC-2151", "CC-2152",
    "CC-2153", "CC-2156", "CC-2159", "CC-2160", "CC-2161", "CC-2162", "CC-2163", "CC-2167",
    "CC-2168", "CC-2169", "CC-2170", "CC-2171", "CC-2177", "CC-2178", "CC-2179", "CC-2180",
    "CC-2181", "CC-2182", "CC-2183", "CC-2184", "CC-2197", "CC-2198", "CC-2199", "CC-2200",
    "CC-2201", "CC-2202", "CC-2203", "CC-2204", "CC-2207", "CC-2208", "CC-2209", "CC-2220",
    "CC-2229", "CC-2230", "CC-2231", "CC-2232", "CC-2233", "CC-2234", "CC-2235", "CC-2236",
    "CC-2244", "CC-2245", "CC-2250", "CC-2252", "CC-2253", "CC-2254", "CC-2255", "CC-2256",
    "CC-2257", "CC-2394", "CC-2433", "CC-2434", "CC-2435", "CC-2436", "CC-2439", "CC-2441",
    "CC-2443", "CC-2446", "CC-2449", "CC-2450", "CC-2451", "CC-2452", "CC-2453", "CC-2494",
    "CC-2518", "CC-2520", "CC-2523", "CC-2524", "CC-2525", "CC-2526", "CC-2558", "CC-2559",
    "CC-2560", "CC-2600", "CC-2610", "CC-2611", "CC-2612", "CC-2613", "CC-2614", "CC-2615",
    "CC-2616", "CC-2638", "CC-2639", "CC-2641", "CC-2642", "CC-2643", "CC-2644", "CC-2645",
    "CC-2646", "CC-2648", "CC-2649", "CC-2660", "CC-2661", "CC-2662", "CC-2663", "CC-2664",
    "CC-2665", "CC-2666", "CC-2667", "CC-2668", "CC-2676", "CC-2679", "CC-2680", "CC-2681",
    "CC-2682", "CC-2705", "CC-2721", "CC-2731", "CC-2732", "CC-2736", "CC-2737", "CC-2738",
    "CC-2739", "CC-2740", "CC-2741", "CC-2742", "CC-2743", "CC-2744", "CC-2748", "CC-2749",
    "CC-2750", "CC-2754", "CC-2755", "CC-2756", "CC-2757", "CC-2758", "CC-2764", "CC-2765",
    "CC-2766", "CC-2768", "CC-2769", "CC-2770", "CC-2771", "CC-2772", "CC-2774", "CC-2777",
    "CC-2778", "CC-2781", "CC-2782", "CC-2783", "CC-2784", "CC-2785", "CC-2786", "CC-2787",
    "CC-2788", "CC-2789", "CC-2790", "CC-2791", "CC-2792", "CC-2793", "CC-2796", "CC-2797",
    "CC-2798", "CC-2799", "CC-2815", "CC-2821", "CC-2822", "CC-2823", "CC-2827", "CC-2828",
    "CC-2829", "CC-2830", "CC-2831", "CC-2832", "CC-2833", "CC-2834", "CC-2835", "CC-2836",
    "CC-2837", "CC-2839", "CC-2840", "CC-2841", "CC-2844", "CC-2845", "CC-2846", "CC-2847",
    "CC-2848", "CC-2849", "CC-2850", "CC-2851", "CC-2862", "CC-2863", "CC-2864", "CC-2865",
    "CC-2866", "CC-2867", "CC-2868", "CC-2869", "CC-2876", "CC-2880", "CC-2881", "CC-2882",
    "CC-2883", "CC-2884", "CC-2885", "CC-2886", "CC-2887", "CC-2888", "CC-2889", "CC-2890",
    "CC-2891", "CC-2892", "CC-2893", "CC-2894", "CC-2895", "CC-2896", "CC-2897", "CC-2898",
    "CC-2906", "CC-2907", "CC-2908", "CC-2909", "CC-2910", "CC-2911", "CC-2912", "CC-2913",
    "CC-2914", "CC-2915", "CC-2916", "CC-2917", "CC-2922", "CC-2923", "CC-2924", "CC-2925",
    "CC-2926", "CC-2927", "CC-2928", "CC-2934", "CC-2935", "CC-2936", "CC-2948", "CC-2949",
    "CC-2950", "CC-2951", "CC-2979", "CC-2980", "CC-2981", "CC-3281", "CC-3282", "CC-3283",
    "CC-3284", "CC-3285", "CC-3286", "CC-3287", "CC-3535", "CC-3536", "CC-3539", "CC-3540",
    "CC-3541", "CC-3570", "CC-8103", "CC-8128", "CC-8129", "CC-8130", "CC-8131", "CC-8132",
    "CC-8133", "CC-8134", "CC-8135", "CC-8138", "CC-8181", "CC-8183", "CC-8185", "CC-8186",
    "CC-8198", "CC-8200", "CC-8202", "CC-8204", "CC-8206", "CC-8300", "CC-8305", "CC-8306",
    "CC-8307", "CC-8308", "CC-8309", "CC-8310", "CC-8311", "CC-8325", "CC-8326", "CC-8328",
    "CC-8329", "CC-8445", "CC-8480", "CC-8491", "CC-8492", "CC-8493", "CC-8494", "CC-8495",
    "CC-8496", "CC-8497", "CC-8582", "CC-8583", "CC-8584", "CC-8585", "CC-8586", "CC-8587",
    "CC-8620", "CC-8677", "CC-8748", "CC-8749", "CC-8750", "CC-8751", "CC-8752", "CC-8753",
    "CC-8754", "CC-8755", "CC-8756", "CC-8757", "CC-8758", "CC-8759", "CC-8760", "CC-8761",
    "CC-8762", "CC-8763", "CC-8764", "CC-8765", "CC-8775", "CC-8776", "CC-8777", "CC-8836",
    "CC-8837", "CC-8838", "CC-8839", "CC-8840", "CC-8841", "CC-8917", "CC-8918", "CC-8919",
    "CC-8920", "CC-8921", "CC-8922", "CC-8923", "CC-8924", "CC-8925", "CC-8926", "CC-8979",
    "CC-9005", "CC-9006", "CC-9007", "CC-9008", "CC-9010", "CC-9032", "CC-9033", "CC-9046",
    "CC-9057", "CC-9058", "CC-9059", "CC-9102", "CC-9144", "CC-9189", "CC-9190", "CC-9191",
    "CC-9210", "CC-9211", "CC-9213", "CC-9215", "CC-9216", "CC-9301", "CC-9302", "CC-9303",
    "CC-9695", "CC-9696", "CC-9697", "CC-9698", "CC-9699", "CC-9703", "CC-9704", "CC-9705",
    "CC-9708", "CC-9709", "CC-9710", "CC-9711", "CC-9712", "CC-9800",
];

fn load(name: &str) -> Value {
    let path = format!("{}/spec-conformance/{name}", env!("CARGO_MANIFEST_DIR"));
    parse_json(&std::fs::read_to_string(path).unwrap_or_default())
}

fn options(v: &Value) -> Result<ImportOptions, Error> {
    // C2-M-102: an unknown adapter is an option error before the import starts.
    if let Some(name) = v["adapter"].as_str() {
        ImportOptions::from_json(Some(&json!({"from": "html", "adapter": name})))?;
    }
    // C2-H-204, C2-H-205: the loss options are read and refused as at the JSON boundary.
    let mut loss = json!({"from": "html"});
    for key in ["allowLosses", "maxLosses"] {
        if let Some(value) = v.get(key) {
            loss[key] = value.clone();
        }
    }
    let loss = ImportOptions::from_json(Some(&loss))?;
    Ok({
        let mut value = ImportOptions::default();
        value.allow_losses = loss.allow_losses;
        value.max_losses = loss.max_losses;
        value.raw_html = v["rawHtml"].as_bool().unwrap_or(false);
        value.strict_losses = v["strictLosses"].as_bool().unwrap_or(false);
        value.adapter = v["adapter"]
            .as_str()
            .and_then(|s: &str| s.parse::<api::ImportAdapter>().ok())
            .unwrap_or_default();
        value.list_table = v["listTable"].as_bool().unwrap_or(false);
        value.math = v["math"].as_bool().unwrap_or(false);
        value.max_depth = v["maxDepth"].as_u64().and_then(|n| usize::try_from(n).ok());
        value.labels = v["labels"].as_object().map(|map| {
            let mut labels = carve::api::Labels::default();
            for (k, v) in map {
                let _ = labels.set(k, v.as_str().unwrap_or_default());
            }
            labels
        });
        value
    })
}

/// C2-T-019: LINE counts line feeds from 1, COLUMN the code points of the line.
fn line_column(input: &str, offset: usize) -> (u64, u64) {
    let before = input.get(..offset).unwrap_or(input);
    let line = before.matches('\n').count() as u64 + 1;
    let start = before.rfind('\n').map_or(0, |i| i + 1);
    let column = before.get(start..).unwrap_or("").chars().count() as u64 + 1;
    (line, column)
}

fn agrees(want: &Value, got: &Entry, input: &str) -> bool {
    let code = want.as_str().or_else(|| want["code"].as_str());
    let at = got.range.map(|r| line_column(input, r.start_offset));
    code == Some(got.code.as_str())
        && want["channel"]
            .as_str()
            .is_none_or(|v| v == got.channel.as_str())
        && want["severity"]
            .as_str()
            .is_none_or(|v| v == got.severity.as_str())
        && want["line"]
            .as_u64()
            .is_none_or(|v| at.is_some_and(|a| a.0 == v))
        && want["column"]
            .as_u64()
            .is_none_or(|v| at.is_some_and(|a| a.1 == v))
}

fn children(imported: &Imported) -> Value {
    parse_json(&api::encode_tree_with(&imported.tree, {
        let mut value = api::EncodeOptions::default();
        value.positions = false;
        value
    }))["children"]
        .clone()
}

/// The stated fields that [`agrees`] leaves out.
fn agrees_in_place(want: &Value, got: &Entry, input: &str) -> bool {
    let end = got.range.map(|r| line_column(input, r.end_offset));
    let same_text =
        |key: &str, got: Option<&str>| want[key].as_str().is_none_or(|v| got == Some(v));
    let same_number = |want: &Value, got: Option<u64>| want.as_u64().is_none_or(|v| got == Some(v));
    let offset = |n: Option<usize>| n.and_then(|n| u64::try_from(n).ok());
    same_text("path", got.path.as_deref())
        && same_text("foreignType", got.foreign_type.as_deref())
        && same_number(&want["endLine"], end.map(|e| e.0))
        && same_number(&want["endColumn"], end.map(|e| e.1))
        && same_number(
            &want["range"]["startOffset"],
            offset(got.range.map(|r| r.start_offset)),
        )
        && same_number(
            &want["range"]["endOffset"],
            offset(got.range.map(|r| r.end_offset)),
        )
}

/// A case with a complete record allows no entry beyond the stated ones.
fn check_complete(run: &mut Gate, id: &str, html: &str, got: &[Entry], expected: &Value) {
    if expected["diagnosticsComplete"] != true {
        return;
    }
    let stated = expected["diagnostics"].as_array();
    let stated = stated.map_or(&[][..], Vec::as_slice);
    let complete = reports_exactly(got, stated, |want, entry| {
        agrees(want, entry, html) && agrees_in_place(want, entry, html)
    });
    run.check_field(id, "diagnosticsComplete", complete, || {
        format!("{html}\nexpected exactly {stated:?}; got {got:?}")
    });
}

fn check_entry(
    run: &mut Gate,
    id: &str,
    html: &str,
    options_value: &Value,
    host: &Value,
    expected: &Value,
) {
    let opts = options(options_value);
    // C2-M-114: `maxNodes` takes the caller node budget path.
    let budget = options_value["maxNodes"]
        .as_u64()
        .and_then(|n| usize::try_from(n).ok());
    let limits = carve::snippet::Limits {
        derived: host["limits"]["derivedTextBytes"]
            .as_u64()
            .and_then(|n| usize::try_from(n).ok()),
        ..Default::default()
    };
    let result = carve::snippet::with_limits(limits, || {
        opts.and_then(|mut opts| {
            opts.max_nodes = budget;
            api::import_document(html, &opts)
        })
    });
    if let Some(want) = expected.get("refusal") {
        let name = want["error"].as_str().unwrap_or("");
        let got = result.as_ref().err().map(Error::spec_name);
        let path_ok = want["path"]
            .as_str()
            .is_none_or(|path| result.as_ref().err().and_then(Error::path) == Some(path));
        run.check_field(id, "refusal", got == Some(name) && path_ok, || {
            format!(
                "expected {name} at {}; got {:?}",
                want["path"],
                result.as_ref().err()
            )
        });
        return;
    }
    let imported = match result {
        Ok(i) => i,
        Err(e) => {
            run.check_field(id, "imported", false, || format!("refused: {e}"));
            return;
        }
    };
    if let Some(want) = expected.get("children") {
        let got = children(&imported);
        let (want, got) = (sorted(want), sorted(&got));
        run.check_field(id, "children", want == got, || {
            format!("{html}\n--- expected\n{want}\n--- got\n{got}")
        });
    }
    // The shared oracle of the import writer: the source `import_document` writes.
    if let Some(want) = expected["carve"].as_str() {
        let stated = expected["diagnostics"]
            .as_array()
            .map_or(&[][..], Vec::as_slice);
        let same_losses = reports_exactly(&imported.diagnostics, stated, |d, g| {
            agrees(d, g, html)
                && d["path"]
                    .as_str()
                    .is_none_or(|path| g.path.as_deref() == Some(path))
        });
        let options = api::FormatOptions::default();
        let ok = conforms(want, &imported.source, same_losses, &options);
        run.check_field(id, "carve", ok, || {
            format!("{html}\n--- expected\n{want}\n--- got\n{}", imported.source)
        });
    }
    for d in expected["diagnostics"].as_array().into_iter().flatten() {
        let code = d.as_str().or_else(|| d["code"].as_str()).unwrap_or("");
        run.check_field(
            id,
            &format!("diagnostic:{code}"),
            imported.diagnostics.iter().any(|g| agrees(d, g, html)),
            || format!("{html}\nexpected {d}; got {:?}", imported.diagnostics),
        );
    }
    check_complete(run, id, html, &imported.diagnostics, expected);
    for code in expected["notReported"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        run.check_field(
            id,
            &format!("notReported:{code}"),
            !imported.diagnostics.iter().any(|g| g.code == code),
            || format!("{html}\nunexpected {code}; got {:?}", imported.diagnostics),
        );
    }
}

#[test]
fn c2_m_import_clause_cases() {
    let corpus = parse_json(include_str!(concat!(env!("OUT_DIR"), "/clause_cases.json")));
    let mut run = Gate::by_field("import-clause-cases", HELD);
    let mut with_carve = Vec::new();
    for c in corpus["cases"].as_array().into_iter().flatten() {
        if c["kind"] != "import" {
            continue;
        }
        let id = c["id"].as_str().unwrap_or("");
        if c["expected"].get("carve").is_some() {
            with_carve.push(id.to_string());
        }
        let html = c["html"].as_str().unwrap_or("");
        check_entry(
            &mut run,
            id,
            html,
            &c["options"],
            &c["host"],
            &c["expected"],
        );
    }
    println!("clause cases expecting carve source: {with_carve:?}");
    assert_eq!(with_carve, WITH_CARVE_CLAUSE);
    run.finish();
}

#[test]
fn c2_m_import_examples() {
    let corpus = load("examples.json");
    let mut run = Gate::by_field("import-examples", EXAMPLES_HELD);
    let mut with_carve = 0;
    for e in corpus["examples"].as_array().into_iter().flatten() {
        if e["kind"] != "import" {
            continue;
        }
        let id = e["id"].as_str().unwrap_or("");
        if e["expected"].get("carve").is_some() {
            with_carve += 1;
        }
        let html = e["html"].as_str().unwrap_or("");
        check_entry(
            &mut run,
            id,
            html,
            &e["options"],
            &e["host"],
            &e["expected"],
        );
    }
    println!("examples expecting carve source: {with_carve}");
    run.finish();
}

#[test]
fn c2_m_082_strict_losses_is_a_render_error() {
    let strict = {
        let mut value = ImportOptions::default();
        value.strict_losses = true;
        value
    };
    let err = api::import_document("<p onclick=\"x()\">a</p>", &strict).unwrap_err();
    assert!(
        matches!(&err, Error::Render { diagnostics, .. } if diagnostics.iter().map(|e| e.code.as_str()).eq(["import-attribute-dropped"]))
    );
    assert_eq!(err.category(), "render-loss");
    assert!(api::import_document("<p>a</p>", &strict).is_ok());
}

#[test]
fn c2_m_081_entries_carry_byte_ranges_and_foreign_types() {
    let html = "<p>\u{e9}</p>\n<p onclick=\"go()\">b</p>";
    let out = api::import_document(html, &ImportOptions::default()).unwrap();
    let entry = &out.diagnostics[0];
    assert_eq!(entry.foreign_type.as_deref(), Some("p"));
    let range = entry.range.unwrap();
    assert_eq!(
        &html[range.start_offset..range.end_offset],
        "<p onclick=\"go()\">b</p>"
    );
}

#[test]
fn c2_m_006_deep_input_is_refused() {
    let html = format!("{}a{}", "<div>".repeat(700), "</div>".repeat(700));
    let err = api::import_document(&html, &ImportOptions::default()).unwrap_err();
    assert_eq!(err.spec_name(), "ImportInputError");
    assert_eq!(err.category(), "import-input-invalid");
}

#[test]
fn import_options_from_json() {
    let ok = ImportOptions::from_json(Some(&json!({"from": "html", "rawHtml": true}))).unwrap();
    assert!(ok.raw_html && !ok.strict_losses);
    for bad in [
        None,
        Some(json!({})),
        Some(json!({"from": 1})),
        Some(json!({"from": "html", "rawHtml": "yes"})),
        Some(json!({"from": "html", "strictLosses": 1})),
        Some(json!({"from": "html", "profile": "article"})),
        Some(json!("html")),
    ] {
        let err = ImportOptions::from_json(bad.as_ref()).unwrap_err();
        assert!(matches!(err, Error::Option { .. }), "{bad:?}: {err}");
        assert_eq!(err.category(), "usage");
    }
}
