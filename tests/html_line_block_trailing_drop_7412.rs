use carve::api::ImportOptions;

const OPEN: &str = r#"<div class="line-block" data-carve-line-block="">"#;

fn import(input: &str, raw_html: bool) -> carve::api::Imported {
    let options = ImportOptions {
        raw_html,
        ..ImportOptions::default()
    };
    carve::api::import_document(input, &options).unwrap()
}

fn entries(input: &str) -> Vec<(String, Option<String>, usize, usize)> {
    import(input, false)
        .diagnostics
        .iter()
        .map(|e| {
            let range = e.range.as_ref().unwrap();
            (
                e.code.clone(),
                e.foreign_type.clone(),
                range.start_offset,
                range.end_offset,
            )
        })
        .collect()
}

#[test]
fn carve_7412_keeps_the_hard_break_of_a_br_followed_only_by_a_dropped_comment() {
    let input = format!("{OPEN}<p>z<br><!--c--></p></div>");
    assert_eq!(import(&input, false).source, "::: |\nz\\\n:::\n");
    assert_eq!(
        entries(&input),
        vec![(
            "import-element-dropped".into(),
            Some("#comment".into()),
            57,
            65
        )]
    );
    for body in ["z<br><!--c--> ", "z<br><wbr>", "z<br> <!--c-->\n<wbr>"] {
        let input = format!("{OPEN}<p>{body}</p></div>");
        assert_eq!(import(&input, false).source, "::: |\nz\\\n:::\n", "{body}");
    }
}

#[test]
fn keeps_a_comment_kept_with_raw_html_as_the_next_line() {
    let input = format!("{OPEN}<p>z<br><!--c--></p></div>");
    assert_eq!(
        import(&input, true).source,
        "::: |\nz\n`<!--c-->`{=html}\n:::\n"
    );
}
