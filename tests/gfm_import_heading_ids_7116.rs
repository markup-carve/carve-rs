//! Port of the 0.1.18 PHP test
//! `tests/TestCase/Converter/MarkdownToCarvePreserveIdsTest.php`: the GFM and
//! Markdown import keeps the anchors of a published page as authored heading
//! ids (carve#7116), as carve-js `import/test/published-heading-ids-7116.test.ts`.

use carve::api::{self, Error, ImportFormat, ImportOptions, LossOptions};
use serde_json::{Value, json};

fn import(input: &str, ids: &[&str], format: ImportFormat) -> Result<String, Error> {
    let ids: Vec<String> = ids.iter().map(|id| (*id).to_owned()).collect();
    api::Carve::default()
        .import_from_with_heading_ids(
            input,
            format,
            &ImportOptions::default(),
            &LossOptions::default(),
            &ids,
        )
        .map(|imported| imported.source)
}

fn gfm(input: &str, ids: &[&str]) -> String {
    import(input, ids, ImportFormat::Gfm).unwrap()
}

fn call(source: &str, from: &str, options: &Value) -> Value {
    let request =
        json!({"call": "importDocument", "from": from, "source": source, "options": options});
    serde_json::from_str(&api::json::call(&request.to_string())).unwrap()
}

#[test]
fn writes_a_divergent_id_above_the_heading_and_renders_it_as_the_anchor() {
    let out = gfm("# Hello World\n", &["legacy-hello"]);
    assert_eq!(out, "{#legacy-hello}\n= Hello World\n");
    assert_eq!(
        api::render(out.as_str(), &api::Options::default()).unwrap(),
        "<section id=\"legacy-hello\">\n  <h1>Hello World</h1>\n</section>"
    );
}

#[test]
fn takes_ids_scraped_from_a_published_page_one_per_heading() {
    assert_eq!(
        gfm("# Hello World\n\n## API\n", &["hello-world", "api"]),
        "{#hello-world}\n= Hello World\n\n{#api}\n== API\n"
    );
    assert_eq!(
        gfm("# A\n\n> # B\n\n- # C\n", &["a1", "b1", "c1"]),
        "{#a1}\n= A\n\n> {#b1}\n> = B\n\n- {#c1}\n  = C\n"
    );
}

#[test]
fn writes_no_id_that_the_renderer_generates_anyway() {
    assert_eq!(gfm("# Hello World\n", &["Hello-World"]), "= Hello World\n");
    assert_eq!(gfm("# A\n\n# A\n", &["A", "A-2"]), "= A\n\n= A\n");
}

#[test]
fn migrates_the_rest_of_the_syntax_and_skips_a_hash_line_in_a_fence() {
    assert_eq!(
        import(
            "# Hello\n\nThis is **bold**.\n",
            &["legacy"],
            ImportFormat::Markdown
        )
        .unwrap(),
        "{#legacy}\n= Hello\n\nThis is *bold*.\n"
    );
    assert_eq!(
        gfm("# Real Heading\n\n```\n# not a heading\n```\n", &["legacy"]),
        "{#legacy}\n= Real Heading\n\n```\n# not a heading\n```\n"
    );
}

#[test]
fn refuses_a_list_of_the_wrong_length_a_bad_id_and_another_format() {
    let wrong = import("# One\n\n# Two\n", &["only-one"], ImportFormat::Gfm).unwrap_err();
    assert_eq!(
        wrong.to_string(),
        "preserveHeadingIds gives 1 ids for 2 headings"
    );
    assert_eq!(wrong.spec_name(), "ImportInputError");
    for bad in [&["bad id"][..], &[""][..]] {
        let error = import("# A\n", bad, ImportFormat::Gfm).unwrap_err();
        assert_eq!(error.spec_name(), "CarveOptionError");
    }
    let error = import("x\n", &[], ImportFormat::Djot).unwrap_err();
    assert_eq!(error.spec_name(), "CarveOptionError");
}

#[test]
fn json_boundary_reads_preserve_heading_ids() {
    let answer = call(
        "# Hello World\n",
        "gfm",
        &json!({"preserveHeadingIds": ["legacy-hello"]}),
    );
    assert_eq!(answer["ok"]["source"], "{#legacy-hello}\n= Hello World\n");
    let answer = call("# A\n", "gfm", &json!({"preserveHeadingIds": "a"}));
    assert_eq!(answer["error"]["name"], "CarveOptionError");
    let answer = call("# A\n", "gfm", &json!({"preserveHeadingIds": ["bad id"]}));
    assert_eq!(answer["error"]["name"], "CarveOptionError");
    let answer = call("x\n", "djot", &json!({"preserveHeadingIds": []}));
    assert_eq!(answer["error"]["name"], "CarveOptionError");
    let answer = call(
        "# One\n\n# Two\n",
        "gfm",
        &json!({"preserveHeadingIds": ["only-one"]}),
    );
    assert_eq!(answer["error"]["name"], "ImportInputError");
}

#[test]
fn is_off_by_default() {
    let answer = call("# Hello World\n", "gfm", &json!({}));
    assert_eq!(answer["ok"]["source"], "= Hello World\n");
}
