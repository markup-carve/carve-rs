//! carve#7054: the 0.1.14 test `src/markdown_import/markdown_native_destination_tests.rs`
//! with its 128-row fixture, run through the 0.2 GFM import. The ruling keeps
//! the 0.1 recovery of an unmatched `(` before a title: `[a](/x( "t")` links
//! to `/x(` with title `t`.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions, Options};
use html5ever::tendril::TendrilSink;
use markup5ever_rcdom::{Handle, NodeData, RcDom};
use serde_json::{Value, json};

fn percent_decoded(value: &str) -> String {
    let b = value.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut at = 0;
    while at < b.len() {
        let hex = value
            .get(at + 1..at + 3)
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match (b[at], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                at += 3;
            }
            (c, _) => {
                out.push(c);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn node_shape(node: &Handle) -> Value {
    if let NodeData::Text { contents } = &node.data {
        let normalized = regex::Regex::new(r"[\t\n\r\x0c ]+")
            .unwrap()
            .replace_all(contents.borrow().as_ref(), " ")
            .into_owned();
        return json!(normalized);
    }
    let (name, mut attrs) = match &node.data {
        NodeData::Document => ("#document-fragment".to_owned(), Vec::new()),
        NodeData::Element { name, attrs, .. } => (
            name.local.to_string(),
            attrs
                .borrow()
                .iter()
                .filter_map(|attr| {
                    let key = attr.name.local.to_string();
                    if key == "scope" && attr.value.as_ref() == "col" {
                        return None;
                    }
                    let mut value = attr.value.to_string();
                    // 0.2 keeps destination characters that 0.1 percent-encoded (carve#7043).
                    if matches!(key.as_str(), "href" | "src") {
                        value = percent_decoded(&value);
                    }
                    Some((key, value))
                })
                .collect::<Vec<_>>(),
        ),
        _ => panic!("unexpected HTML node"),
    };
    attrs.sort();
    let children = node.children.borrow();
    let values = children.iter().filter(|child| {
        !matches!(&child.data, NodeData::Text { contents } if
            matches!(name.as_str(), "#document-fragment" | "html" | "head" | "body" | "blockquote" | "ul" | "ol" | "table" | "thead" | "tbody" | "tr") &&
            contents.borrow().trim_matches([' ', '\t', '\n', '\r', '\x0c']).is_empty())
    }).map(node_shape).collect::<Vec<_>>();
    if name == "p"
        && values.len() == 1
        && matches!(&children[0].data, NodeData::Element { name, .. } if &*name.local == "img")
    {
        return values.into_iter().next().unwrap();
    }
    json!([name, attrs, values])
}

fn shape(html: &str) -> Value {
    let dom =
        html5ever::parse_document(RcDom::default(), html5ever::ParseOpts::default()).one(html);
    node_shape(&dom.document)
}

#[test]
fn native_markdown_destinations_match_shared_controls() {
    // Fixture rows 110-127 record the 0.1 link. Ruling A of carve#7194
    // replaces that reading with GFM text; the shared fixture stays read-only.
    let angle_text = [
        "<p>[a](&lt;a<br>\nb&gt;)</p>",
        "<p>[a](&lt;a<br>\nb&gt; \"t\")</p>",
        "<blockquote><p>[a](&lt;a<br>\nb&gt;)</p></blockquote>",
        "<ul><li>[a](&lt;a<br>\nb&gt;)</li></ul>",
        "<p>![a](&lt;a<br>\nb&gt;)</p>",
        "<p><a href=\"/u\">o [a](&lt;a<br>\nb&gt;) p</a></p>",
        "<ul><li>[a](&lt;a<br>\nb&gt;)</li><li>c</li></ul>",
        "<p>[a](&lt;a<br>\nb&gt;) <code>c d</code> tail\nlast</p>",
        "<p>[a](&lt;a<br>\nb&gt;) <a href=\"/x\" title=\"t\">c</a></p>",
        "<p>[a](&lt;a<br>\nb&gt;)</p>",
        "<p>[a](&lt;a<br>\nb&gt;)</p>",
        "<ul><li>[a](&lt;a<br>\nb&gt;)</li></ul>",
        "<blockquote><p>[a](&lt;a<br>\nb&gt;)</p></blockquote>",
        "<blockquote><p>[a](&lt;a<br>\nb&gt;)</p></blockquote>",
        "<blockquote><p>see <a href=\"https://example.com/some/long/path\">https://example.com/some/long/path</a> [a](&lt;a<br>\nb&gt;)</p></blockquote>",
        "<blockquote><p>x\nlazy <a href=\"https://example.com/long\">https://example.com/long</a> [a](&lt;a<br>\nb&gt;)</p></blockquote>",
        "<ul>\n  <li>\n    <ul>\n      <li>[a](&lt;a<br>\nb&gt;)</li>\n    </ul>\n  </li>\n</ul>",
        "<blockquote><blockquote><p>[a](&lt;a<br>\nb&gt;)</p></blockquote></blockquote>",
    ];
    let rows: Value =
        serde_json::from_str(include_str!("../data/markdown-native-destinations.json")).unwrap();
    let carve = Carve::new();
    // Row 61 compares the authored span as raw HTML, as the 0.1 renderer wrote it.
    let options = {
        let mut value = Options::default();
        value.raw_html = true;
        value
    };
    let mut failures = Vec::new();
    for (index, row) in rows.as_array().unwrap().iter().enumerate() {
        // Row 107 is carve#7150: a shortcut whose text differs from its key is written in full.
        if index == 107 {
            continue;
        }
        let source = row["source"].as_str().unwrap();
        let expected = if (110..=127).contains(&index) {
            angle_text[index - 110]
        } else {
            row["carveHtml"]
                .as_str()
                .or_else(|| row["html"].as_str())
                .unwrap()
        };
        let imported = carve
            .import_from(
                source,
                ImportFormat::Gfm,
                &ImportOptions::default(),
                &LossOptions::default(),
            )
            .map(|result| result.source);
        let actual = imported
            .as_deref()
            .map_or_else(|e| format!("{e:?}"), |s| carve.render(s, &options).unwrap());
        if shape(&actual) != shape(expected) {
            failures.push((index, source.to_owned(), actual));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

fn import(source: &str) -> carve::api::Imported {
    Carve::new()
        .import_from(
            source,
            ImportFormat::Gfm,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
}

fn imported(source: &str) -> String {
    import(source).source
}

fn html(source: &str) -> String {
    Carve::new()
        .render_tree(&import(source).tree, &Options::default())
        .unwrap()
}

// carve-js `import/test/gfm-01-port.test.ts`, the carve#7054 case.
#[test]
fn recovers_unmatched_destination_openers_before_titles() {
    assert!(html("[a](/x( \"t\")").contains("href=\"/x(\" title=\"t\""));
    assert!(html("![a](/x( \"t\")").contains("src=\"/x(\""));
    assert!(html("![a](/x( \"t\")").contains("title=\"t\""));
    assert!(html("[a](/x(( (t))").contains("href=\"/x((\" title=\"t\""));
    assert!(html("[a\nb](/x( \"t\")").contains("href=\"/x(\" title=\"t\""));
    assert!(!html("[a\n\nb](/x( \"t\")").contains("href=\"/x(\""));
    assert!(imported("`[a](/x( \"t\")`").contains("`[a](/x( \"t\")`"));
    assert!(html("[a](/x( \"hello\n  world\")").contains("href=\"/x(\" title=\"hello world\""));
}

#[test]
fn leaves_angle_destinations_with_line_breaks_as_text_carve_7194() {
    assert_eq!(imported("[a](<a\\\nb>)"), "[a](<a\\\nb>)\n");
    assert_eq!(html("[a](<a\\\nb>)"), "<p>[a](&lt;a<br>\nb&gt;)</p>");
    for input in [
        "> x\nlazy [a](<a\\\n> b>)",
        "> start\nlazy\nlazy [a](<x\\\n> y>)",
        "> start\n>\nlazy [a](<x\\\n> y>)",
        "[a]( <a\\\r\nb>)",
        "[a](<x\\\ny>\n \"t\")",
        "[a](<x<y\\\nz>)",
        "[[b](c) a](<x\\\ny>)",
        "[a](<x[b](y\\\nz>)",
        "  > [a](<x\\\n    > y>)",
        "![a](<x\\\ny>)",
    ] {
        assert!(!html(input).contains("%5C%0A"), "{input:?}");
        assert!(!html(input).contains("%5C%0D"), "{input:?}");
    }
    let mixed = html("[a](<x<y\\\nz>) [b](<q\\\nr>)");
    assert!(!mixed.contains("<a "));
    let autolink_tail = html("[a <http://e.com/](x(> \"t\")");
    assert!(autolink_tail.contains("href=\"http://e.com/"));
    assert!(!autolink_tail.contains("%5C("));
    assert_eq!(imported("[x] a](<b\\\nc>)"), "[x] a](<b\\\nc>)\n");
    assert_eq!(
        imported("[a](<x\\\ny>)\n\n[a]: /good"),
        "[a][](<x\\\ny>)\n\n[a]: /good\n"
    );
    assert_eq!(imported("[a](\n<x\\\ny>)"), "[a](\n<x\\\ny>)\n");
    assert_eq!(
        imported("[a](\n<x\\\ny>)\n\n[a]: /good"),
        "[a][](\n<x\\\ny>)\n\n[a]: /good\n"
    );
    assert_eq!(
        imported("x\\\\|y\n\n[a](<x\\\ny>)\n\n[a]: /good"),
        "x\\\\|y\n\n[a][](<x\\\ny>)\n\n[a]: /good\n"
    );
}

#[test]
fn leaves_frontmatter_and_math_alone() {
    assert!(imported("---\ntitle: [a](/x( \"t\")\n---\n").contains("title: [a](/x( \"t\")\n"));
    assert!(imported("---\ntitle: [a](<x\\\ny>)\n---\n").contains("title: [a](<x\\\ny>)\n"));
    let math = Carve::new()
        .import_from(
            "$[a](/x( \"t\")$",
            ImportFormat::Gfm,
            &{
                let mut value = ImportOptions::default();
                value.math = true;
                value
            },
            &LossOptions::default(),
        )
        .unwrap();
    assert!(math.source.contains("[a](/x( \"t\")"));
}
