use carve::api::{
    self, Carve, DocumentTransform, Error, Extension, ExtensionDeclaration, Options,
    StreamingSession, Tree,
};

fn assert_full(session: &StreamingSession, source: &[u8]) {
    let options = Options::default();
    let snapshot = session.snapshot();
    let expected_tree = api::parse(source, &options).unwrap();
    let expected_html = api::render(source, &options).unwrap();
    assert_eq!(
        api::encode_tree(&snapshot.tree),
        api::encode_tree(&expected_tree),
        "source: {source:?}"
    );
    assert_eq!(snapshot.html, expected_html, "source: {source:?}");
    assert!(snapshot.changed.is_empty());
}

#[test]
fn every_byte_split_of_shared_streaming_cases_matches_a_full_parse() {
    let cases = [
        "",
        "One [later][].\n\n[later]: /resolved",
        "```js\nconst x = 1\n```\n^ Example\n\nAfter",
        "- Parent\n  > Quote\n  > continued\n\n- Next",
        "# Café ☃\n\nAn end.",
        "See [^n].\n\n[^n]: A note.",
    ];
    for case in cases {
        let bytes = case.as_bytes();
        for split in 0..=bytes.len() {
            let mut session = StreamingSession::new(Options::default()).unwrap();
            let first = session.append(&bytes[..split]).unwrap();
            assert_full(&session, &bytes[..split]);
            let _second = session.append(&bytes[split..]).unwrap();
            assert_full(&session, bytes);
            assert!(session.finish().changed.is_empty());
            assert_full(&session, bytes);
            assert!(
                matches!(session.append("x"), Err(Error::Option { option, .. }) if option == "session")
            );
            assert_eq!(
                api::encode_tree(&first.tree),
                api::encode_tree(&api::parse(&bytes[..split], &Options::default()).unwrap())
            );
        }
    }
}

#[test]
fn a_later_definition_marks_the_old_block_as_changed() {
    let mut session = StreamingSession::new(Options::default()).unwrap();
    let first = session.append("See [target][].\n\n").unwrap();
    assert_eq!(first.html, "<p>See [target][].</p>");
    assert_eq!(first.changed, vec![0]);
    let second = session.append("[target]: /later").unwrap();
    assert_eq!(second.html, "<p>See <a href=\"/later\">target</a>.</p>");
    assert_eq!(second.changed, vec![0, 1]);
    assert_eq!(first.html, "<p>See [target][].</p>");
}

#[test]
fn a_later_heading_edit_marks_an_earlier_cross_reference() {
    let mut session = StreamingSession::new(Options::default()).unwrap();
    let first = session.append("See </#t>.\n\n{#t}\n= Foo").unwrap();
    assert!(first.html.contains("href=\"#t\">Foo</a>"));
    let second = session.append("bar").unwrap();
    assert!(second.html.contains("href=\"#t\">Foobar</a>"));
    assert_eq!(second.changed, vec![0, 1]);
    assert_eq!(
        second.html,
        api::render("See </#t>.\n\n{#t}\n= Foobar", &Options::default()).unwrap()
    );
}

#[test]
fn a_later_snippet_definition_marks_an_earlier_use() {
    let mut session = StreamingSession::new(Options::default()).unwrap();
    let first = session.append("See {{ $v }}.\n\n").unwrap();
    assert_eq!(first.html, "<p>See {{ $v }}.</p>");
    let second = session.append("{$v}: X").unwrap();
    assert_eq!(second.html, "<p>See X.</p>");
    assert_eq!(second.changed, vec![0, 1]);
}

#[test]
fn a_later_glossary_definition_marks_an_earlier_term() {
    let mut host = Carve::new();
    host.enable_standard("carve.glossary", true).unwrap();
    let options = Options::default();
    let mut session = host.create_streaming_session(options.clone()).unwrap();
    let first = session.append("See :term[API].\n\n").unwrap();
    let second = session
        .append("::: glossary\n:: API\n: An interface.\n:::\n")
        .unwrap();
    assert_ne!(first.html, second.html);
    assert_eq!(second.changed, vec![0, 1]);
    assert_eq!(
        second.html,
        host.render(
            "See :term[API].\n\n::: glossary\n:: API\n: An interface.\n:::\n",
            &options
        )
        .unwrap()
    );
}

#[test]
fn adjacent_roundtrip_definitions_change_the_first_rendered_run() {
    let mut options = Options::default();
    options.roundtrip = true;
    for (first, second) in [
        ("*[A]: One\n", "*[B]: Two\n"),
        ("{$a}: One\n", "{$b}: Two\n"),
    ] {
        let mut session = StreamingSession::new(options.clone()).unwrap();
        let before = session.append(first).unwrap();
        let after = session.append(second).unwrap();
        assert_ne!(before.html, after.html);
        assert_eq!(after.changed, vec![0, 1], "{first:?} then {second:?}");
        let source = format!("{first}{second}");
        assert_eq!(after.html, api::render(&source, &options).unwrap());
    }
}

struct DropAll;

impl DocumentTransform for DropAll {
    fn transform(&self, _view: Tree) -> Result<Tree, Error> {
        api::decode_tree(r#"{"type":"document","astVersion":"2.0","children":[]}"#)
    }
}

#[test]
fn a_host_transform_removing_blocks_still_marks_the_source_tree_change() {
    let mut declaration = ExtensionDeclaration::new("", "");
    declaration.name = "ex.drop".into();
    declaration.version = "1".into();
    let mut extension = Extension::new(declaration);
    extension.transform = Some(Box::new(DropAll));
    let mut host = Carve::new();
    host.register_extension(extension).unwrap();
    let mut session = host.create_streaming_session(Options::default()).unwrap();
    let first = session.append("A").unwrap();
    assert_eq!(first.tree.document().children.len(), 1);
    assert!(first.html.is_empty());
    assert_eq!(first.changed, vec![0]);
    let second = session.append("B").unwrap();
    assert_eq!(second.changed, vec![0]);
}

#[test]
fn generated_siblings_and_containers_match_full_parse() {
    let bodies = [
        "A /word/.",
        "See [later][].\n\n[later]: /url",
        "```rs\ncode\n```\n^ Caption",
        "|= Name |= Qty |\n| Apples | 2 |",
        "See [^n].\n\n[^n]: Note.",
        "# Café ☃",
        "::: note\nContent\n:::",
        "First\nsecond",
    ];
    let openers = [
        "",
        "= Head\n\n",
        "> Quote\n\n",
        "- Item\n\n",
        "```\nfence\n```\n\n",
    ];
    let closers = ["", "\n\nEnd", "\n\n*Strong*", "\n\n> Tail", "\n\n- Tail"];
    let mut checked = 0;
    for (a, body) in bodies.iter().enumerate() {
        for (b, opener) in openers.iter().enumerate() {
            for (c, closer) in closers.iter().enumerate() {
                for separator in ["\n\n", "\r\n\r\n", "\n \n", "\n\t\n", "\n\n\n"] {
                    let source = format!("{opener}{body}{separator}Sibling {a}{b}{c}.{closer}");
                    let bytes = source.as_bytes();
                    let first = bytes.len() / 3;
                    let second = bytes.len() * 2 / 3;
                    let mut session = StreamingSession::new(Options::default()).unwrap();
                    session.append(&bytes[..first]).unwrap();
                    assert_full(&session, &bytes[..first]);
                    session.append(&bytes[first..second]).unwrap();
                    assert_full(&session, &bytes[..second]);
                    session.append(&bytes[second..]).unwrap();
                    assert_full(&session, bytes);
                    checked += 1;
                }
            }
        }
    }
    assert_eq!(checked, 1000);
}

#[test]
fn host_extensions_keep_the_full_parse_contract() {
    let mut host = Carve::new();
    host.enable_standard("carve.tabs", true).unwrap();
    let options = Options::default();
    let mut session = host.create_streaming_session(options.clone()).unwrap();
    let source = b"::: tabs\n::: tab One\nA\n:::\n:::";
    let first = session.append(&source[..source.len() / 2]).unwrap();
    assert_eq!(
        api::encode_tree(&first.tree),
        api::encode_tree(&host.parse(&source[..source.len() / 2], &options).unwrap())
    );
    let second = session.append(&source[source.len() / 2..]).unwrap();
    assert_eq!(
        api::encode_tree(&second.tree),
        api::encode_tree(&host.parse(source.as_slice(), &options).unwrap())
    );
    assert_eq!(
        second.html,
        host.render(source.as_slice(), &options).unwrap()
    );
}

#[test]
fn pinned_clause_sources_with_default_options_match_selected_byte_splits() {
    let text = include_str!("../spec-conformance/clause-cases.json");
    let mut parser = serde_json::Deserializer::from_str(text);
    parser.disable_recursion_limit();
    let corpus: serde_json::Value = serde::Deserialize::deserialize(&mut parser).unwrap();
    let cases = corpus["cases"].as_array().unwrap();
    let mut count = 0;
    for case in cases {
        if case["options"].as_object().is_some_and(|o| !o.is_empty())
            || case["files"].as_object().is_some_and(|o| !o.is_empty())
        {
            continue;
        }
        let bytes = if let Some(input) = case["input"].as_str() {
            input.as_bytes().to_vec()
        } else if let Some(hex) = case["inputBytes"].as_str() {
            let plain: String = hex.chars().filter(|c| !c.is_whitespace()).collect();
            plain
                .as_bytes()
                .chunks_exact(2)
                .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
                .collect()
        } else {
            continue;
        };
        let Ok(full_tree) = api::parse(bytes.as_slice(), &Options::default()) else {
            continue;
        };
        let Ok(full_html) = api::render(bytes.as_slice(), &Options::default()) else {
            continue;
        };
        let full_json = api::encode_tree(&full_tree);
        let id = case["id"].as_str().unwrap_or("unknown");
        let mut offsets = vec![
            0,
            1.min(bytes.len()),
            bytes.len() / 4,
            bytes.len() / 2,
            bytes.len() * 3 / 4,
            bytes.len().saturating_sub(1),
            bytes.len(),
        ];
        let mut seed = 6302u32;
        for _ in 0..3 {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            offsets.push(seed as usize % (bytes.len() + 1));
        }
        offsets.sort_unstable();
        offsets.dedup();
        for split in offsets {
            let mut session = StreamingSession::new(Options::default()).unwrap();
            session.append(&bytes[..split]).unwrap();
            let expected = api::parse(&bytes[..split], &Options::default()).unwrap();
            assert_eq!(
                api::encode_tree(&session.snapshot().tree),
                api::encode_tree(&expected),
                "{id} at {split}"
            );
            session.append(&bytes[split..]).unwrap();
            assert_eq!(
                api::encode_tree(&session.snapshot().tree),
                full_json,
                "{id} at {split}"
            );
            assert_eq!(session.snapshot().html, full_html, "{id} at {split}");
        }
        count += 1;
    }
    assert!(count > 1000, "only {count} clause sources checked");
}
