use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions, WriteOptions};

fn imported(source: &str) -> String {
    let carve = Carve::new();
    let tree = carve
        .import_from(
            source,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
        .tree;
    carve
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap()
        .output
}

#[test]
fn punctuation_in_shorthand_ids_reaches_each_host() {
    for (source, expected) in [
        ("word{#a;b}\n", "[word]{id=\"a;b\"}\n"),
        ("[word]{#a;b}\n", "[word]{id=\"a;b\"}\n"),
        ("*word*{#a;b}\n", "*word*{id=\"a;b\"}\n"),
        ("[word](url){#a;b}\n", "[word](url){id=\"a;b\"}\n"),
    ] {
        assert_eq!(imported(source), expected, "{source:?}");
    }
}

#[test]
fn quoted_values_keep_backslashes_that_djot_does_not_escape() {
    for (source, expected) in [
        ("word{title=\"a\\@b\"}\n", "[word]{title=\"a\\\\@b\"}\n"),
        ("[word]{title=\"a\\<b\"}\n", "[word]{title=\"a\\\\<b\"}\n"),
        ("*word*{title=\"a\\>b\"}\n", "*word*{title=\"a\\\\>b\"}\n"),
        ("word{title=\"a\\.b\"}\n", "[word]{title=a.b}\n"),
    ] {
        assert_eq!(imported(source), expected, "{source:?}");
    }
}

#[test]
fn quoted_values_collapse_space_runs() {
    for (source, expected) in [
        ("word{title=\"a  b\"}\n", "[word]{title=\"a b\"}\n"),
        ("[word]{title=\"a   b\"}\n", "[word]{title=\"a b\"}\n"),
        ("*word*{title=\"a  b\"}\n", "*word*{title=\"a b\"}\n"),
        ("word{title=\"a b\"}\n", "[word]{title=\"a b\"}\n"),
        ("word{title=\"a \n b\"}\n", "[word]{title=\"a b\"}\n"),
    ] {
        assert_eq!(imported(source), expected, "{source:?}");
    }
}

#[test]
fn comment_only_attributes_do_not_create_word_spans() {
    for (source, expected) in [
        ("word{%%}\n", "word\n"),
        ("word{% comment %}\n", "word\n"),
        ("word{}\n", "word\n"),
        ("*word*{%%}\n", "*word*\n"),
        ("[word]{%%}\n", "[word]{}\n"),
        ("[word]{}\n", "[word]{}\n"),
    ] {
        assert_eq!(imported(source), expected, "{source:?}");
    }
}
