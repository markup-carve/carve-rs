//! carve#7558: the source record of a claimed div holds its title as it is spelled (C2-X-026).

use carve::api::extensions::{Bundle, Claim, Form, Matcher};
use carve::api::{
    Carve, Extension, ExtensionDeclaration, ParseOptions, WriteOptions, decode_tree, encode_tree,
};
use serde_json::{Value, json};

const DEFINITIONS: &str = "*[API]: exp\n\n[r]: https://x.org\n\n";

const TITLES: [&str; 21] = [
    "More",
    "The *big* one",
    "a `code` b",
    "[x](https://a.b \"t\")",
    "[API][r]",
    "[r]",
    "\\[r\\]",
    "The API",
    "It's a -- b ...",
    "a \\\"q\\\" b",
    "a \\*b\\*",
    "H{~2~}O",
    "$`x^2`",
    ":spoiler[y *z*]",
    ":term[API]",
    "![i](a.png)",
    "[x]{.c}",
    "/a *b*/",
    "tail \\\\",
    "é 日本: x?",
    "",
];

fn host() -> Carve {
    let mut host = Carve::new();
    for name in [
        "carve.details",
        "carve.spoilerBlock",
        "carve.spoiler",
        "carve.tabs",
        "carve.term",
        "carve.fencedRender.mermaid",
    ] {
        host.enable_standard(
            name.parse().expect("standard extension name"),
            carve::api::StandardOptions::new(),
        )
        .unwrap();
    }
    host
}

fn forms(title: &str) -> [String; 7] {
    let tab = if title.is_empty() { "A" } else { title };
    [
        format!("::: details \"{title}\"\nx\n:::\n"),
        format!("{{#i .c}}\n::: details \"{title}\" [lab]\nx\n:::\n"),
        format!("::: details \"{title}\"\n:::\n"),
        format!(":::: details \"{title}\"\n::: spoiler \"{title}\"\nx\n:::\n::::\n"),
        format!(":::: tabs \"{title}\"\n::: tab \"{tab}\"\nx\n:::\n::::\n"),
        format!("> ::: details \"{title}\"\n> x\n> :::\n"),
        format!("```mermaid \"{title}\"\nx\n```\n"),
    ]
}

fn parse(source: &str) -> Value {
    let tree = host().parse(source, &ParseOptions::default()).unwrap();
    serde_json::from_str(&encode_tree(&tree)).unwrap()
}

/// What a writer without the extensions gives for `tree`, and the codes it reports.
fn write(tree: &Value) -> (String, Vec<String>) {
    let tree = decode_tree(&tree.to_string(), &carve::api::TreeReadOptions::default()).unwrap();
    let written = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap();
    let codes = written
        .diagnostics
        .into_iter()
        .map(|e| e.code.to_string())
        .collect();
    (written.source, codes)
}

#[test]
fn c2_x_027_keeps_each_title_with_and_without_the_extension() {
    let (plain, host) = (Carve::new(), host());
    let options = carve::api::FormatOptions::default();
    for title in TITLES {
        for form in forms(title) {
            let text = plain
                .format(&(DEFINITIONS.to_string() + &form), &options)
                .unwrap();
            let formatted = host.format_with_diagnostics(&text, &options).unwrap();
            assert_eq!(formatted.source, text);
            assert!(formatted.diagnostics.is_empty(), "{formatted:?}");
            assert_eq!(write(&parse(&text)), (text, Vec::new()));
        }
    }
}

#[test]
fn c2_x_026_records_the_spelling_of_a_div_title_and_the_text_of_a_fence_title() {
    let title = |source: &str| parse(source)["children"][0]["source"]["title"].clone();
    assert_eq!(
        title("::: details \"The *big* \\\"one\\\"\"\nx\n:::\n"),
        "The *big* \\\"one\\\""
    );
    assert_eq!(
        title("```mermaid \"a *b* \\\"c\\\"\"\nx\n```\n"),
        "a *b* \"c\""
    );
}

/// C2-W-167: the declaration is lost with the node.
const LOST: [&str; 2] = ["field-unspellable", "structure-unspellable"];

#[test]
fn c2_x_023_writes_the_fallback_where_the_recorded_title_is_not_canonical() {
    for title in [
        "a \"b\"",
        "a \"b\" [c]",
        "a\" [b] \"",
        "a\nb",
        "{*b*}",
        " x ",
    ] {
        let mut tree = parse("::: details \"T\"\nx\n:::\n");
        tree["children"][0]["source"]["title"] = title.into();
        let expected = ("*T*\n\nx\n".to_string(), LOST.map(Into::into).to_vec());
        assert_eq!(write(&tree), expected, "{title}");
    }
}

#[test]
fn c2_x_023_does_not_read_a_recorded_title_as_the_label_of_the_opener() {
    for title in ["a\" [b", "a\\\\\" [b", "a\\"] {
        let mut tree = parse("::: details \"T\" [c]\nx\n:::\n");
        tree["children"][0]["source"]["title"] = title.into();
        assert_eq!(write(&tree).1, LOST, "{title}");
    }
}

#[test]
fn c2_x_023_keeps_a_title_over_a_body_whose_text_holds_a_colon_run() {
    let (source, codes) = write(&parse(
        "::: details \"The *big* one\"\n```\n:::\n```\n:::\n",
    ));
    assert_eq!(codes, Vec::<String>::new());
    assert!(source.contains("details \"The *big* one\""), "{source}");
}

/// The cases CC-2963 to CC-2966 of the spec repository.
#[test]
fn c2_x_027_cc_2963_to_cc_2966() {
    for (source, extensions) in [
        (
            "::: details \"The *big* one\"\nx\n:::\n\n::: details \"The `code` in [docs](https://example.com)\"\nx\n:::\n",
            json!(["carve.details"]),
        ),
        (
            "::: spoiler \"The *big* one\"\nx\n:::\n\n:::: tabs\n::: tab \"The `code`\"\nx\n:::\n::::\n",
            json!(["carve.spoilerBlock", "carve.tabs"]),
        ),
        (
            "*[API]: Application Programming Interface\n\n::: details \"The API\"\nx\n:::\n\n::: details \"It's a \\\"test\\\" -- or not\"\nx\n:::\n",
            json!(["carve.details"]),
        ),
        ("::: details \"More\"\n\n:::\n", json!(["carve.details"])),
    ] {
        let request = json!({"call": "formatWithDiagnostics", "source": source, "options": {"extensions": extensions}});
        let answer: Value =
            serde_json::from_str(&carve::api::json::call(&request.to_string())).unwrap();
        assert_eq!(answer["ok"]["source"], source, "{answer}");
    }
}

#[test]
fn c2_x_005_claims_a_tabs_div_before_its_content() {
    let host = host();
    let options = carve::api::FormatOptions::default();
    for source in [
        ":::: tabs\n::: tab \"A\"\nSee :term[x].\n:::\n::::\n",
        "::::: tabs\n:::: tab \"A\"\n::: details \"The *big* one\"\nx\n:::\n::::\n:::::\n",
        "::::: details\n:::: tabs\n::: tab \"A\"\nSee :term[x].\n:::\n::::\n:::::\n",
        "::::: details\n:::: tabs\n::: tab \":term[x]\"\nx\n:::\n::::\n:::::\n",
        ":::: tabs\n::: tab \"A\"\n```mermaid\nx\n```\n:::\n::::\n",
    ] {
        assert_eq!(host.format(source, &options).unwrap(), source);
        assert_eq!(write(&parse(source)), (source.to_string(), Vec::new()));
    }
}

#[test]
fn c2_x_022_tabs_fallback_keeps_the_core_inline_span_after_a_parent_claim() {
    fn without_positions(value: &mut Value) {
        match value {
            Value::Array(items) => items.iter_mut().for_each(without_positions),
            Value::Object(map) => {
                map.remove("pos");
                map.values_mut().for_each(without_positions);
            }
            _ => {}
        }
    }
    for (standalone, nested) in [
        (
            ":::: tabs\n::: tab \":term[x]\"\nx\n:::\n::::\n",
            "::::: details\n:::: tabs\n::: tab \":term[x]\"\nx\n:::\n::::\n:::::\n",
        ),
        (
            ":::: tabs\n::: tab \"A\"\n:term[x]\n:::\n::::\n",
            "::::: details\n:::: tabs\n::: tab \"A\"\n:term[x]\n:::\n::::\n:::::\n",
        ),
    ] {
        let mut expected = parse(standalone)["children"][0]["fallback"].clone();
        let mut actual = parse(nested)["children"][0]["slots"]["body"][0]["fallback"].clone();
        without_positions(&mut expected);
        without_positions(&mut actual);
        assert_eq!(actual, expected, "{nested}");
        assert!(actual.to_string().contains("ext-term"), "{actual}");
    }
}

#[test]
fn c2_x_022_does_not_make_a_span_for_an_empty_inline_fallback() {
    let mut host = host();
    host.enable_standard(
        "carve.indexTerm".parse().expect("standard extension name"),
        carve::api::StandardOptions::new(),
    )
    .unwrap();
    let source = "::::: details\n:::: tabs\n::: tab \"A\"\n:index[x]\n:::\n::::\n:::::\n";
    let tree = host.parse(source, &ParseOptions::default()).unwrap();
    let tree: Value = serde_json::from_str(&encode_tree(&tree)).unwrap();
    let fallback = &tree["children"][0]["slots"]["body"][0]["fallback"];
    assert!(!fallback.to_string().contains("ext-index"), "{fallback}");
}

#[test]
fn c2_x_005_a_host_matcher_for_tabs_comes_before_the_standard_one() {
    let mut host = Carve::new();
    host.enable_standard(
        "carve.tabs".parse().expect("standard extension name"),
        carve::api::StandardOptions::new(),
    )
    .unwrap();
    let mut bundle = Bundle::default();
    bundle
        .extensions
        .push(Extension::new(ExtensionDeclaration::new("test.tabs", "1")));
    bundle.matchers.push(Matcher::new(
        "test.tabs",
        Form::Div,
        "tabs",
        |_: &Claim<'_>| {
            carve::ast::owned::wire::from_value(
                json!({"name": "test.tabs", "version": "1", "children": [],
                "fallback": [{"type": "paragraph", "children": [{"type": "text", "value": "x"}]}]}),
            )
            .ok()
            .map(carve::api::extensions::Claimed::Block)
        },
    ));
    host.register(bundle).unwrap();
    let source = ":::: tabs\n::: tab \"A\"\nx\n:::\n::::\n";
    let tree = host.parse(source, &ParseOptions::default()).unwrap();
    let tree: Value = serde_json::from_str(&encode_tree(&tree)).unwrap();
    assert_eq!(tree["children"][0]["name"], "test.tabs");
}
