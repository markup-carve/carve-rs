//! C2-H-226 and C2-H-227. A template carries only the document's own metadata.
use carve::api::{ImportOptions, Imported, import_document};
use carve::{RenderOptions, render};

const YAML: &str = "---\ntitle: Doc\n---";

fn wrap(text: &str) -> String {
    format!("<template data-carve-frontmatter>{text}</template>")
}

fn html(source: &str) -> String {
    let mut options = RenderOptions::default();
    options.roundtrip = true;
    render(source, &options)
}

fn read(text: &str, raw: bool) -> Imported {
    let mut options = ImportOptions::default();
    options.raw_html = raw;
    import_document(text, &options).expect("HTML import")
}

#[test]
fn leading_yaml_is_opt_in() {
    let source = format!("{YAML}\n\nBody.\n");
    assert_eq!(render(&source, &RenderOptions::default()), "<p>Body.</p>");
    let out = html(&source);
    assert_eq!(out, format!("{}\n<p>Body.</p>", wrap(YAML)));
    assert_eq!(read(&out, false).source, source);
}

#[test]
fn sections_keep_format_lookup_id_language_and_opaque_text() {
    let source = "= Part\n\n{#meta .local :en k=v}\n---toml\nx = 1\n---\n\n\
                  ---json\n{\"s\":\"< & </template>\"}\n---\n\n---yaml\nx\n---\n";
    let out = html(source);
    assert!(out.contains("  <template data-carve-frontmatter>{#meta .local :en k=v}\n---toml"));
    assert!(out.contains("&lt; &amp; &lt;/template&gt;"));
    assert!(!out.contains("id=\"meta\""));
    assert_eq!(read(&out, false).source, source);
}

#[test]
fn multiple_blocks_and_neighboring_images() {
    let pair = "{:en}\n---yaml\nk: v\n---\n\n---toml\n---";
    assert_eq!(read(&wrap(pair), false).source, format!("{pair}\n"));
    let source = format!("{YAML}\n\n![alt](/image)\n\n---yaml\nx\n---\n");
    let out = html(&source);
    for raw in [false, true] {
        assert_eq!(read(&out, raw).source, source);
    }
}

#[test]
fn reject_mixed_nested_or_conflicting_carriers_as_a_whole() {
    let valid = wrap(YAML);
    for input in [
        wrap(""),
        wrap(&format!("{YAML}\n\nBody.")),
        wrap("---\n<b>Doc</b>\n---"),
        format!("<div>{valid}</div>"),
        format!("<section>{valid}</section>"),
        format!("<p>{valid}</p>"),
        format!("<template data-carve-frontmatter data-carve-snippets>{YAML}</template>"),
    ] {
        let result = read(&input, false);
        assert_eq!(result.tree.summary().frontmatter_blocks, 0);
        assert!(
            result
                .diagnostics
                .iter()
                .any(|d| d.code.as_str() == "import-carrier-ignored"),
            "{input}"
        );
    }
}

#[test]
fn rejected_carriers_follow_the_raw_html_option() {
    let result = read(&wrap("<b>note</b>"), true);
    assert_eq!(result.diagnostics.len(), 1);
    assert!(result.source.contains("<template><b>note</b></template>"));
}

#[test]
fn rejected_templates_stay_inline_and_raw_elements_report_misplaced_carriers() {
    assert_eq!(read(&format!("a{}b", wrap("bad")), false).source, "ab\n");
    for html in [
        "<iframe data-carve-frontmatter>x</iframe>",
        "<p>a<iframe data-carve-frontmatter>x</iframe>b</p>",
    ] {
        let result = read(html, true);
        assert_eq!(result.diagnostics.len(), 1);
        assert_eq!(
            result.diagnostics[0].code.as_str(),
            "import-carrier-ignored"
        );
    }
}

#[test]
fn unused_carriers_do_not_discard_valid_metadata() {
    let source = format!(
        "<template data-carve-frontmatter data-carve-generated-id data-carve-raw>{YAML}</template>"
    );
    let result = read(&source, false);
    assert_eq!(result.source, format!("{YAML}\n"));
    assert_eq!(result.diagnostics.len(), 2);
    assert!(
        result
            .diagnostics
            .iter()
            .all(|d| d.code.as_str() == "import-carrier-ignored")
    );
}

fn supplied(json: &str) -> carve::api::RenderResult {
    let tree =
        carve::api::decode_tree(json, &carve::api::TreeReadOptions::default()).expect("read tree");
    let mut options = RenderOptions::default();
    options.roundtrip = true;
    carve::api::render_tree_with_diagnostics(&tree, &options).expect("render tree")
}

#[test]
fn positionless_includes_do_not_contribute_document_metadata() {
    let rendered = supplied(
        r#"{"type":"document","astVersion":"3.0","children":[
        {"type":"include","path":"child.crv","file":"child.crv","children":[
            {"type":"frontmatter","format":"yaml","value":"title: Child\n"},
            {"type":"paragraph","children":[{"type":"text","value":"Visible"}]},
            {"type":"frontmatter","format":"toml","value":"child=1\n"}]},
        {"type":"frontmatter","format":"yaml","value":"own\n"}]}"#,
    );
    assert_eq!(
        rendered.html,
        format!("<p>Visible</p>\n{}", wrap("---yaml\nown\n---"))
    );
}

#[test]
fn supplied_value_loss_names_the_authored_field() {
    let rendered = supplied(
        r#"{"type":"document","astVersion":"3.0","children":[
        {"type":"paragraph","children":[{"type":"text","value":"Before"}]},
        {"type":"frontmatter","format":"yaml","value":"missing newline"}]}"#,
    );
    let loss = rendered
        .diagnostics
        .iter()
        .find(|d| d.code.as_str() == "field-unspellable")
        .expect("value loss");
    assert_eq!(loss.path.as_deref(), Some("/children/1/value"));
    assert!(loss.message.contains("value"), "{}", loss.message);
}
