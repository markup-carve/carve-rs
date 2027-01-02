//! Losses in the order of the render (C2-H-205), and the text of refused inline content (C2-H-163, C2-H-165).

use carve::api::{
    self, Carve, ParseOptions, Profile, RenderOptions, Tree, TreeReadOptions, extensions,
};
use carve::export::{self, ExportOptions};
use serde_json::{Value, json};

fn options(profile: Profile) -> RenderOptions {
    let mut value = RenderOptions::default();
    value.profile = profile;
    value
}

fn rendered(tree: &Tree, opts: &RenderOptions) -> (String, Vec<(String, String)>) {
    let out = api::render_tree_with_diagnostics(tree, opts).unwrap();
    let entries = out.diagnostics.into_iter();
    let losses = entries.map(|entry| (entry.code.to_string(), entry.path.unwrap_or_default()));
    (out.html, losses.collect())
}

fn render(source: &str, opts: &RenderOptions) -> (String, Vec<(String, String)>) {
    rendered(&api::parse(source, &opts.parse_options()).unwrap(), opts)
}

fn losses(source: &str, profile: Profile) -> Vec<(String, String)> {
    render(source, &options(profile)).1
}

fn entries(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    let owned = expected
        .iter()
        .map(|(code, path)| ((*code).into(), (*path).into()));
    owned.collect()
}

const CARRIER: &str = "carrier-attribute-dropped";
const DEGRADED: &str = "profile-construct-degraded";
const DENIED: &str = "destination-denied";

#[test]
fn a_degraded_node_reports_no_attribute_of_its_own() {
    assert_eq!(
        losses("> %% c\n>\n> {data-marker=y}\n> = a\n", Profile::Comment),
        entries(&[
            (DEGRADED, "/children/0/children/0"),
            (DEGRADED, "/children/0/children/1"),
        ])
    );
    assert_eq!(
        losses("[t]{data-carve-raw=x}\n", Profile::Comment),
        entries(&[(DEGRADED, "/children/0/children/0")])
    );
}

#[test]
fn an_attribute_loss_stands_where_the_render_reaches_the_node() {
    assert_eq!(
        losses("[x](javascript:y)\n\n{data-marker=x}\n= h\n", Profile::Full),
        entries(&[
            (DENIED, "/children/0/children/0/href"),
            (CARRIER, "/children/1"),
        ])
    );
}

#[test]
fn an_attribute_that_is_never_written_has_no_report() {
    for source in [
        "x\n\n[r]: /u {data-carve-raw=x}\n",
        "x\n\n[^n]: [t]{data-carve-raw=x}\n",
    ] {
        assert_eq!(losses(source, Profile::Full), [], "{source}");
    }
    assert_eq!(
        losses("[t][r]\n\n[r]: /u {data-carve-raw=x}\n", Profile::Full),
        entries(&[(CARRIER, "/children/0/children/0")])
    );
}

#[test]
fn a_term_keeps_an_authored_href_without_a_link_of_its_own() {
    let mut host = Carve::new();
    host.register(extensions::glossary(extensions::GlossaryOptions::default()))
        .unwrap();
    let source = ":term[P]{href=\"/api\" .k data-x=1}\n";
    assert_eq!(
        host.render(source, &RenderOptions::default()).unwrap(),
        "<p><span class=\"term k\" href=\"/api\" data-x=\"1\">P</span></p>"
    );
}

#[test]
fn an_autolink_in_link_text_has_no_destination_to_refuse() {
    assert_eq!(
        render("[o <javascript:9>](/u)\n", &options(Profile::Comment)),
        (
            "<p><a href=\"/u\" rel=\"nofollow ugc\">o javascript:9</a></p>".into(),
            vec![]
        )
    );
}

#[test]
fn refused_links_without_text_write_no_paragraph() {
    for (source, html) in [
        ("[{# c #}](javascript:1)\n", ""),
        ("[](javascript:1)[](javascript:2)\n", ""),
        ("x[](javascript:1)\n", "<p>x</p>"),
        (
            "- [](javascript:1)\n- b\n",
            "<ul>\n  <li></li>\n  <li>b</li>\n</ul>",
        ),
        ("> [](javascript:1)\n", "<blockquote>\n\n</blockquote>"),
    ] {
        let (out, found) = render(source, &options(Profile::Comment));
        assert_eq!(out, html, "{source}");
        assert!(
            found.iter().all(|(code, _)| code == DENIED),
            "{source}: {found:?}"
        );
        assert_eq!(
            found.len(),
            source.matches("javascript").count(),
            "{source}"
        );
    }
}

/// `a `, the inline node and ` b` in one paragraph.
fn around(node: &Value) -> Tree {
    let document = json!({"type": "document", "astVersion": "3.0", "children": [
        {"type": "paragraph", "children": [
            {"type": "text", "value": "a "}, node, {"type": "text", "value": " b"}]}]});
    api::decode_tree(&document.to_string(), &TreeReadOptions::default()).unwrap()
}

#[test]
fn every_output_writes_the_same_text_for_a_refused_node() {
    let text = |value: &str| json!([{"type": "text", "value": value}]);
    let ruby = json!({"type": "ruby", "pairs": [
        {"type": "ruby_pair", "base": text("x"), "annotation": text("y")}]});
    let citation = json!({"type": "citation_group", "raw": "[@k]", "children": [
        {"type": "citation", "key": "k", "namespace": "citation"}]});
    for (node, expected) in [
        (ruby, "a x(y) b"),
        (citation, "a  b"),
        (json!({"type": "caption_number"}), "a  b"),
    ] {
        for node in [
            json!({"type": "link", "href": "javascript:1", "children": [node.clone()]}),
            node,
        ] {
            let tree = around(&node);
            let (html, _) = rendered(&tree, &options(Profile::Comment));
            assert_eq!(html, format!("<p>{expected}</p>"), "{node}");
            assert_eq!(plain(&tree), format!("{expected}\n"), "{node}");
        }
    }
}

fn plain(tree: &Tree) -> String {
    let mut opts = ExportOptions::default();
    opts.profile = Profile::Comment;
    export::to_plain_text(tree, &opts).unwrap().output
}

#[test]
fn an_index_entry_in_a_degraded_block_gives_no_text() {
    let tree = api::parse("= a :index[term] b\n", &ParseOptions::default()).unwrap();
    assert_eq!(plain(&tree), "# a  b\n");
    let opts = options(Profile::Minimal);
    for (mark, shown) in [("=", "#"), (">", "&gt;")] {
        let side = |word: &str| {
            let source = format!("{mark} a :index[one] {word}\n");
            api::parse(&source, &opts.parse_options()).unwrap()
        };
        assert_eq!(
            api::render_diff(&side("b"), &side("c"), &opts).unwrap(),
            format!(
                "<p>{shown} a  <del class=\"carve-diff\">b</del><ins class=\"carve-diff\">c</ins></p>"
            )
        );
    }
}

#[test]
fn a_refused_autolink_is_its_text_in_every_export() {
    let tree = api::parse("<javascript:1>\n", &ParseOptions::default()).unwrap();
    let mut opts = ExportOptions::default();
    opts.profile = Profile::Comment;
    for output in [
        export::to_markdown(&tree, &opts).unwrap().output,
        export::to_plain_text(&tree, &opts).unwrap().output,
        export::to_ansi(&tree, &opts).unwrap().output,
    ] {
        assert_eq!(output, "javascript:1\n");
    }
}

#[test]
fn an_empty_header_column_list_is_one_entry() {
    let source = "{body-rows footer-rows body-header-cols=\"\"}\n|= A |\n|= ^ |\n";
    assert_eq!(
        render(source, &RenderOptions::default()).0,
        "<table>\n  <thead>\n    <tr><th rowspan=\"2\" scope=\"col\">A</th></tr>\n    <tr></tr>\n  </thead>\n</table>"
    );
}
