//! Saved editor links after target and paragraph edits (carve#8296).
use carve::api::prosemirror::{PmNode, ProseMirrorOptions, from_prosemirror, to_prosemirror};
use carve::api::{Carve, ParseOptions, WriteOptions};

fn edited(source: &str, edit: impl FnOnce(&mut Vec<PmNode>)) -> String {
    let carve = Carve::new();
    let options = ProseMirrorOptions::default();
    let tree = carve
        .parse(source, &ParseOptions::default())
        .expect("parse");
    let mut doc = to_prosemirror(&tree, &options).expect("load").doc;
    edit(doc.content.as_mut().expect("blocks"));
    let saved = from_prosemirror(&carve, &doc, &options).expect("save");
    carve
        .write(&saved.tree, &WriteOptions::default())
        .expect("write")
}

#[test]
fn removed_targets_keep_their_addresses() {
    for (source, expected) in [
        ("= Head\n\nx [Head][] y\n", "x [Head](#Head) y\n"),
        ("= Head\n\nx [t][Head] y\n", "x [t](#Head) y\n"),
        (
            "{id=\"my id\"}\n= Head\n\nx [t][Head] y\n",
            "x [t](#my%20id) y\n",
        ),
    ] {
        assert_eq!(
            edited(source, |blocks| {
                blocks.remove(0);
            }),
            expected
        );
    }
    for (prefix, href) in [("", "/u"), ("= r\n\n", "/u"), ("= r\n\n", "#old")] {
        let source = format!("{prefix}x [t][r] y\n\n[r]: {href}\n");
        assert_eq!(
            edited(&source, |blocks| {
                blocks.pop();
            }),
            format!("{prefix}x [t]({href}) y\n")
        );
    }
}

#[test]
fn renamed_and_surviving_headings() {
    let source = "= Head\n\nx [t][Head] y\n";
    assert_eq!(
        edited(source, |blocks| {
            blocks[0].content.as_mut().expect("heading")[0].text = Some("New".into());
        }),
        "= New\n\nx [t](#Head) y\n"
    );
    assert_eq!(
        edited(source, |blocks| {
            blocks[1].content.as_mut().expect("paragraph")[0].text = Some("xz ".into());
        }),
        "= Head\n\nxz [t][Head] y\n"
    );
    assert_eq!(
        edited("{#a}\n= Head\n\n{#b}\n= Head\n\nx [Head][] y\n", |blocks| {
            blocks.remove(0);
        }),
        "{#b}\n= Head\n\nx [Head][] y\n"
    );
    assert_eq!(
        edited("{#a}\n= Head\n\nx [Head][] y\n", |blocks| {
            blocks[0]
                .attrs
                .as_mut()
                .expect("attrs")
                .get_mut("carve")
                .expect("carve")["attrs"]["id"] = "b".into();
        }),
        "{#b}\n= Head\n\nx [Head][] y\n"
    );
}

#[test]
fn empty_labels_and_independent_destination_edits() {
    for href in ["/u", "#old"] {
        let source = format!("= r\n\nx [][r] y\n\n[r]: {href}\n");
        assert_eq!(
            edited(&source, |blocks| {
                blocks.pop();
            }),
            format!("= r\n\nx []({href}) y\n")
        );
    }
    for (source, expected) in [
        (
            "= Head\n\nx [one][Head] and [two][Head] y\n",
            "= Head\n\nx [one](/v) and [two][Head] y\n",
        ),
        ("x [one][r] y\n\n[r]: /u\n", "x [one](/v) y\n\n[r]: /u\n"),
    ] {
        assert_eq!(
            edited(source, |blocks| {
                let at = usize::from(source.starts_with('='));
                let text = &mut blocks[at].content.as_mut().expect("paragraph")[1];
                let mark = &mut text.marks.as_mut().expect("marks")[0];
                mark.attrs
                    .as_mut()
                    .expect("attrs")
                    .insert("href".into(), "/v".into());
            }),
            expected
        );
    }
}

#[test]
fn deep_reference_refresh_uses_the_bridge_stack() {
    let open = r#"{"type":"blockquote","content":["#.repeat(195);
    let close = "]}".repeat(195);
    let paragraph = r##"{"type":"paragraph","content":[{"type":"text","text":"x","marks":[{"type":"link","attrs":{"href":"#Head","carve":{"key":"Head","namespace":"link","refForm":"full"}}}]}]}"##;
    let doc = format!(r#"{{"type":"doc","content":[{open}{paragraph}{close}]}}"#);
    from_prosemirror(&Carve::new(), &doc, &ProseMirrorOptions::default()).expect("deep reference");
}

#[test]
fn repeated_references_share_the_resolved_address() {
    use carve::api::ast::Node;
    let carve = Carve::new();
    let options = ProseMirrorOptions::default();
    let source = format!("[first][r] [second][r]\n\n[r]: /{}\n", "a".repeat(8192));
    let tree = carve
        .parse(&source, &ParseOptions::default())
        .expect("parse");
    let doc = to_prosemirror(&tree, &options).expect("load");
    let saved = from_prosemirror(&carve, &doc.doc, &options).expect("save");
    let Node::Paragraph(p) = &saved.tree.document().children[0] else {
        panic!("paragraph")
    };
    let address = |i: usize| {
        let Node::Link(link) = &p.children[i] else {
            panic!("link")
        };
        link.href.as_deref().expect("address").as_ptr()
    };
    assert_eq!(address(0), address(2));
}
