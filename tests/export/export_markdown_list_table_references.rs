//! The references in the rows of a list table that the extension claimed, in the Markdown export.

use carve::api::{self, Carve, IncludeAnswer, ParseOptions, extensions};
use carve::export::{self, ExportOptions};
use carve::include::{Cause, Includes, Request};
use carve::options::{HeadingIds, Profile, RenderOptions};
use serde_json::Value;
use std::sync::Arc;

const HEAD: &str = "|  |  |\n| --- | --- |\n";
const TAIL: &str = "\n{title=\"T\"}\n[ref]: https://example.com\n\n= H\n";

fn claiming() -> Carve {
    let mut carve = Carve::new();
    carve
        .register(extensions::list_table(
            extensions::ListTableOptions::default(),
        ))
        .unwrap();
    carve
}

#[test]
fn resolves_the_references_as_without_the_extension() {
    let cases = [
        (
            "- - p [site][ref]\n  - </#H>\n",
            "| p [site](https://example.com \"T\") | [H](#h) |\n",
        ),
        (
            "- - > q\n    ^ See [site][ref] </#H>\n  - [![i][ref]][ref]\n",
            "| q See [site](https://example.com \"T\") [H](#h) | [![i](https://example.com \"T\")](https://example.com \"T\") |\n",
        ),
        (
            "- - a [b][ref]\n\n    c\n  - - [d][ref]\n",
            "| a [b](https://example.com \"T\") c | [d](https://example.com \"T\") |\n",
        ),
        (
            "- - [no][gone]\n  - [site][ref]\n",
            "| [no\\][gone\\] | [site](https://example.com \"T\") |\n",
        ),
    ];
    for (rows, expected) in cases {
        let source = format!("::: list-table\n{rows}:::\n{TAIL}");
        for carve in [Carve::new(), claiming()] {
            let tree = carve.parse(&source, &ParseOptions::default()).unwrap();
            let written = export::to_markdown(&tree, &ExportOptions::default()).unwrap();
            assert_eq!(written.output, format!("{HEAD}{expected}\n# H\n"));
        }
    }
}

#[test]
fn resolves_a_reference_beside_an_include() {
    let resolver = Arc::new(|request: &Request<'_>| {
        (request.path == "b")
            .then(|| IncludeAnswer::new(b"[x][ref]\n\n[ref]: /in\n".to_vec(), "b".to_string()))
            .ok_or(Cause::NotFound)
    });
    let mut options = RenderOptions::default();
    options.includes = Some(Includes::new(resolver));
    let source = format!("::: list-table\n- - [site][ref]\n  - {{{{ b }}}}\n:::\n{TAIL}");
    for carve in [Carve::new(), claiming()] {
        let tree = carve.parse(&source, &options.parse_options()).unwrap();
        let written = export::to_markdown(&tree, &ExportOptions::default()).unwrap();
        let expected = format!("{HEAD}| [site](https://example.com \"T\") | [x](/in) |\n");
        assert!(written.output.starts_with(&expected), "{}", written.output);
    }
}

/// The Markdown, the plain text and the ANSI of `source`, without the extension and with it.
fn outputs(source: &str, options: &RenderOptions, export: &ExportOptions) -> [[String; 3]; 2] {
    [Carve::new(), claiming()].map(|carve| {
        let tree = carve.parse(source, &options.parse_options()).unwrap();
        [
            export::to_markdown(&tree, export).unwrap().output,
            export::to_plain_text(&tree, export).unwrap().output,
            export::to_ansi(&tree, export).unwrap().output,
        ]
    })
}

#[test]
fn writes_the_caption_and_the_label_as_without_the_extension() {
    let source = format!(
        "::: list-table \"C [k][ref] </#H> n[^c]\" [Set]\n- - ![i][ref]\n  - </#H>\n:::\n\n[^c]: note [s][ref]\n{TAIL}"
    );
    let [core, claimed] = outputs(
        &source,
        &RenderOptions::default(),
        &ExportOptions::default(),
    );
    assert_eq!(core, claimed);
    let [markdown, plain, _] = claimed;
    assert_eq!(
        markdown,
        format!(
            "**Set**\n\n{HEAD}| ![i](https://example.com \"T\") | [H](#h) |\n\nC [k](https://example.com \"T\") [H](#h) n[^c]\n\n# H\n\n[^c]: note [s](https://example.com \"T\")\n"
        )
    );
    assert_eq!(
        plain,
        "C k H n[c]\n\nSet\n\n- - i\n  - H\n\nH\n\n[^c]: note s\n"
    );
}

#[test]
fn resolves_the_references_of_a_table_in_an_included_file() {
    let resolver = Arc::new(|request: &Request<'_>| {
        let file = "::: list-table \"C [k][in]\"\n- - [x][in]\n  - </#H>\n:::\n\n[in]: /in\n";
        (request.path == "t")
            .then(|| IncludeAnswer::new(file.as_bytes().to_vec(), "t".to_string()))
            .ok_or(Cause::NotFound)
    });
    let mut options = RenderOptions::default();
    options.includes = Some(Includes::new(resolver));
    let [core, claimed] = outputs("{{ t }}\n\n= H\n", &options, &ExportOptions::default());
    assert_eq!(core, claimed);
    let expected = format!("{HEAD}| [x](/in) | [H](#h) |\n\nC [k](/in)\n\n# H\n");
    assert_eq!(claimed[0], expected);
}

#[test]
fn a_profile_filters_the_rows_and_the_caption() {
    let source = "::: list-table \"`<b>`{=html} n[^c]\"\n- - `<i>`{=html}\n:::\n\n[^c]: note\n";
    let mut article = ExportOptions::default();
    article.profile = Profile::Article;
    let [core, claimed] = outputs(source, &RenderOptions::default(), &article);
    assert_eq!(core, claimed);
    let tree = claiming().parse(source, &ParseOptions::default()).unwrap();
    let paths = |written: export::Exported| -> Vec<Option<String>> {
        let losses = written.diagnostics.into_iter();
        losses
            .filter(|loss| loss.code == "profile-construct-degraded")
            .map(|loss| loss.path)
            .collect()
    };
    let caption = "/children/0/slots/caption/0";
    let rows = "/children/0/slots/rows/0/children/0/children/0/children/0/children/0/children/0";
    let fallback = "/children/0/fallback/0/children/0/children/0/children/0/children/0/children/0";
    let markdown = paths(export::to_markdown(&tree, &article).unwrap());
    assert_eq!(
        markdown,
        [Some(rows.to_string()), Some(caption.to_string())]
    );
    let plain = paths(export::to_plain_text(&tree, &article).unwrap());
    assert_eq!(
        plain,
        [Some(caption.to_string()), Some(fallback.to_string())]
    );
}

#[test]
fn links_to_a_heading_in_a_note_that_only_the_caption_refers_to() {
    let table = "::: list-table \"C[^n]\"\n- - </#X>\n  - </#c>\n:::\n";
    for note in [
        "\n[^n]: = X\n\n  {#c}\n  = Y\n",
        "\n[^n]: = X\n\n  {#c}\n  = Y\n\n= Z\n",
    ] {
        let source = format!("{table}{note}");
        let [core, claimed] = outputs(
            &source,
            &RenderOptions::default(),
            &ExportOptions::default(),
        );
        assert_eq!(core, claimed);
        let row = format!("{HEAD}| [X](#x) | [Y](#y) |\n\nC[^n]\n");
        assert!(claimed[0].starts_with(&row), "{}", claimed[0]);
    }
}

#[test]
fn an_edited_tree_keeps_its_heading_ids() {
    let source =
        "= Alpha\n\n</#Alpha> </#X>\n\n::: list-table \"C[^n]\"\n- - = In\n:::\n\n[^n]: = X\n";
    let tree = claiming().parse(source, &ParseOptions::default()).unwrap();
    let json = api::encode_tree(&tree);
    let edited = json.replace("\"value\":\"Alpha\"", "\"value\":\"Beta\"");
    assert_ne!(json, edited);
    let tree = api::decode_tree(&edited, &api::TreeReadOptions::default()).unwrap();
    let written = export::to_plain_text(&tree, &ExportOptions::default()).unwrap();
    assert!(
        written.output.starts_with("Beta\n\nBeta X\n"),
        "{}",
        written.output
    );
}

#[test]
fn a_heading_in_a_note_of_the_caption_takes_the_id_of_the_parse() {
    let table = "::: list-table \"C[^a]\"\n- - </#X>\n:::\n\n[^a]: = X\n";
    let resolver = Arc::new(move |_: &Request<'_>| {
        Ok(IncludeAnswer::new(
            table.as_bytes().to_vec(),
            "f".to_string(),
        ))
    });
    let mut includes = RenderOptions::default();
    includes.includes = Some(Includes::new(resolver));
    for source in [&format!("{table}\n{{#z}}\n= Z\n"), "{{ f }}\n"] {
        for carve in [Carve::new(), claiming()] {
            let tree = carve.parse(source, &includes.parse_options()).unwrap();
            let json = api::encode_tree(&tree);
            let decoded = api::decode_tree(&json, &api::TreeReadOptions::default()).unwrap();
            for input in [tree, decoded] {
                let written = export::to_markdown(&input, &ExportOptions::default()).unwrap();
                assert!(written.output.contains("| [X](#x) |"), "{}", written.output);
            }
        }
    }
    let source = "::: list-table \"C[^a]\"\n- - </#x-y> </#X-Y>\n:::\n\n[^a]: = X Y\n";
    for (ids, cell) in [
        (HeadingIds::Lower, "| [X Y](#x-y) </#X-Y> |"),
        (HeadingIds::Off, "| </#x-y> </#X-Y> |"),
    ] {
        let mut options = RenderOptions::default();
        options.heading_ids = ids;
        for written in outputs(source, &options, &ExportOptions::default()) {
            assert!(written[0].contains(cell), "{}", written[0]);
        }
    }
}

#[test]
fn links_to_a_heading_in_a_note_of_an_include_in_a_cell() {
    let resolver = Arc::new(|_: &Request<'_>| {
        Ok(IncludeAnswer::new(
            b"x[^m]\n\n[^m]: = Q\n".to_vec(),
            "g".to_string(),
        ))
    });
    let mut options = RenderOptions::default();
    options.includes = Some(Includes::new(resolver));
    let source = "::: list-table\n- - {{ g }}\n  - </#Q>\n:::\n\n</#Q>\n";
    let [core, claimed] = outputs(source, &options, &ExportOptions::default());
    assert_eq!(core, claimed);
    let rows = format!("{HEAD}| x[^m] | [Q](#q) |\n\n[Q](#q)\n");
    assert!(claimed[0].starts_with(&rows), "{}", claimed[0]);
}

#[test]
fn a_reference_that_a_claim_takes_out_of_the_fallback_leaves_the_others() {
    let mut carve = claiming();
    carve
        .register(extensions::index(extensions::IndexOptions::default()))
        .unwrap();
    let rows = "- - :index[x [q][ref]]\n  - [a][ref] </#H>\n";
    let source = format!("::: list-table\n{rows}:::\n{TAIL}");
    let tree = carve.parse(&source, &ParseOptions::default()).unwrap();
    let written = export::to_markdown(&tree, &ExportOptions::default()).unwrap();
    let expected = "|  | [a](https://example.com \"T\") [H](#h) |\n";
    assert_eq!(written.output, format!("{HEAD}{expected}\n# H\n"));
}

#[test]
fn a_claim_beside_an_include_leaves_the_references_of_the_included_file() {
    let resolver = Arc::new(|_: &Request<'_>| {
        Ok(IncludeAnswer::new(
            b"[i][ref]\n\n[ref]: /in\n".to_vec(),
            "b".to_string(),
        ))
    });
    let mut options = RenderOptions::default();
    options.includes = Some(Includes::new(resolver));
    let mut carve = claiming();
    carve
        .register(extensions::index(extensions::IndexOptions::default()))
        .unwrap();
    let rows = "- - :index[x [q][ref]]\n  - [a][ref]\n  - {{ b }}\n";
    let source = format!("::: list-table\n{rows}:::\n{TAIL}");
    let tree = carve.parse(&source, &options.parse_options()).unwrap();
    let written = export::to_markdown(&tree, &ExportOptions::default()).unwrap();
    let row = "|  | [a](https://example.com \"T\") | [i](/in) |\n";
    assert!(written.output.contains(row), "{}", written.output);
}

/// The tree of `source` with the extension, decoded after `edit` changed its JSON.
fn edited(source: &str, options: &ParseOptions, edit: impl Fn(&mut Value)) -> api::Tree {
    let tree = claiming().parse(source, options).unwrap();
    let mut json: Value = serde_json::from_str(&api::encode_tree(&tree)).unwrap();
    edit(&mut json);
    api::decode_tree(&json.to_string(), &api::TreeReadOptions::default()).unwrap()
}

#[test]
fn a_link_does_not_take_the_target_of_a_cross_reference_with_its_key() {
    let source = "::: list-table\n- - [a][H]</#H>\n:::\n\n[H]: /def\n\n= H\n";
    let tree = edited(source, &ParseOptions::default(), |json| {
        let cell = "/children/0/slots/rows/0/children/0/children/0/children/0/children/0/children";
        let inlines = json.pointer_mut(cell).and_then(Value::as_array_mut);
        inlines.unwrap().reverse();
    });
    let written = export::to_markdown(&tree, &ExportOptions::default()).unwrap();
    assert!(
        written.output.contains("| [H](#h)[a](/def) |"),
        "{}",
        written.output
    );
}

#[test]
fn a_heading_that_the_parse_reached_stays_without_an_id() {
    let source = "::: list-table \"C[^a]\"\n- - x\n:::\n\nb[^b] </#B>\n\n[^a]: = A\n\n[^b]: = B\n";
    let mut options = RenderOptions::default();
    options.heading_ids = HeadingIds::Off;
    let tree = edited(source, &options.parse_options(), |_| {});
    let written = export::to_markdown(&tree, &ExportOptions::default()).unwrap();
    assert!(written.output.contains("b[^b] </#B>"), "{}", written.output);
}

#[test]
fn an_unknown_version_of_the_extension_keeps_its_caption_out() {
    let source = "::: list-table \"C [k][ref] n[^a]\"\n- - x\n:::\n\nb[^b]\n\n[^a]: one\n\n[^b]: two\n\n[ref]: /def\n";
    let [with, without] = [false, true].map(|remove| {
        let tree = edited(source, &ParseOptions::default(), |json| {
            json["children"][0]["version"] = "2".into();
            json["extensions"][0]["version"] = "2".into();
            if remove {
                json["children"][0]["slots"]["caption"] = Value::Array(Vec::new());
            }
        });
        let options = ExportOptions::default();
        [
            export::to_markdown(&tree, &options).unwrap().output,
            export::to_plain_text(&tree, &options).unwrap().output,
        ]
    });
    assert!(with[0].contains("[ref]: /def"), "{}", with[0]);
    assert_eq!(with, without);
}
