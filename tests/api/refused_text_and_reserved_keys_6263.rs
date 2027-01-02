//! Losses in the order of the render (C2-H-205), and the text of refused inline content (C2-H-163, C2-H-165).

use carve::api::{
    self, Carve, Channel, Element, Error, FormatOptions, IncludeAnswer, Output, ParseOptions,
    Profile, RenderContext, RenderOptions, Renderer, StandardExtension, Tree, TreeReadOptions,
    extensions,
};
use carve::export::{self, ExportOptions};
use carve::include::{Includes, Request};
use carve::options::UrlPolicy;
use serde_json::{Value, json};
use std::sync::Arc;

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
    for written in [
        export::to_markdown(&tree, &opts).unwrap(),
        export::to_plain_text(&tree, &opts).unwrap(),
        export::to_ansi(&tree, &opts).unwrap(),
    ] {
        assert_eq!(written.output, "javascript:1\n");
        let codes: Vec<_> = written
            .diagnostics
            .iter()
            .map(|entry| entry.code.as_str())
            .collect();
        assert_eq!(codes, [DENIED]);
    }
    let tree = api::parse("[o <javascript:9>](/u)\n", &ParseOptions::default()).unwrap();
    assert_eq!(export::to_plain_text(&tree, &opts).unwrap().diagnostics, []);
}

#[test]
fn a_refused_link_without_text_does_not_join_two_marks_in_markdown() {
    let mut opts = ExportOptions::default();
    opts.profile = Profile::Comment;
    for (source, markdown) in [
        ("{*a*}[](javascript:1){*b*}\n", "**a**<strong>b</strong>\n"),
        ("{/a/}[{# c #}](javascript:1){/b/}\n", "*a*<em>b</em>\n"),
        ("{*a*}[x](javascript:1){*b*}\n", "**a**x**b**\n"),
    ] {
        let tree = api::parse(source, &ParseOptions::default()).unwrap();
        let written = export::to_markdown(&tree, &opts).unwrap();
        assert_eq!(written.output, markdown, "{source}");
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

#[test]
fn a_refused_address_does_not_read_as_a_link_in_markdown() {
    let mut options = ExportOptions::default();
    options.profile = Profile::Comment;
    options.url_policy = UrlPolicy::Deny(vec!["https".into(), "mailto".into()]);
    for (source, markdown) in [
        (
            "<https://example.com> <a@b.example>\n",
            "https\\://example.com a<!---->@b.example\n",
        ),
        ("[www.example.com](https:x)\n", "www\\.example.com\n"),
        ("a[https](https:x)://b.example\n", "ahttps://b.example\n"),
        ("[https](https:x)://b.example\n", "https\\://b.example\n"),
        ("[\\_a](https:x)[b\\_](https:x)\n", "\\_ab\\_\n"),
        (
            "[\\_\\_a](https:x) [b\\_\\_](https:x)\n",
            "\\_\\_a b\\_\\_\n",
        ),
        ("<https://x.y/_a> b\\_\n", "https\\://x.y/\\_a b\\_\n"),
        // The mark closes in front of a letter, not of the bracket of a link.
        ("*a!*<https://b.c>\n", "<strong>a!</strong>https\\://b.c\n"),
        ("*a!*[b](https:x)\n", "<strong>a!</strong>b\n"),
        ("*a!*[b](/x)\n", "**a!**[b](/x)\n"),
    ] {
        let tree = api::parse(source, &ParseOptions::default()).unwrap();
        let written = export::to_markdown(&tree, &options).unwrap();
        assert_eq!(written.output, markdown, "{source}");
    }
}

#[test]
fn a_bidi_control_does_not_hide_a_refused_address_from_the_escapes() {
    let mut options = ExportOptions::default();
    options.profile = Profile::Comment;
    options.url_policy = UrlPolicy::Deny(vec!["https".into()]);
    let tree = around(&json!({
        "type": "autolink", "href": "https://b.example", "text": "https:\u{202a}//b.example"}));
    let written = export::to_markdown(&tree, &options).unwrap();
    assert_eq!(written.output, "a https\\://b.example b\n");
}

#[test]
fn a_denied_value_of_a_definition_is_reported_at_each_use() {
    let mut options = options(Profile::Full);
    options.url_policy = UrlPolicy::Deny(vec!["https".into()]);
    let source = "[x][r] [y][r]\n\n[r]: https://a.test {ping=\"https://e.test\"}\n";
    let out = api::render_with_diagnostics(source, &options).unwrap();
    let found = out.diagnostics.iter().map(|entry| {
        let range = entry.range.as_ref().unwrap();
        let written = &source[range.start_offset..range.end_offset];
        (entry.code.as_str(), entry.path.as_deref().unwrap(), written)
    });
    assert_eq!(
        found.collect::<Vec<_>>(),
        [
            (DENIED, "/children/0/children/0", "https://e.test"),
            (DENIED, "/children/0/children/0/href", "https://a.test"),
            (DENIED, "/children/0/children/2", "https://e.test"),
            (DENIED, "/children/0/children/2/href", "https://a.test"),
        ]
    );
}

#[test]
fn a_denied_value_of_a_definition_is_found_by_its_key() {
    let mut options = options(Profile::Full);
    options.url_policy = UrlPolicy::Deny(vec!["https".into()]);
    for (attributes, before) in [
        (
            r#"ping="https://e.test" title="https://e.test""#,
            "{ping=\"",
        ),
        (
            r#"title="https://e.test" ping="https://e.test""#,
            " ping=\"",
        ),
        ("title='https://e.test' ping='https://e.test'", " ping='"),
    ] {
        let source = format!("[x][r]\n\n[r]: /u {{{attributes}}}\n");
        let out = api::render_with_diagnostics(&source, &options).unwrap();
        let [entry] = &out.diagnostics[..] else {
            panic!("{source}: {:?}", out.diagnostics);
        };
        let range = entry.range.as_ref().unwrap();
        assert_eq!(
            &source[range.start_offset..range.end_offset],
            "https://e.test"
        );
        assert!(source[..range.start_offset].ends_with(before), "{source}");
    }
}

#[test]
fn a_loss_of_a_definition_names_the_attribute_that_wins() {
    let mut options = options(Profile::Full);
    options.url_policy = UrlPolicy::Deny(vec!["https".into()]);
    // The mark stands before the attribute that wins.
    for definition in [
        "{ping=\"/abc\"}\n[r]: /u {@ping=\"https://a\"}",
        "{ping=\"https://a\"}\n[r]: /u {@ping=\"https://a\"}  ",
        "{ping=\"https://a\"}\n[r]: /u \"t\" {@ping=\"https://a\"}",
        "{ping=\"https://a\"}\n[r]: /u\n  {@ping=\"https://a\"}",
        "{ping=\"https://a\"}\n[r]: /u\n  \"t\" {@ping=\"https://a\"}",
        "{@ping=\"https://a\"}\n[r]: /u {title=t}",
        "{data-marker=x}\n[r]: /u {@data-marker=x}",
        "{ping=\"https://a\"}\n%% c\n{@ping=\"https://a\"}\n[r]: /u",
        "{@ping=\"https://a\"}\n%% {ping=\"/old\"}\n[r]: /u",
        "{@data-marker=x}\n  %% {data-marker=x}\n[r]: /u",
        // These blocks are the destination, its end, or a part of the title.
        "{@ping=\"https://a\"}\n[r]: {ping=abc}",
        "{@ping=\"https://a\"}\n[r]: /u{ping=abc}",
        "{@data-marker=x}\n[r]: /u{data-marker=x}",
        "{a=1}\n%% c\n{@data-marker=x}\n[r]: /u{data-marker=x}",
        "{@ping=\"https://a\"}\n[r]: /u \"t {ping=abc}\"",
    ] {
        let marked = format!("[x][r]\n\n{definition}\n\ny\n");
        let (source, expected) = (marked.replace('@', ""), marked.find('@').unwrap());
        let out = api::render_with_diagnostics(&source, &options).unwrap();
        let [entry] = &out.diagnostics[..] else {
            panic!("{source}: {:?}", out.diagnostics);
        };
        let found = entry.range.as_ref().unwrap().start_offset;
        // The range of a denied value starts behind its key.
        let key = if entry.code.as_str() == DENIED {
            "ping=\"".len()
        } else {
            0
        };
        assert_eq!(found, expected + key, "{source}");
    }
}

#[test]
fn a_snippet_use_keeps_the_place_of_a_definition_attribute() {
    let source = "{$v}: [x][r]\n\nx {{ $v }}\n\n[r]: /u {data-marker=x}\n";
    let out = api::render_with_diagnostics(source, &RenderOptions::default()).unwrap();
    let ranges = out.diagnostics.iter().map(|entry| {
        let range = entry.range.as_ref().unwrap();
        (
            entry.code.to_string(),
            &source[range.start_offset..range.end_offset],
        )
    });
    assert_eq!(
        ranges.collect::<Vec<_>>(),
        [(CARRIER.to_string(), "data-marker=x")]
    );
}

fn tabs_losses(source: &str) -> Vec<(String, String)> {
    standard_losses(StandardExtension::Tabs, source, "b\n")
}

/// The losses of `source`, whose includes all hold `file`.
fn standard_losses(
    extension: StandardExtension,
    source: &str,
    file: &str,
) -> Vec<(String, String)> {
    let mut host = Carve::new();
    host.enable_standard(extension, true).unwrap();
    let mut options = RenderOptions::default();
    let file = file.to_string();
    options.includes = Some(Includes::new(Arc::new(move |request: &Request<'_>| {
        let text = file.clone().into_bytes();
        Ok(IncludeAnswer::new(text, request.path.to_string()))
    })));
    let out = host.render_with_diagnostics(source, &options).unwrap();
    let entries = out.diagnostics.into_iter();
    let losses = entries.map(|entry| (entry.code.to_string(), entry.path.unwrap_or_default()));
    losses.collect()
}

#[test]
fn a_tab_reports_its_attribute_beside_an_include() {
    let expected = entries(&[
        (CARRIER, "/children/0/slots/tabs/0"),
        (CARRIER, "/children/0/slots/tabs/1"),
    ]);
    for body in ["b", "{{ f.crv }}"] {
        let tab = format!("{{data-marker=x}}\n::: tab \"A\"\n{body}\n:::\n");
        let source = format!(":::: tabs\n{tab}{tab}::::\n");
        assert_eq!(tabs_losses(&source), expected, "{body}");
    }
}

#[test]
fn a_tab_set_reports_its_output_before_its_attribute() {
    assert_eq!(
        tabs_losses(
            "{href=\"javascript:x\" data-marker=x}\n:::: tabs\n{data-marker=y}\n::: tab \"A\"\nb\n:::\n::::\n"
        ),
        entries(&[
            (DENIED, "/children/0"),
            (CARRIER, "/children/0"),
            (CARRIER, "/children/0/slots/tabs/0"),
        ])
    );
}

/// The output of a block is open while the blocks of its slot are written.
#[test]
fn nested_blocks_report_their_output_and_attributes_from_the_outside_in() {
    let block = |fence: &str, body: &str| {
        let attrs = "{href=\"javascript:x\" data-marker=x}";
        format!("{attrs}\n{fence} details \"S\"\n{body}\n{fence}\n")
    };
    let inner = format!("{}\n[x](javascript:y)\n", block(":::", "[x](javascript:z)"));
    let codes = [DENIED, CARRIER, DENIED, CARRIER, DENIED, DENIED];
    for (body, file) in [(inner.as_str(), ""), ("{{ f.crv }}", inner.as_str())] {
        let losses = standard_losses(StandardExtension::Details, &block("::::", body), file);
        let found: Vec<_> = losses.iter().map(|(code, _)| code.as_str()).collect();
        assert_eq!(found, codes, "{body}: {losses:?}");
        assert_eq!(
            losses.get(1).map(|(_, path)| path.as_str()),
            Some("/children/0")
        );
    }
}

#[derive(Clone)]
struct ReadsTwice;

impl Renderer for ReadsTwice {
    fn render(&self, node: &api::ast::Node, cx: &RenderContext<'_>) -> Result<Output, Error> {
        assert!(cx.attributes(node).is_empty());
        Ok(Element::new("div")
            .with_attributes(cx.attributes(node))
            .into())
    }
}

/// Reads its own attributes and those of its first body block, each twice.
#[derive(Clone)]
struct ReadsChild;

impl Renderer for ReadsChild {
    fn render(&self, node: &api::ast::Node, cx: &RenderContext<'_>) -> Result<Output, Error> {
        let api::ast::Node::BlockExtension(details) = node else {
            return Err(Error::option("renderer", "details"));
        };
        let body = details.slots.as_ref().and_then(|slots| slots.get("body"));
        let child = body.and_then(|body| body.as_slice().first()).unwrap();
        for read in [child, node, child, node] {
            assert!(cx.attributes(read).is_empty());
        }
        Ok(Element::new("div").into())
    }
}

/// Reads the attributes of its second body block alone.
#[derive(Clone)]
struct ReadsSecond;

/// Reads the attributes of its first body block, then returns the body.
#[derive(Clone)]
struct ReadsAndReturns;

/// Reads the first span of its body, then returns the second one.
#[derive(Clone)]
struct ReadsOther;

impl Renderer for ReadsOther {
    fn render(&self, node: &api::ast::Node, cx: &RenderContext<'_>) -> Result<Output, Error> {
        let api::ast::Node::Paragraph(paragraph) = &body(node)[0] else {
            return Err(Error::option("renderer", "paragraph"));
        };
        let is_span = |node: &&api::ast::Node| matches!(node, api::ast::Node::Span(_));
        let spans: Vec<_> = paragraph.children.iter().filter(is_span).collect();
        assert!(cx.attributes(spans[0]).is_empty());
        let second = std::slice::from_ref(spans[1]);
        Ok(Element::new("div").with_child(cx.inlines(second)).into())
    }
}

/// Reads the attributes of the last inline of its body, then returns the body.
#[derive(Clone)]
struct ReadsSpan;

impl Renderer for ReadsSpan {
    fn render(&self, node: &api::ast::Node, cx: &RenderContext<'_>) -> Result<Output, Error> {
        let api::ast::Node::Paragraph(paragraph) = &body(node)[0] else {
            return Err(Error::option("renderer", "paragraph"));
        };
        let span = paragraph.children.last().unwrap();
        assert!(matches!(span, api::ast::Node::Span(_)));
        assert!(cx.attributes(span).is_empty());
        Ok(Element::new("div").with_child(cx.blocks(body(node))).into())
    }
}

fn body(node: &api::ast::Node) -> &[api::ast::Node] {
    let api::ast::Node::BlockExtension(details) = node else {
        return &[];
    };
    let body = details.slots.as_ref().and_then(|slots| slots.get("body"));
    body.map_or(&[], |body| body.as_slice())
}

impl Renderer for ReadsSecond {
    fn render(&self, node: &api::ast::Node, cx: &RenderContext<'_>) -> Result<Output, Error> {
        assert!(cx.attributes(&body(node)[1]).is_empty());
        Ok(Element::new("div").into())
    }
}

impl Renderer for ReadsAndReturns {
    fn render(&self, node: &api::ast::Node, cx: &RenderContext<'_>) -> Result<Output, Error> {
        assert!(cx.attributes(node).is_empty());
        assert!(cx.attributes(&body(node)[0]).is_empty());
        Ok(Element::new("div").with_child(cx.blocks(body(node))).into())
    }
}

#[test]
fn a_read_attribute_is_lost_at_its_own_node_and_once() {
    let source =
        "{data-marker=x}\n::: details \"S\"\n{data-marker=x}\nx\n\n{data-marker=x}\ny\n:::\n";
    let own = (CARRIER, "/children/0");
    let first = (CARRIER, "/children/0/slots/body/0");
    let second = (CARRIER, "/children/0/slots/body/1");
    assert_eq!(details_losses(source, &ReadsSecond), entries(&[second]));
    assert_eq!(
        details_losses(source, &ReadsAndReturns),
        entries(&[own, first, second])
    );
    // A snippet moves the nodes behind its use.
    let source = "{$v}: a *b*\n\n::: details \"S\"\n{{ $v }} [z]{data-marker=x}\n:::\n";
    let losses = details_losses(source, &ReadsSpan);
    assert_eq!(losses.len(), 1, "{losses:?}");
    // The copies of a snippet are equal and have no position.
    let source = "{$v}: [z]{data-marker=x}\n\n::: details \"S\"\na {{ $v }} b {{ $v }}\n:::\n";
    let losses = details_losses(source, &ReadsOther);
    assert_eq!(losses.len(), 2, "{losses:?}");
}

fn details_losses(
    source: &str,
    renderer: &(impl Renderer + Clone + 'static),
) -> Vec<(String, String)> {
    let mut bundle = extensions::details(extensions::DetailsOptions::default()).without_renderers();
    let extensions = bundle.extensions.into_iter();
    bundle.extensions = extensions
        .map(|extension| extension.with_renderer(Channel::Interactive, renderer.clone()))
        .collect();
    let mut host = Carve::new();
    host.register(bundle).unwrap();
    let out = host
        .render_with_diagnostics(source, &RenderOptions::default())
        .unwrap();
    let found = out.diagnostics.into_iter();
    let losses = found.map(|entry| (entry.code.to_string(), entry.path.unwrap_or_default()));
    losses.collect()
}

#[test]
fn a_renderer_that_reads_attributes_twice_loses_them_once_per_node() {
    let own = (CARRIER, "/children/0");
    let held = (CARRIER, "/children/0/slots/body/0");
    let source = "{data-marker=x}\n::: details \"S\"\nx\n:::\n";
    assert_eq!(details_losses(source, &ReadsTwice), entries(&[own]));
    for key in ["x", "y"] {
        let source =
            format!("{{data-marker=x}}\n::: details \"S\"\n{{data-marker={key}}}\nx\n:::\n");
        assert_eq!(
            details_losses(&source, &ReadsTwice),
            entries(&[own]),
            "{key}"
        );
        assert_eq!(
            details_losses(&source, &ReadsChild),
            entries(&[own, held]),
            "{key}"
        );
    }
    let source = "::: details \"S\"\n{data-marker=x}\nx\n\n{data-marker=x}\ny\n:::\n";
    assert_eq!(details_losses(source, &ReadsChild), entries(&[held]));
}

#[test]
fn an_empty_header_column_list_keeps_the_table_keys() {
    let source = "{body-rows body-header-cols header-rows=1 footer-rows=1}\n|= A |\n|= B |\n";
    let written = Carve::new()
        .format(source, &FormatOptions::default())
        .unwrap();
    assert_eq!(written, source);
}

#[test]
fn each_highlighted_panel_of_a_code_group_reports_its_attribute() {
    let panel = "{data-marker=x selected}\n```js\na\n```\n^ cap\n\n";
    let source = format!("::: code-group\n{panel}{panel}:::\n");
    for mode in [
        extensions::CodeGroupMode::Css,
        extensions::CodeGroupMode::Aria,
    ] {
        let mut group = extensions::CodeGroupOptions::default();
        group.mode = mode;
        group.highlighter = Some(extensions::Highlighter::new(|request| {
            Some(format!("<pre>{}</pre>", request.code))
        }));
        let mut host = Carve::new();
        host.register(extensions::code_group(group)).unwrap();
        let out = host
            .render_with_diagnostics(&source, &RenderOptions::default())
            .unwrap();
        assert!(!out.html.contains("<figure selected"), "{}", out.html);
        let paths: Vec<_> = out
            .diagnostics
            .iter()
            .filter_map(|entry| entry.path.as_deref())
            .collect();
        assert_eq!(
            paths,
            ["/children/0/slots/panels/0", "/children/0/slots/panels/1"]
        );
    }
}
