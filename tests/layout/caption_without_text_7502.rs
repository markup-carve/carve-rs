//! carve#7502: a caption that is written as nothing is left out; a bare `^` line would read back as text (C2-B-146).

use carve::api::{self, Carve, ImportFormat, ImportOptions, LossOptions, Options, WriteOptions};
use serde_json::{Value, json};

const HOSTS: [(&str, &str, &str); 4] = [
    (
        "<figure><img src=\"i.png\" alt=\"x\"><figcaption>",
        "</figcaption></figure>",
        "![x](i.png)\n",
    ),
    (
        "<table><caption>",
        "</caption><tr><td>x</td></tr></table>",
        "| x |\n",
    ),
    (
        "<figure><pre>x</pre><figcaption>",
        "</figcaption></figure>",
        "```\nx\n```\n",
    ),
    (
        "<figure><blockquote>x</blockquote><figcaption>",
        "</figcaption></figure>",
        "> x\n",
    ),
];

fn imported(html: &str) -> (String, Vec<String>) {
    let written = Carve::new()
        .import_from(
            html,
            ImportFormat::Html,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap();
    let losses = written.diagnostics.into_iter();
    let losses = losses.filter(|entry| entry.code == "structure-unspellable");
    (
        written.source,
        losses.map(|entry| entry.path.unwrap_or_default()).collect(),
    )
}

#[test]
fn an_imported_caption_without_text_is_left_out() {
    for (open, close, source) in HOSTS {
        for caption in [
            "",
            " \n ",
            "<p></p>",
            "<!-- c -->",
            "<hr>",
            "<!-- c --><hr>",
            "<hr><hr>",
            "<div><hr></div>",
            "<ul><li><hr></li></ul>",
            "<pre></pre>",
        ] {
            let html = format!("{open}{caption}{close}");
            let (written, losses) = imported(&html);
            assert_eq!(written, source, "{html}");
            assert_eq!(losses[0], "/children/0/caption", "{html}");
            assert!(
                losses.iter().all(|p| p.starts_with("/children/0/caption")),
                "{html}: {losses:?}"
            );
        }
        let html = format!("{open}<img src=\"j.png\" alt=\"y\">{close}");
        assert_eq!(imported(&html).0, format!("{source}^ ![y](j.png)\n"));
    }
}

#[test]
fn a_supplied_caption_that_is_written_as_nothing_is_left_out() {
    let text = |value: &str| json!({"type": "text", "value": value});
    let cases: [(Value, &[&str]); 5] = [
        (json!([text(" ")]), &[]),
        (json!([text("")]), &[]),
        (json!([text(" "), {"type": "soft_break"}, text("\t")]), &[]),
        (
            json!([{"type": "strong", "children": []}]),
            &["/children/0"],
        ),
        (
            json!([text(" "), {"type": "small_caps", "children": [text(" ")]}]),
            &["/children/1"],
        ),
    ];
    for source in ["![x](i.png)\n", "| x |\n", "```\nx\n```\n%% c\n", "> x\n"] {
        for (children, lost) in &cases {
            let doc = Carve::new().parse(source, &Options::default()).unwrap();
            let mut tree: Value = serde_json::from_str(&api::encode_tree(&doc)).unwrap();
            tree["children"][0]["caption"] = json!({"type": "caption",
                "children": [{"type": "paragraph", "children": children}]});
            let tree = api::decode_tree(&tree.to_string()).unwrap();
            let written = Carve::new()
                .write_with_diagnostics(&tree, &WriteOptions::default())
                .unwrap();
            assert_eq!(written.output, source, "{children}");
            let caption = "/children/0/caption";
            let mut want = vec![caption.to_string()];
            want.extend(lost.iter().map(|p| format!("{caption}/children/0{p}")));
            let paths: Vec<String> = written
                .diagnostics
                .into_iter()
                .map(|entry| {
                    assert_eq!(entry.code, "structure-unspellable");
                    entry.path.unwrap_or_default()
                })
                .collect();
            assert_eq!(paths, want, "{source}{children}");
        }
    }
}
