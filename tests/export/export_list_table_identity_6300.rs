//! carve-rs#6300: the table made of a list table holds copies where a cell joins several blocks, and the exporter
//! knows nodes by identity. A cell of one block borrows its content.

use carve::api::{self, Carve, ParseOptions, extensions};
use carve::export::{self, ExportOptions};
use carve::include::{Cause, Includes, Request};
use carve::options::RenderOptions;
use std::sync::Arc;

fn markdown(tree: &api::Tree) -> String {
    export::to_markdown(tree, &ExportOptions::default())
        .unwrap()
        .output
}

/// A freed table gave its address, and with it its note, to the next one.
#[test]
fn keeps_each_note_of_many_converted_list_tables() {
    let count = 60;
    let tables: Vec<_> = (0..count)
        .map(|at| {
            let joined = if at % 3 == 0 { "" } else { "\n\n    more" };
            format!("::: list-table\n- - a{at}^[note{at}]{joined}\n  - b\n:::\n\n")
        })
        .collect();
    let output = markdown(&api::parse(&tables.concat(), &ParseOptions::default()).unwrap());
    for at in 0..count {
        let key = at + 1;
        let joined = if at % 3 == 0 { "" } else { " more" };
        assert!(
            output.contains(&format!("| a{at}[^{key}]{joined} | b |")),
            "{output}"
        );
        assert!(
            output.contains(&format!("[^{key}]: note{at}\n")),
            "{output}"
        );
    }
}

#[test]
fn keeps_the_only_note_of_a_claimed_list_table() {
    let mut carve = Carve::new();
    carve
        .register(extensions::list_table(
            extensions::ListTableOptions::default(),
        ))
        .unwrap();
    let source = "::: list-table\n- - a^[first]\n  - b\n:::";
    let tree = carve.parse(source, &ParseOptions::default()).unwrap();
    assert_eq!(
        markdown(&tree),
        "|  |  |\n| --- | --- |\n| a[^1] | b |\n\n[^1]: first\n"
    );
}

/// The definition of a note in a list table, also of a nested one, stands at its place in the document.
#[test]
fn writes_the_notes_of_list_tables_in_document_order() {
    let source = "[^z]: last^[n0]\n\n:::: list-table\n- - a^[n1]\n\n    more\n  - ::: list-table\n    - - b^[n2]\n\n        more\n    :::\n::::\n\n\
                  c^[n3] d[^z]\n";
    let output = markdown(&api::parse(source, &ParseOptions::default()).unwrap());
    let definitions = output.split_once("\n[^").unwrap().1;
    let order: Vec<_> = ["last", "n0", "n1", "n2", "n3"]
        .map(|note| definitions.find(note).unwrap())
        .into();
    assert!(order.is_sorted(), "{output}");
}

/// A copied reference has another address than the one its definition is kept for (C2-N-053).
#[test]
fn a_reference_in_an_included_list_table_keeps_the_title_of_its_own_definition() {
    let part = r#"::: list-table
- - [a][x]

    more
  - ![b][x]
:::

{title="In"}
[x]: /in
"#;
    let resolver = Arc::new(move |request: &Request<'_>| {
        (request.path == "part.crv")
            .then(|| api::IncludeAnswer::new(part.as_bytes().to_vec(), "part.crv".to_string()))
            .ok_or(Cause::NotFound)
    });
    let mut options = RenderOptions::default();
    options.includes = Some(Includes::new(resolver));
    let source = "{{ part.crv }}\n\n[c][x]\n\n{title=\"Out\"}\n[x]: /out\n";
    let output = markdown(&api::parse(source, &options.parse_options()).unwrap());
    assert!(
        output.contains("| [a](/in \"In\") more | ![b](/in \"In\") |"),
        "{output}"
    );
    assert!(output.contains("[c](/out \"Out\")"), "{output}");
}
