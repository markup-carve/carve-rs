//! C2-N-098: the notes of the included files share one name space in an export.

use carve::api::{self, Carve, extensions};
use carve::export::{self, ExportOptions, Target};
use carve::include::{Cause, Includes, Request};
use carve::options::{Profile, RenderOptions};
use std::sync::Arc;

const FILES: [(&str, &str); 9] = [
    ("b", "b[^1]\n\n[^1]: note B\n"),
    ("up", "c[^1]\n"),
    ("deep", "d[^1]\n\n{{ b }}\n"),
    (
        "both",
        "b[^1]^[own]\n\n[^1]: note B[^2]\n\n[^1]: lost\n\n[^2]: second\n\n[^u]: unused[^1]\n",
    ),
    ("define", "{$s}: x[^1]\n\n[^1]: note B\n"),
    ("heads", "x[^1]\n\n[^1]: = N\n"),
    ("two", "b[^1-2]\n\n[^1-2]: note B\n"),
    ("repeated", "[^x]: one\n\n[^x]: two\n"),
    ("other", "z\n\n[^2]: two\n"),
];

fn tree(source: &str) -> api::Tree {
    let resolver = Arc::new(|request: &Request<'_>| {
        FILES
            .iter()
            .find(|(name, _)| request.path == *name)
            .map(|(name, text)| {
                api::IncludeAnswer::new(text.as_bytes().to_vec(), (*name).to_string())
            })
            .ok_or(Cause::NotFound)
    });
    let mut options = RenderOptions::default();
    options.includes = Some(Includes::new(resolver));
    let mut carve = Carve::new();
    carve
        .register(extensions::list_table(
            extensions::ListTableOptions::default(),
        ))
        .unwrap();
    carve.parse(source, &options.parse_options()).unwrap()
}

fn export(target: Target, source: &str) -> export::Exported {
    export::export_to(target, &tree(source), &ExportOptions::default()).unwrap()
}

/// Each case has a name, a source and its Markdown.
fn check(cases: &[(&str, &str, &str)]) {
    for (name, source, expected) in cases.iter().copied() {
        let written = export(Target::Markdown, source);
        assert_eq!(written.output, expected, "{name}");
        // Only the title of the list table is reported, as a flattened caption.
        let titles = source.matches("list-table \"").count();
        assert_eq!(written.diagnostics.len(), titles, "{name}");
    }
}

#[test]
fn each_note_of_the_document_has_a_label_of_its_own() {
    let cases = [
        (
            "a later note",
            "a[^1]\n\n[^1]: note A\n\n{{ b }}\n",
            "a[^1]\n\nb[^1-2]\n\n[^1]: note A\n[^1-2]: note B\n",
        ),
        (
            "the first reference in the included file",
            "{{ b }}\n\na[^1]\n\n[^1]: note A\n",
            "b[^1]\n\na[^1-2]\n\n[^1]: note B\n[^1-2]: note A\n",
        ),
        (
            "a file included twice",
            "{{ b }}\n\n{{ b }}\n",
            "b[^1]\n\nb[^1-2]\n\n[^1]: note B\n[^1-2]: note B\n",
        ),
        (
            "a note of the parent",
            "a[^1]\n\n[^1]: note A\n\n{{ up }}\n",
            "a[^1]\n\nc[^1]\n\n[^1]: note A\n",
        ),
        (
            "a nested include",
            "a[^1]\n\n[^1]: note A\n\n{{ deep }}\n",
            "a[^1]\n\nd[^1]\n\nb[^1-2]\n\n[^1]: note A\n[^1-2]: note B\n",
        ),
        (
            "a taken label",
            "a[^1] x[^1-2]\n\n[^1]: note A\n\n[^1-2]: note X\n\n{{ b }}\n",
            "a[^1] x[^1-2]\n\nb[^1-3]\n\n[^1]: note A\n[^1-2]: note X\n[^1-3]: note B\n",
        ),
        (
            "an unused note",
            "a\n\n[^1]: note A\n\n{{ b }}\n",
            "a\n\nb[^1]\n\n[^1-2]: note A\n[^1]: note B\n",
        ),
        (
            "a reference with no note",
            "p[^1]\n\n{{ b }}\n",
            "p\\[^1\\]\n\nb[^1]\n\n[^1]: note B\n",
        ),
        (
            "an include in a quote",
            "> {{ b }}\n\na[^1]\n\n[^1]: note A\n",
            "> b[^1]\n\na[^1-2]\n\n[^1]: note B\n[^1-2]: note A\n",
        ),
        (
            "notes in notes",
            "a[^1]\n\n[^1]: note A\n\n{{ both }}\n",
            "a[^1]\n\nb[^1-2][^3]\n\n[^1]: note A\n[^3]: own\n[^1-2]: note B[^2]\n[^2]: second\n[^u]: unused[^1-2]\n",
        ),
        (
            "headings in notes",
            "a[^1]\n\n{{ heads }}\n\n</#N> </#N-2>\n\n[^1]: = N\n",
            "a[^1]\n\nx[^1-2]\n\n[N](#n-1) [N](#n)\n\n[^1-2]: # N\n[^1]: # N\n",
        ),
        (
            "a cell of a list table",
            "::: list-table \"C[^1]\"\n- - q[^1]\n  - {{ b }}\n:::\n\n[^1]: note A\n",
            "|  |  |\n| --- | --- |\n| q[^1] | b[^1-2] |\n\nC[^1]\n\n[^1-2]: note B\n[^1]: note A\n",
        ),
        (
            "a snippet before the include of its definition",
            "a[^1] {{ $s }}\n\n{{ define }}\n\n[^1]: note A\n",
            "a[^1] x[^1-2]\n\n[^1-2]: note B\n[^1]: note A\n",
        ),
        (
            "a snippet in a cell of a list table",
            "a[^1]\n\n::: list-table\n- - {{ $s }}\n  - q[^1]\n:::\n\n{{ define }}\n\n[^1]: note A\n",
            "a[^1]\n\n|  |  |\n| --- | --- |\n| x[^1-2] | q[^1] |\n\n[^1-2]: note B\n[^1]: note A\n",
        ),
    ];
    check(&cases);
}

#[test]
fn includes_in_definitions_keep_the_labels_apart() {
    let cases = [
        (
            "an include in a used note",
            "a[^1]\n\n[^1]: note A\n\n    {{ b }}\n",
            "a[^1]\n\n[^1]: note A\n\n    b[^1-2]\n[^1-2]: note B\n",
        ),
        (
            "an include in an unused note",
            "a\n\n[^1]: note A\n\n    {{ b }}\n\n[^z]: last\n\n{{ b }}\n",
            "a\n\nb[^1]\n\n[^1-2]: note A\n\n    b[^1-3]\n[^1-3]: note B\n[^z]: last\n[^1]: note B\n",
        ),
        (
            "a snippet of an include in a duplicate",
            "a[^1] {{ $s }}\n\n[^1]: note A\n\n[^1]: lost\n\n    {{ define }}\n",
            "a[^1] x[^1-2]\n\n[^1]: note A\n[^1-2]: note B\n",
        ),
        (
            "an include in a duplicate",
            "a[^1]\n\n{$s}: s\n\n[^1]: note A\n\n[^1]: lost\n\n    {{ b }}\n\n{{ $s }}\n",
            "a[^1]\n\ns\n\n[^1]: note A\n",
        ),
        (
            "a repeated definition in a duplicate",
            "a[^1]\n\n[^1]: note A\n\n[^1]: lost\n\n    {{ repeated }}\n",
            "a[^1]\n\n[^1]: note A\n",
        ),
        (
            "an inline note beside the key of a lost definition",
            "a[^1] i^[inl]\n\n[^1]: note A\n\n[^1]: lost\n\n    {{ other }}\n",
            "a[^1] i[^3]\n\n[^3]: inl\n[^1]: note A\n",
        ),
        (
            "a second 1-2",
            "a[^1-2]\n\n[^1-2]: note A\n\n{{ two }}\n",
            "a[^1-2]\n\nb[^1-2-2]\n\n[^1-2]: note A\n[^1-2-2]: note B\n",
        ),
    ];
    check(&cases);
}

#[test]
fn plain_text_and_the_terminal_write_the_same_labels() {
    let source = "a[^1]\n\n[^1]: note A\n\n{{ b }}\n";
    let expected = "a[1]\n\nb[1-2]\n\n[^1]: note A\n[^1-2]: note B\n";
    assert_eq!(export(Target::Plain, source).output, expected);
    assert!(export(Target::Ansi, source).output.contains("[^1-2]"));
    let source = "a[^1]\n\n[^1]: note A\n\n    {{ b }}\n";
    let expected = "a[1]\n\n[^1]: note A\n\nb[1-2]\n[^1-2]: note B\n";
    assert_eq!(export(Target::Plain, source).output, expected);
    let expected = "p[^1]\n\nb[1]\n\n[^1]: note B\n";
    let source = "p[^1]\n\n{{ b }}\n";
    assert_eq!(export(Target::Plain, source).output, expected);
}

#[test]
fn a_profile_without_footnotes_writes_the_authored_key() {
    for profile in [Profile::Comment, Profile::Minimal] {
        let mut options = ExportOptions::default();
        options.profile = profile;
        let tree = tree("{{ b }}\n\na[^1]\n\n[^1]: note A\n");
        let written = export::export_to(Target::Plain, &tree, &options).unwrap();
        assert!(written.output.contains("a[^1]"), "{}", written.output);
        assert!(!written.output.contains("1-2"), "{}", written.output);
    }
}

/// C2-N-092: a claimed body holds the include in its slot and in its fallback, and the export writes one of them.
#[test]
fn a_snippet_of_an_include_in_a_claimed_body_reaches_the_note_of_its_file() {
    let resolver = |request: &Request<'_>| {
        let text = b"{$s}: Hello[^n]\n\n[^n]: inner\n".to_vec();
        Ok(api::IncludeAnswer::new(text, request.path.to_string()))
    };
    let mut options = RenderOptions::default();
    options.includes = Some(Includes::new(Arc::new(resolver)));
    let mut carve = Carve::new();
    carve
        .register(extensions::details(extensions::DetailsOptions::default()))
        .unwrap();
    for outer in ["", "[^n]: outer\n\n"] {
        let source = format!("{outer}::: details\n{{{{ q }}}}\n:::\n\n{{{{ $s }}}}\n");
        let tree = carve
            .parse(source.as_str(), &options.parse_options())
            .unwrap();
        for target in [Target::Markdown, Target::Plain] {
            let written = export::export_to(target, &tree, &ExportOptions::default()).unwrap();
            let output = written.output;
            assert!(
                output.contains("inner") && !output.contains("\\["),
                "{output}"
            );
            if matches!(target, Target::Markdown) {
                let lines = ["Hello[^n]\n", "[^n]: inner\n"];
                assert!(lines.iter().all(|line| output.contains(line)), "{output}");
            }
        }
    }
}
