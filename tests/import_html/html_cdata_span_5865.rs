use carve::api::{ImportOptions, import_document};

#[test]
fn cdata_whitespace_loss_uses_the_whole_text_token() {
    let input = "<math><![CDATA[x> <p> ]]></svg><p onclick=z>z</p>";
    let result = import_document(input, &ImportOptions::default()).unwrap();
    let entry = result
        .diagnostics
        .iter()
        .find(|entry| entry.code == "import-whitespace-normalized")
        .expect("whitespace diagnostic");
    let range = entry.range.as_ref().expect("source range");
    assert_eq!(entry.foreign_type.as_deref(), Some("#text"));
    assert_eq!((range.start_offset, range.end_offset), (6, 25));
}

#[test]
fn simple_and_unterminated_cdata_keep_the_opener() {
    for input in [
        "<math><![CDATA[ x  y ]]></math>",
        "<math><![CDATA[x> ]]></math>",
        "<math><![CDATA[ x < y  ",
        "<math><![CDATA[\0 x < y  ]]></math>",
    ] {
        let result = import_document(input, &ImportOptions::default()).unwrap();
        let start = input.find("<![CDATA[").unwrap();
        let end = input.find("]]>").map_or(input.len(), |at| at + 3);
        assert!(
            result.diagnostics.iter().any(|entry| {
                entry.foreign_type.as_deref() == Some("#text")
                    && entry.code == "import-whitespace-normalized"
                    && entry
                        .range
                        .as_ref()
                        .is_some_and(|range| (range.start_offset, range.end_offset) == (start, end))
            }),
            "{input:?}: {:?}",
            result.diagnostics
        );
    }
}

#[test]
fn comment_marker_and_following_text_do_not_distort_cdata_range() {
    for (input, start, end) in [
        (
            "<!-- <![CDATA[ --><math><![CDATA[ x  y ]]></math> ]]>",
            24,
            42,
        ),
        ("<math><![CDATA[x]]> \n</math>", 6, 21),
    ] {
        let result = import_document(input, &ImportOptions::default()).unwrap();
        assert!(
            result.diagnostics.iter().any(|entry| {
                entry.foreign_type.as_deref() == Some("#text")
                    && entry.code == "import-whitespace-normalized"
                    && entry
                        .range
                        .as_ref()
                        .is_some_and(|range| (range.start_offset, range.end_offset) == (start, end))
            }),
            "{input:?}: {:?}",
            result.diagnostics
        );
    }
}

#[test]
fn adjacent_cdata_sections_keep_the_merged_text_range() {
    for (input, start, end) in [
        ("<math><![CDATA[x]]><![CDATA[ a  b ]]></math>", 6, 37),
        ("<math><![CDATA[ a  b ]]><![CDATA[ c  d ]]></math>", 6, 42),
        ("<math><![CDATA[]]><![CDATA[ a  b ]]></math>", 18, 36),
    ] {
        let result = import_document(input, &ImportOptions::default()).unwrap();
        let entry = result
            .diagnostics
            .iter()
            .find(|entry| entry.code == "import-whitespace-normalized")
            .expect("whitespace diagnostic");
        let range = entry.range.as_ref().expect("source range");
        assert_eq!(
            (range.start_offset, range.end_offset),
            (start, end),
            "{input:?}"
        );
    }
}

#[test]
fn cdata_text_ranges_across_1000_foreign_content_variants() {
    for depth in 0..10 {
        for leading in 0..10 {
            for trailing in 0..10 {
                let payload = match (depth + leading + trailing) % 4 {
                    0 => "x> <p>",
                    1 => "x  y",
                    2 => "x < y",
                    _ => "x\0 y",
                };
                let input = format!(
                    "<math>{}<![CDATA[{}{payload}{} ]]>{}</math>",
                    "<mrow>".repeat(depth),
                    " ".repeat(leading),
                    " ".repeat(trailing),
                    "</mrow>".repeat(depth)
                );
                let start = input.find("<![CDATA[").unwrap();
                let end = input.find("]]>").unwrap() + 3;
                let result = import_document(&input, &ImportOptions::default()).unwrap();
                assert!(
                    result.diagnostics.iter().any(|entry| {
                        entry.foreign_type.as_deref() == Some("#text")
                            && entry.code == "import-whitespace-normalized"
                            && entry.range.as_ref().is_some_and(|range| {
                                (range.start_offset, range.end_offset) == (start, end)
                            })
                    }),
                    "missing CDATA text range for {input:?}: {:?}",
                    result.diagnostics
                );
            }
        }
    }
}
