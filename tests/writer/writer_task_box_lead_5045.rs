//! carve-rs#5045: item text that starts with a task-shaped pair takes a backslash on the pair's opening bracket
//! whatever text follows (C2-B-046), as carve-js main writes it.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn import(input: &str, from: ImportFormat) -> String {
    Carve::new()
        .import_from(
            input,
            from,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("import")
        .source
}

fn html(item: &str) -> String {
    import(&format!("<ul><li>{item}</li></ul>"), ImportFormat::Html)
}

#[test]
fn escapes_the_lead_pair_before_another_bracket() {
    for (item, want) in [
        ("[x] [ ] w", "- \\[x] \\[ ] w\n"),
        ("[x] [", "- \\[x] \\[\n"),
        ("[x] [y", "- \\[x] \\[y\n"),
        ("[x] [y] w", "- \\[x] \\[y] w\n"),
        ("[x]  [y] w", "- \\[x]  \\[y] w\n"),
        ("[ ] [x] w", "- \\[ ] \\[x] w\n"),
        ("[X] [ ]", "- \\[X] \\[ ]\n"),
    ] {
        assert_eq!(html(item), want, "{item}");
    }
}

#[test]
fn keeps_the_spellings_that_already_read_back() {
    for (item, want) in [
        ("[x] w", "- \\[x] w\n"),
        ("[x][y] w", "- \\[x]\\[y] w\n"),
        ("[x] ] w", "- \\[x] ] w\n"),
        ("[x] a [ ] w", "- \\[x] a \\[ ] w\n"),
        ("[ ] [ ] w", "- \\[ ] \\[ ] w\n"),
    ] {
        assert_eq!(html(item), want, "{item}");
    }
}

// carve-js#6112 ruling (carve#7418): a nested or quoted GFM item reads the box too.
#[test]
fn reads_the_box_in_nested_and_quoted_gfm_items() {
    assert_eq!(
        import("- - [X] [ ] w\n", ImportFormat::Gfm),
        "- - [x] [ ] w\n"
    );
    assert_eq!(
        import("> - [x] [ ] w\n", ImportFormat::Gfm),
        "> - [x] [ ] w\n"
    );
}
