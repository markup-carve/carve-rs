//! Exact formatter bytes and loss paths for source-backed repairs.
use carve::api::{Carve, DiagnosticChannel, FormatOptions};

fn check(source: &str, expected: &str, paths: &[&str]) {
    let report = Carve::new()
        .format_with_diagnostics(source, &FormatOptions::default())
        .expect("format source");
    assert_eq!(report.source, expected, "{source:?}");
    let losses: Vec<_> = report
        .diagnostics
        .iter()
        .filter(|d| d.channel == DiagnosticChannel::RenderLoss)
        .map(|d| d.path.as_deref().unwrap_or_default())
        .collect();
    assert_eq!(losses, paths, "{source:?}");
}

#[test]
fn restore_authored_inline_hosts() {
    check(
        "::: warning \"\\---->\"\nx\n:::",
        "::: warning \"\\---->\"\nx\n:::\n",
        &[],
    );
    check("::a[\\---->]", "::a[\\---->]\n", &[]);
    check("::: |\n\\---->\n:::", "::: |\n\\---->\n:::\n", &[]);
    check("{$a}: \\---->", "{$a}: \\---->\n", &[]);
}

#[test]
fn preserve_table_formatting_when_a_caption_needs_recovery() {
    check("|a|\n^ \\---->", "| a |\n^ \\---->\n", &[]);
}

#[test]
fn restore_the_original_byte_in_an_attributed_image() {
    check("![\0][]{.x}", "![\0][]{.x}\n", &[]);
}

#[test]
fn verify_references_after_the_required_leading_blank() {
    check(" ---\n[][\nx]", "\n---\n[][\nx]\n", &[]);
}

#[test]
fn read_retained_byte_order_marks_in_their_line_context() {
    check("\n\u{feff}\n+\nx", "\n\u{feff}\n+\nx\n", &[]);
}

#[test]
fn keep_bare_emphasis_after_a_retained_byte_order_mark() {
    check("\n\u{feff}*a*:", "\n\u{feff}*a*:\n", &[]);
}

#[test]
fn report_an_omitted_title_only_at_its_field() {
    check("::: \"\\ \"", ":::\n\n:::\n", &["/children/0/title"]);
}

#[test]
fn keep_an_unspellable_title_out_of_nonempty_divs() {
    check("::: \"\\ \"\na", ":::\na\n:::\n", &["/children/0/title"]);
}

#[test]
fn omit_a_caption_with_no_spellable_content() {
    check("![]()\n^ \r", "![]()\n", &["/children/0/caption"]);
}

#[test]
fn keep_a_surviving_item_when_its_sibling_comment_moves() {
    check(
        "- - ::: |\n%%",
        "- - ::: |\n    :::\n\n  %%\n",
        &["/children/0/children/0/children/1"],
    );
}

#[test]
fn protect_a_typed_opener_before_a_lost_carriage_return() {
    check("---x\r", " ---x\r\n", &["/children/0/children/1/value"]);
}

#[test]
fn locate_every_text_field_lost_at_a_line_ending() {
    check(
        "\r\r\n\r",
        "\r\n\r\n",
        &[
            "/children/0/children/0/value",
            "/children/0/children/2/value",
        ],
    );
}

#[test]
fn keep_required_container_closers_on_lazy_source_recovery() {
    check(":::\n> - [\n- ][]", ":::\n> - [\n- ][]\n:::\n", &[]);
}

#[test]
fn recover_body_content_even_when_the_title_is_omitted() {
    check(
        "::: \"\\ \"\n\\---->\n:::",
        ":::\n\\---->\n:::\n",
        &["/children/0/title"],
    );
}

#[test]
fn a_hard_break_protects_the_preceding_carriage_return() {
    check(
        "a\r\\\nb\r",
        "a\r\\\nb\r\n",
        &["/children/0/children/2/value"],
    );
}

#[test]
fn keep_lazy_group_lines_when_only_the_title_is_lost() {
    check(
        "::: \"\\ \"\n> - [\n- ][]\n:::",
        ":::\n> - [\n- ][]\n:::\n",
        &["/children/0/title"],
    );
}

#[test]
fn nested_claim_sources_respect_enabled_div_names() {
    let mut host = Carve::new();
    for ext in [
        carve::api::StandardExtension::Spoiler,
        carve::api::StandardExtension::Tabs,
    ] {
        host.enable_standard(ext, false).expect("enable");
    }
    let source = ":::::spoiler\n{.tabs}\n::::\n:::tab \"x\"\ny\n:::\n::::\n:::::";
    let report = host
        .format_with_diagnostics(source, &FormatOptions::default())
        .expect("format");
    assert_eq!(
        report.source,
        "::::: spoiler\n{.tabs}\n::::\n::: tab \"x\"\ny\n:::\n::::\n:::::\n"
    );
    assert!(report.diagnostics.is_empty(), "{:?}", report.diagnostics);
}

#[test]
fn respect_explicit_names_in_the_same_nested_claim_scope() {
    let mut host = Carve::new();
    for ext in [
        carve::api::StandardExtension::Spoiler,
        carve::api::StandardExtension::Details,
    ] {
        host.enable_standard(ext, false).expect("enable");
    }
    for source in [
        ":::: spoiler\n::: details\nx\n:::\n::::\n",
        ":::: spoiler\n{.details}\n:::\nx\n:::\n::::\n",
        "{:}\n::: details\n\n:::\n",
    ] {
        let report = host
            .format_with_diagnostics(source, &FormatOptions::default())
            .expect("format");
        assert_eq!(report.source, source);
        assert!(report.diagnostics.is_empty(), "{:?}", report.diagnostics);
    }
}

#[test]
fn registered_div_names_are_reserved_in_tree_writes() {
    use carve::api::{ParseOptions, StandardExtension, WriteOptions};
    let mut host = Carve::new();
    host.enable_standard(StandardExtension::Details, false)
        .expect("enable");
    let source = "{.details}\n:::\n\n:::\n";
    let tree = host.parse(source, &ParseOptions::default()).expect("parse");
    assert_eq!(
        host.write(&tree, &WriteOptions::default()).expect("write"),
        source
    );
}

#[test]
fn custom_source_names_are_reserved_independently_of_bundle_names() {
    use carve::api::extensions::{Bundle, Claim, Form, Matcher};
    use carve::api::{Extension, ExtensionDeclaration};
    let mut host = Carve::new();
    let mut bundle = Bundle::default();
    bundle.extensions = vec![Extension::new(ExtensionDeclaration::new(
        "example.box",
        "1",
    ))];
    bundle.matchers = vec![Matcher::new(
        "example.box",
        Form::Div,
        "box",
        Box::new(|_: &Claim<'_>| None),
    )];
    host.register(bundle).expect("register");
    let source = "{.box}\n:::\nx\n:::\n";
    assert_eq!(
        host.format(source, &FormatOptions::default())
            .expect("format"),
        source
    );
}

#[test]
fn a_details_host_reads_back_tabs_as_core() {
    use carve::api::{ParseOptions, StandardExtension, WriteOptions};
    let mut tabs = Carve::new();
    tabs.enable_standard(StandardExtension::Tabs, false)
        .expect("enable");
    let source = ":::: tabs\n::: tab \"One\"\nBody\n:::\n::::\n";
    let tree = tabs.parse(source, &ParseOptions::default()).expect("parse");
    let mut details = Carve::new();
    details
        .enable_standard(StandardExtension::Details, false)
        .expect("enable");
    assert_eq!(
        details
            .write(&tree, &WriteOptions::default())
            .expect("write"),
        source
    );
}

#[test]
fn an_anonymous_tab_child_stays_anonymous_in_a_nested_source() {
    use carve::api::StandardExtension;
    let mut host = Carve::new();
    for ext in [StandardExtension::Spoiler, StandardExtension::Tabs] {
        host.enable_standard(ext, false).expect("enable");
    }
    let input = "::::: spoiler\n:::: tabs\n{.tab}\n::: \"First\"\none\n:::\n::::\n:::::\n";
    assert_eq!(
        host.format(input, &FormatOptions::default())
            .expect("format"),
        input
    );
}

#[test]
fn compare_the_surviving_paragraph_after_a_cr_only_sibling() {
    let first = "/children/0/children/0/children/0/value";
    let second = "/children/0/children/1/children/0/value";
    check("> \r\r\n>\n> z\r", "> \r\n>\n> z\r\n", &[first, second]);
    check("> \r\r\n>\n> !hello", "> \r\n>\n> !hello\n", &[first]);
}

#[test]
fn reserve_tab_only_for_a_named_group_that_can_claim_it() {
    use carve::api::StandardExtension;
    let mut host = Carve::new();
    host.enable_standard(StandardExtension::Tabs, false)
        .expect("enable");
    let mut options = FormatOptions::default();
    options.normalize = true;
    for (parent, extra, promote) in [
        ("{.tabs}\n::::", "", true),
        (":::: tabs", "", false),
        (":::: tabs", "other\n\n", true),
        (":::: box", "", true),
    ] {
        let input = format!("{parent}\n{extra}{{.tab}}\n::: \"A\"\nx\n:::\n::::\n");
        let expected = if promote {
            input.replace("{.tab}\n::: \"A\"", "::: tab \"A\"")
        } else {
            input.clone()
        };
        assert_eq!(
            host.format(input.as_str(), &options).expect("format"),
            expected
        );
    }
}

#[test]
fn nested_tab_promotion_keeps_the_claim_source_and_its_wrapper() {
    use carve::api::StandardExtension;
    let mut host = Carve::new();
    for ext in [StandardExtension::Tabs, StandardExtension::Details] {
        host.enable_standard(ext, false).expect("enable");
    }
    let report = host
        .format_with_diagnostics(
            ":::: details\n{.tab}\n::: \"One\"\nx\n:::\n::::",
            &FormatOptions::default(),
        )
        .expect("format");
    assert_eq!(
        report.source,
        ":::: details\n::: tab \"One\"\nx\n:::\n::::\n"
    );
    assert!(report.diagnostics.is_empty());
}

#[test]
fn canonical_inline_content_is_checked_inside_the_brackets() {
    let request = r#"{"call":"writeWithDiagnostics","tree":{"type":"document","astVersion":"3.0","extensions":[{"name":"custom.inline","version":"1","required":false,"slots":[]}],"children":[{"type":"paragraph","children":[{"type":"inline_extension","name":"custom.inline","version":"1","source":{"form":"inline","name":"custom","body":"> \\!"},"children":[],"fallback":[{"type":"text","value":"fallback"}]}]}]},"options":{"extensions":["carve.tabs"]}}"#;
    for input in [request.to_owned(), request.replace(r#""carve.tabs""#, "")] {
        let report = carve::api::json::call(&input);
        assert!(report.contains(r#""output":"fallback\n""#), "{report}");
        assert!(report.contains("structure-unspellable"), "{report}");
        assert!(
            report.contains(r#""path":"/children/0/children/0""#),
            "{report}"
        );
    }
}
