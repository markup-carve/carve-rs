//! C2-X-091: the standard extension `carve.tableChart` draws a chart from a pipe table.

use carve::api::extensions::{
    self, Bundle, ChartTable, DiagramBuilder, PresetOptions, TableChartOptions,
};
use carve::api::{
    self, Carve, DiagnosticCode, DocumentTransform, Error, Extension, ExtensionDeclaration, Mode,
    Profile, RenderOptions, RenderResult, Tree,
};
use carve::export::{self, ExportOptions};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

const SALES: &str = "{#sales chart=bar}\n|= Quarter |= North |= South |\n| Q1 | 120 | 98 |\n| Q2 | 135 | 104 |\n^ Sales by region\n";
const CONFIG: &str = r#"{"type":"bar","data":{"labels":["Q1","Q2"],"datasets":[{"label":"North","data":[120,135]},{"label":"South","data":[98,104]}]}}"#;
const KEPT: &str = "carve.tableChart kept the table without a chart: ";
const LOSS: DiagnosticCode = DiagnosticCode::ExtensionFallbackRendered;

fn table(attributes: &str, value: &str) -> String {
    format!("{{{attributes}}}\n|= a |= b |\n| x | {value} |\n")
}

fn indented(text: &str, by: &str) -> String {
    text.trim_end().replace('\n', &format!("\n{by}"))
}

fn options(change: impl FnOnce(&mut RenderOptions)) -> RenderOptions {
    let mut options = RenderOptions::default();
    change(&mut options);
    options
}

fn is_static() -> RenderOptions {
    options(|o| o.mode = Mode::Static)
}

fn chart_options(change: impl FnOnce(&mut TableChartOptions)) -> TableChartOptions {
    let mut options = TableChartOptions::default();
    change(&mut options);
    options
}

fn host(options: TableChartOptions) -> Carve {
    with([extensions::table_chart(options)])
}

fn with<const N: usize>(bundles: [Bundle; N]) -> Carve {
    let mut carve = Carve::new();
    carve.register(Bundle::merge(bundles)).unwrap();
    carve
}

fn run_with(source: &str, more: &RenderOptions) -> RenderResult {
    host(TableChartOptions::default())
        .render_with_diagnostics(source, more)
        .unwrap()
}

fn run(source: &str) -> RenderResult {
    run_with(source, &RenderOptions::default())
}

fn core(source: &str, more: &RenderOptions) -> String {
    api::render(source, more).unwrap()
}

fn codes(result: &RenderResult) -> Vec<&str> {
    result.diagnostics.iter().map(|d| d.code.as_str()).collect()
}

/// The configurations as a page script reads them.
fn configs(html: &str) -> Vec<Value> {
    html.split("<script type=\"application/json\">")
        .skip(1)
        .map(|rest| serde_json::from_str(rest.split("</script>").next().unwrap()).unwrap())
        .collect()
}

#[test]
fn the_cases_of_the_specification() {
    let data: Value = serde_json::from_str(include_str!("../data/table_chart_cases.json")).unwrap();
    let cases = data["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 19);
    for case in cases {
        let more = options(|o| {
            if case["mode"] == "static" {
                o.mode = Mode::Static;
            }
        });
        let result = run_with(case["input"].as_str().unwrap(), &more);
        assert_eq!(json!(result.html), case["html"], "{}", case["id"]);
        assert_eq!(json!(codes(&result)), case["diagnostics"], "{}", case["id"]);
    }
}

#[test]
fn the_marker_is_that_of_the_chart_fence() {
    let fence = with([extensions::chart({
        let mut options = PresetOptions::default();
        options.label = Some("Sales by region".into());
        options
    })]);
    let fence = fence
        .render(
            format!("```chart\n{CONFIG}\n```\n").as_str(),
            &RenderOptions::default(),
        )
        .unwrap();
    assert!(run(SALES).html.contains(&fence), "{fence}");
}

#[test]
fn each_type_is_drawn_with_the_digits_as_written() {
    for kind in ["bar", "line", "pie"] {
        let result = run(&format!(
            "{{chart={kind}}}\n|= a |= b |\n| x | 1200 |\n| y | -3 |\n| z | 12345678901234567890.10 |\n"
        ));
        assert!(result.diagnostics.is_empty());
        let config = format!(
            r#"{{"type":"{kind}","data":{{"labels":["x","y","z"],"datasets":[{{"label":"b","data":[1200,-3,12345678901234567890.10]}}]}}}}"#
        );
        assert!(result.html.contains(&config), "{}", result.html);
    }
}

#[test]
fn the_rows_of_the_foot_are_no_data() {
    let html = run("{chart=bar footer-rows=1}\n|= a |= b |\n| x | 1 |\n| sum | n |\n").html;
    assert_eq!(configs(&html)[0]["data"]["labels"], json!(["x"]));
    assert!(html.contains("<tfoot>"));
}

#[test]
fn the_table_stands_in_details_on_request() {
    let closed = host(chart_options(|o| o.table = ChartTable::Details));
    let html = closed.render(SALES, &RenderOptions::default()).unwrap();
    let expected = "</div>\n  <details>\n    <summary>Data table</summary>\n    <table chart=\"bar\">\n      <thead>\n";
    assert!(html.contains(expected), "{html}");
    assert!(
        html.ends_with("\n    </table>\n  </details>\n</figure>"),
        "{html}"
    );
    let open = host(chart_options(|o| {
        o.table = ChartTable::Details;
        o.summary = Some("Zahlen & <b>".into());
        o.build = Some(DiagramBuilder::new(|_| Ok("<svg></svg>".into())));
    }));
    let html = open.render(SALES, &is_static()).unwrap();
    let expected = "<details open>\n    <summary>Zahlen &amp; &lt;b&gt;</summary>";
    assert!(html.contains(expected), "{html}");
}

fn in_containers(value: &str) -> String {
    let inner = table("chart=line", value);
    format!(
        "{}\n> {}\n\n- x\n\n  {}\n\n::: details \"D\"\n{inner}:::\n\nA[^n]\n\n[^n]: t\n\n  {}\n",
        table("chart=bar", value),
        indented(&inner, "> "),
        indented(&inner, "  "),
        indented(&inner, "  "),
    )
}

#[test]
fn charts_are_drawn_in_containers_notes_and_slots() {
    let carve = with([
        extensions::details(extensions::DetailsOptions::default()),
        extensions::table_chart(TableChartOptions::default()),
    ]);
    let result = carve
        .render_with_diagnostics(in_containers("2").as_str(), &RenderOptions::default())
        .unwrap();
    assert!(result.diagnostics.is_empty());
    let kinds: Vec<Value> = configs(&result.html)
        .into_iter()
        .map(|config| config["type"].clone())
        .collect();
    assert_eq!(json!(kinds), json!(["bar", "line", "line", "line", "line"]));
    let quoted = "<blockquote>\n  <figure class=\"chart-figure\">\n    <div class=\"chart\"";
    assert!(result.html.contains(quoted), "{}", result.html);
}

#[test]
fn a_kept_table_in_a_container_is_the_core_table() {
    let source = in_containers("no");
    let result = run(&source);
    assert_eq!(result.html, core(&source, &RenderOptions::default()));
    assert_eq!(codes(&result), [LOSS.as_str(); 5]);
}

#[test]
fn the_value_of_a_snippet_use_is_a_number() {
    let source = format!("{{$n}}: 5\n\n{}", table("chart=bar", "{{ $n }}"));
    for roundtrip in [false, true] {
        let html = run_with(&source, &options(|o| o.roundtrip = roundtrip)).html;
        assert_eq!(configs(&html)[0]["data"]["datasets"][0]["data"], json!([5]));
        assert_eq!(
            html.contains("data-carve-snippet=\"1:inline:$n\""),
            roundtrip
        );
    }
}

const NUMBERED: &str = "See </#a> and </#b>.\n\n> {#a .wide chart=bar lang=fr}\n> |= a |= b |\n> | x | 1 |\n> ^ Table #: One *b*[^n]\n\n{#b chart=pie}\n|= a |= b |\n| x | 1 |\n^ Table #: Two\n\n{#c}\n| x |\n^ Table #: Three\n\n[^n]: note\n";

#[test]
fn numbers_links_and_notes_stay_and_each_id_stands_once() {
    let result = run(NUMBERED);
    assert!(result.diagnostics.is_empty());
    for part in [
        "See <a href=\"#a\">Table 1</a> and <a href=\"#b\">Table 2</a>.",
        "<figcaption>Table 1: One <strong>b</strong><a id=\"fnref1\"",
        "aria-label=\"Table 1: One b\"",
        "<caption>Table 3: Three</caption>",
        "<figure id=\"a\" class=\"chart-figure\" lang=\"fr\">",
        "<table class=\"wide\" chart=\"bar\">",
    ] {
        assert!(result.html.contains(part), "{part}: {}", result.html);
    }
    let ids: Vec<&str> = result
        .html
        .split(" id=\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .collect();
    assert_eq!(ids, ["a", "fnref1", "b", "c", "fn1"]);
    let prefixed = run_with(NUMBERED, &options(|o| o.id_prefix = "u-".into())).html;
    assert!(prefixed.contains("<figure id=\"u-a\""));
    assert!(prefixed.contains("href=\"#u-a\""));
}

#[test]
fn an_include_keeps_its_ids_and_names_the_file_of_a_refused_cell() {
    let text = format!(
        "{}^ Table #: I\n\n{}",
        table("#i chart=bar", "1"),
        table("chart=bar", "bad")
    );
    let included = text.clone();
    let more = options(|o| {
        o.includes = Some(carve::include::Includes::new(Arc::new(
            move |_: &carve::include::Request<'_>| {
                let bytes = included.as_bytes().to_vec();
                Ok(carve::include::IncludeAnswer::new(bytes, "x.crv"))
            },
        )));
    });
    let result = run_with("See </#i>\n\n{{ x.crv }}\n", &more);
    let figure = "<figure id=\"i\" class=\"chart-figure\">\n  <figcaption>Table 1: I</figcaption>";
    assert!(result.html.contains("<a href=\"#i\">Table 1</a>"));
    assert!(result.html.contains(figure), "{}", result.html);
    let [report] = &result.diagnostics[..] else {
        panic!("{:?}", result.diagnostics)
    };
    assert_eq!(report.file.as_deref(), Some("x.crv"));
    let site = report.included_by[0].range;
    assert_eq!((site.start_offset, site.end_offset), (11, 22));
    let range = report.range.unwrap();
    assert!(text[range.start_offset..range.end_offset].contains("bad"));
}

#[test]
fn a_kept_table_is_the_core_table_with_the_reason_and_the_place() {
    let kinds = "the chart type is not one of bar, line, pie";
    let number = "row 2, column 2 is not a plain number";
    let two = "|= a |= b |\n";
    let three = "|= a |= b |= c |\n";
    let cases = [
        (
            format!("{{chart=radar}}\n{two}| x | 1 |\n"),
            kinds,
            "{chart=radar}",
        ),
        (format!("{{chart}}\n{two}| x | 1 |\n"), kinds, "{chart}"),
        (table("chart=bar", "many"), number, " many "),
        (table("chart=bar", "1,200"), number, " 1,200 "),
        (table("chart=bar", "12 %"), number, " 12 % "),
        (table("chart=bar", "007"), number, " 007 "),
        (table("chart=bar", "1e3"), number, " 1e3 "),
        (table("chart=bar", "+1"), number, " +1 "),
        (table("chart=bar", "1."), number, " 1. "),
        (table("chart=bar", "*1*"), number, " *1* "),
        (table("chart=bar", "{-1-}{+2+}"), number, " {-1-}{+2+} "),
        (
            format!("{{chart=bar}}\n{three}| x | 1 | 2 |\n| y |  | 3 |\n"),
            "row 3, column 2 is empty",
            " ",
        ),
        (
            format!("{{chart=bar}}\n{three}| x | 7 | < |\n"),
            "row 2, column 2 is a merged cell",
            " 7 ",
        ),
        (
            format!("{{chart=bar}}\n{two}| x | 1 |\n| ^ | 2 |\n"),
            "row 2, column 1 is a merged cell",
            " x ",
        ),
        (
            format!("{{chart=bar}}\n{two}| :ny: | 1 |\n"),
            "row 2, column 1 has no text for the chart",
            " :ny: ",
        ),
        (
            "{chart=bar}\n|= a |=  |\n| x | 1 |\n".into(),
            "row 1, column 2 has no text for the chart",
            "= ",
        ),
        (
            "{chart=bar}\n| x | 1 |\n".into(),
            "the table has no header row",
            "{chart=bar}",
        ),
        (
            format!("{{chart=bar}}\n{two}|= c |= d |\n| x | 1 |\n"),
            "the table has more than one header row",
            "|= c |= d |",
        ),
        (
            "{chart=bar}\n|= a |\n| x |\n".into(),
            "the table has no data column",
            "|= a |",
        ),
        (
            format!("{{chart=bar}}\n{two}"),
            "the table has no data row",
            "{chart=bar}",
        ),
        (
            format!("{{chart=bar}}\n{three}| x | 1 |\n"),
            "row 2 has another number of cells than the header row",
            "| x | 1 |",
        ),
        (
            format!("{{chart=pie}}\n{three}| x | 1 | 2 |\n"),
            "row 1, column 3 is a second data column of a pie chart",
            "= c",
        ),
        (
            format!("{{chart=bar body-rows=0 body-header-rows=1}}\n{two}| x | 1 |\n"),
            "the table has more than one header row",
            "| x | 1 |",
        ),
        (
            format!(
                "{{chart=pie header-rows=0 body-rows=\"1,1\" body-header-rows=\"0,1\"}}\n| x | 1 | 2 |\n{three}"
            ),
            "row 2, column 3 is a second data column of a pie chart",
            "= c",
        ),
    ];
    for (source, reason, place) in cases {
        let result = run(&source);
        assert_eq!(result.html, core(&source, &RenderOptions::default()));
        let [report] = &result.diagnostics[..] else {
            panic!("{source}: {:?}", result.diagnostics)
        };
        assert_eq!(report.code, LOSS.as_str());
        assert_eq!(report.message, format!("{KEPT}{reason}"));
        let range = report.range.unwrap();
        let at = &source[range.start_offset..range.end_offset];
        assert!(at.starts_with(place), "{source}: {at}");
    }
}

#[test]
fn an_image_in_the_caption_keeps_its_own_caption() {
    let json = |source: &str| -> Value {
        let tree = api::parse(source, &api::ParseOptions::default()).unwrap();
        serde_json::from_str(&api::encode_tree(&tree)).unwrap()
    };
    let mut outer = json(SALES);
    outer["children"][0]["caption"]["children"] =
        json("![alt](a.png)\n^ inner\n")["children"].take();
    let tree = api::decode_tree(&outer.to_string(), &api::TreeReadOptions::default()).unwrap();
    let html = host(TableChartOptions::default())
        .render_tree(&tree, &RenderOptions::default())
        .unwrap();
    assert!(html.contains("<figcaption>inner</figcaption>"), "{html}");
}

#[test]
fn a_caption_paragraph_keeps_its_attributes() {
    let tree = api::parse(SALES, &api::ParseOptions::default()).unwrap();
    let mut json: Value = serde_json::from_str(&api::encode_tree(&tree)).unwrap();
    json["children"][0]["caption"]["children"][0]["attrs"] = json!({ "id": "cap" });
    let tree = api::decode_tree(&json.to_string(), &api::TreeReadOptions::default()).unwrap();
    let html = host(TableChartOptions::default())
        .render_tree(&tree, &RenderOptions::default())
        .unwrap();
    assert!(
        html.contains(r#"<p id="cap">Sales by region</p>"#),
        "{html}"
    );
}

#[test]
fn a_chart_table_in_a_cell_of_another_one_stays_a_table() {
    let json = |source: &str| -> Value {
        let tree = api::parse(source, &api::ParseOptions::default()).unwrap();
        serde_json::from_str(&api::encode_tree(&tree)).unwrap()
    };
    let mut outer = json(&table("chart=bar", "1"));
    outer["children"][0]["children"][1]["children"][0]["children"][1]["children"] =
        json(&table("chart=pie", "1"))["children"].take();
    let tree = api::decode_tree(&outer.to_string(), &api::TreeReadOptions::default()).unwrap();
    let options = RenderOptions::default();
    let result = host(TableChartOptions::default())
        .render_tree_with_diagnostics(&tree, &options)
        .unwrap();
    assert_eq!(result.html, api::render_tree(&tree, &options).unwrap());
    assert_eq!(codes(&result), [LOSS.as_str()]);
}

#[test]
fn the_first_bad_cell_is_reported_and_other_tables_are_drawn() {
    let source = format!(
        "{{chart=bar}}\n|= a |= b |\n| x | no |\n| y | no |\n\n{}",
        table("chart=bar", "1")
    );
    let result = run(&source);
    let paths: Vec<_> = result
        .diagnostics
        .iter()
        .map(|d| d.path.as_deref())
        .collect();
    let cell = "/children/0/slots/table/0/children/1/children/0/children/1";
    assert_eq!(paths, [Some(cell)]);
    assert_eq!(configs(&result.html).len(), 1);
}

#[test]
fn a_panel_of_a_figure_group_keeps_its_table() {
    let source = format!(
        "::: figure\n{}^ (a) P\n\n{}^ (b) Q\n:::\n^ Figure #: G\n",
        table("#p chart=bar", "1"),
        table("chart=bar", "no")
    );
    let result = run(&source);
    assert_eq!(result.html, core(&source, &RenderOptions::default()));
    assert!(result.diagnostics.is_empty());
}

#[test]
fn a_table_is_reported_where_it_is_written() {
    let bad = table("chart=bar", "no");
    let unused = format!("Text\n\n[^n]: Note\n\n  {}\n", indented(&bad, "  "));
    let strict = options(|o| o.strict_losses = true);
    assert!(run_with(&unused, &strict).diagnostics.is_empty());
    let around = format!("[x](javascript:1)\n\n{bad}\n[y](javascript:1)\n");
    let denied = "destination-denied";
    assert_eq!(codes(&run(&around)), [denied, LOSS.as_str(), denied]);
}

/// Takes the last cell from the first body row of the table that a chart node holds.
struct Cut;

impl DocumentTransform for Cut {
    fn transform(&self, view: Tree) -> Result<Tree, Error> {
        let mut tree: Value = serde_json::from_str(&api::encode_tree(&view)).unwrap();
        tree.pointer_mut("/children/0/slots/table/0/children/1/children/0/children")
            .and_then(Value::as_array_mut)
            .and_then(Vec::pop)
            .ok_or_else(|| Error::option("cut", "the document starts with no chart"))?;
        api::decode_tree(&tree.to_string(), &api::TreeReadOptions::default())
    }
}

#[test]
fn the_table_that_a_later_transform_leaves_is_checked() {
    let mut carve = host(TableChartOptions::default());
    let declared = ExtensionDeclaration::new("x.cut", "1");
    carve
        .register_extension(Extension::new(declared).with_transform(Cut))
        .unwrap();
    let source = "{chart=bar}\n|= a |= b |\n| x | 1 |\n| y | 2 |\n";
    let result = carve
        .render_with_diagnostics(source, &RenderOptions::default())
        .unwrap();
    assert!(!result.html.contains("<script"));
    let messages: Vec<_> = result.diagnostics.iter().map(|d| &d.message).collect();
    let reason = "row 2 has another number of cells than the header row";
    assert_eq!(messages, [&format!("{KEPT}{reason}")]);
}

#[test]
fn a_kept_table_counts_as_a_loss() {
    let source = table("chart=bar", "no");
    let carve = host(TableChartOptions::default());
    let strict = options(|o| o.strict_losses = true);
    let refused = run_with(&source, &strict);
    assert_eq!((refused.html.as_str(), refused.diagnostics.len()), ("", 1));
    assert_eq!(refused.diagnostics[0].severity, "error");
    let allowed = options(|o| {
        o.strict_losses = true;
        o.allow_losses = vec![LOSS];
    });
    let kept = run_with(&source, &allowed);
    let plain = core(&source, &RenderOptions::default());
    assert_eq!(kept.html, plain);
    assert!(kept.diagnostics.is_empty());
    let tree = api::parse(source.as_str(), &strict.parse_options()).unwrap();
    let refused = carve.render_diff(&tree, &tree, &strict);
    assert!(matches!(refused, Err(Error::Render { .. })), "{refused:?}");
    assert_eq!(carve.render_diff(&tree, &tree, &allowed).unwrap(), plain);
}

#[test]
fn the_loss_limit_holds_for_kept_tables() {
    let source = format!("{}\n", table("chart=bar", "no")).repeat(105);
    let result = run(&source);
    assert_eq!(result.diagnostics.len(), 100);
    assert_eq!(result.suppressed_diagnostics, 5);
}

#[test]
fn static_mode_hands_the_configuration_to_the_build_function() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let carve = host(chart_options(|o| {
        o.build = Some(DiagramBuilder::new(move |request| {
            log.lock().unwrap().push(request.source.to_string());
            Ok("<svg></svg>".into())
        }));
    }));
    let html = carve.render(SALES, &is_static()).unwrap();
    let script = format!(r#"<script type="application/json">{CONFIG}</script>"#);
    assert_eq!(html, run(SALES).html.replace(&script, "<svg></svg>"));
    let guarded = "{chart=bar}\n|= a |= `</b><!--` |\n| x | 1 |\n";
    carve.render(guarded, &is_static()).unwrap();
    let guarded = CONFIG_OF_TAGS.to_string();
    assert_eq!(*seen.lock().unwrap(), [CONFIG.to_string(), guarded]);
}

const CONFIG_OF_TAGS: &str =
    r#"{"type":"bar","data":{"labels":["x"],"datasets":[{"label":"</b><!--","data":[1]}]}}"#;

#[test]
fn static_mode_without_a_build_function_writes_the_core_table() {
    let result = run_with(SALES, &is_static());
    assert_eq!(result.html, core(SALES, &RenderOptions::default()));
    assert_eq!(codes(&result), [LOSS.as_str()]);
    assert_eq!(result.diagnostics[0].path.as_deref(), Some("/children/0"));
}

#[test]
fn the_fallback_of_a_failed_build_keeps_the_snippet_uses() {
    let carve = host(chart_options(|o| {
        o.build = Some(DiagramBuilder::new(|_| {
            Err(Error::option("build", "no renderer"))
        }));
    }));
    let source = format!("{{$n}}: 5\n\n{}^ C\n", table("#a chart=bar", "{{ $n }}"));
    let more = options(|o| {
        o.mode = Mode::Static;
        o.roundtrip = true;
    });
    let result = carve
        .render_with_diagnostics(source.as_str(), &more)
        .unwrap();
    assert_eq!(result.html, core(&source, &more));
    assert_eq!(codes(&result), ["extension-renderer-failed"]);
}

#[test]
fn parsing_formatting_and_exports_stay_as_they_are() {
    let source = format!("{SALES}\n{}\nSee </#sales>\n", table("chart=bar", "no"));
    let carve = host(TableChartOptions::default());
    let more = RenderOptions::default();
    let plain = "| x | 1 |\n";
    assert_eq!(carve.render(plain, &more).unwrap(), core(plain, &more));
    let format = api::FormatOptions::default();
    assert_eq!(
        carve.format(source.as_str(), &format).unwrap(),
        Carve::new().format(source.as_str(), &format).unwrap()
    );
    let tree = carve.parse(source.as_str(), &more.parse_options()).unwrap();
    let own = api::parse(source.as_str(), &more.parse_options()).unwrap();
    let before = api::encode_tree(&own);
    assert_eq!(api::encode_tree(&tree), before);
    for target in export::EXPORT_TARGETS {
        let options = ExportOptions::default();
        assert_eq!(
            export::export_to(*target, &tree, &options).unwrap().output,
            export::export_to(*target, &own, &options).unwrap().output
        );
    }
    carve.render_tree(&tree, &more).unwrap();
    assert_eq!(api::encode_tree(&tree), before);
}

#[test]
fn untrusted_text_stays_data() {
    for value in [
        "</script><img src=x onerror=alert(1)>",
        "</SCRIPT >",
        "<!--<script>",
        r#""'\\"#,
        "__proto__",
        "constructor",
        "a\u{1}\u{7f}\u{85}b",
        "a\u{2028}\u{2029}b",
    ] {
        let source = format!("{{chart=bar}}\n|= a |= {value} |\n| {value} | 1 |\n");
        let html = run_with(&source, &options(|o| o.smart_typography = false)).html;
        let text = value.replace(r"\\", r"\");
        let data = json!({"labels": [text], "datasets": [{"label": text, "data": [1]}]});
        assert_eq!(configs(&html), [json!({"type": "bar", "data": data})]);
        let (before, rest) = html
            .split_once("<script type=\"application/json\">")
            .unwrap();
        let (script, after) = rest.split_once("</script></div>").unwrap();
        assert!(
            !script.contains("</") && !script.contains("<!--"),
            "{script}"
        );
        let outside = format!("{before}{after}").to_lowercase();
        for tag in ["<script", "<img", "<!--"] {
            assert!(!outside.contains(tag), "{outside}");
        }
    }
}

#[test]
fn json_strings_escape_only_what_json_needs() {
    let label = "\u{e9}/\u{6f22}\u{1f600}\u{7f}\u{2028}\u{1}";
    let html = run(&format!("{{chart=bar}}\n|= a |= b |\n| {label} | 1 |\n")).html;
    let expected = "\"labels\":[\"\u{e9}/\u{6f22}\u{1f600}\u{7f}\u{2028}\\u0001\"]";
    assert!(html.contains(expected), "{html}");
}

#[test]
fn the_bidirectional_controls_are_left_out() {
    let html = run("{chart=bar}\n|= a |= d\u{2069}e |\n| a\u{202e}b\u{2066}c | 1 |\n").html;
    assert!(!html.contains(['\u{202e}', '\u{2066}', '\u{2069}']));
    let data = &configs(&html)[0]["data"];
    assert_eq!(data["labels"], json!(["abc"]));
    assert_eq!(data["datasets"][0]["label"], "de");
}

#[test]
fn the_accessible_name_is_escaped() {
    let source = format!(
        "{}^ \"><script>alert(1)</script>\n",
        table("chart=bar", "1")
    );
    let html = run_with(&source, &options(|o| o.smart_typography = false)).html;
    let name = "aria-label=\"&quot;&gt;&lt;script&gt;alert(1)&lt;/script&gt;\"";
    assert!(html.contains(name), "{html}");
}

#[test]
fn the_profiles_and_the_url_policy_hold() {
    let source = format!(
        "{}^ Table #: [C](javascript:alert)\n",
        table("#z chart=bar", "1")
    );
    for profile in [Profile::Comment, Profile::Minimal] {
        let more = options(|o| o.profile = profile);
        assert_eq!(run_with(&source, &more).html, core(&source, &more));
    }
    let linked = "{chart=bar}\n|= a |= b |\n| [x](javascript:alert) | 1 |\n";
    let result = run_with(linked, &options(|o| o.profile = Profile::Article));
    assert!(!result.html.contains("javascript"));
    assert!(codes(&result).contains(&"destination-denied"));
}

#[test]
fn it_runs_beside_another_document_transform() {
    let carve = with([
        extensions::heading_numbers(extensions::HeadingNumbersOptions::default()),
        extensions::table_chart(TableChartOptions::default()),
    ]);
    let source = format!("# H\n\n{SALES}");
    let html = carve
        .render(source.as_str(), &RenderOptions::default())
        .unwrap();
    assert!(html.contains("<figure id=\"sales\" class=\"chart-figure\">"));
}
