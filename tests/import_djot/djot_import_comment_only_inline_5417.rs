use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn djot(input: &str) -> String {
    Carve::new()
        .import_from(
            input,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
        .source
}

#[test]
fn a_comment_alone_inside_an_inline_pair_leaves_no_markers() {
    for (input, expected) in [
        ("_{% c %}_ x\n", "x\n"),
        ("*{% c %}* x\n", "x\n"),
        ("x _{% c %}_ y\n", "x  y\n"),
        ("\"{% c %}\"\n", "“”\n"),
        ("'{% c %}'\n", "‘’\n"),
    ] {
        assert_eq!(djot(input), expected, "{input:?}");
    }
}

#[test]
fn the_ticket_reproduction_uses_a_one_line_quote_pair() {
    assert_eq!(djot("_{% c %}_ x\n\n\"{% c %}\"\n"), "x\n\n“”\n");
}

#[test]
fn a_thousand_comment_only_pair_variants_leave_no_markers() {
    let wrappers = ["", "> ", "- ", "1. ", "# "];
    for index in 0..1000 {
        let wrapper = wrappers[index % wrappers.len()];
        let mark = if index % 2 == 0 { "_" } else { "*" };
        let content = format!("word{index}");
        let input = format!("{wrapper}{mark}{{% c{index} %}}{mark} {content}\n");
        let expected = djot(&format!("{wrapper}{content}\n"));
        assert_eq!(djot(&input), expected, "{input:?}");
    }
}
