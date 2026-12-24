//! Losses around a line comment, a line feed and a line block, each at the node that does not read back (C2-W-124).
use carve::api::{Carve, Error, ParseOptions, TreeReadOptions, WriteOptions, decode_tree};

const FIELD: &str = "field-unspellable";
const NODE: &str = "structure-unspellable";

/// Writes the block `kind` with `children` and checks the losses, whose paths start below those children.
fn check(
    (kind, base): (&str, &str),
    children: &str,
    source: &str,
    losses: &[(&str, &str)],
) -> Result<(), Error> {
    let block = kind.replace("CHILDREN", children);
    let wire = format!(r#"{{"type":"document","astVersion":"3.0","children":[{block}]}}"#);
    let tree = decode_tree(&wire, &TreeReadOptions::default())?;
    let written = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    let found: Vec<_> = written
        .diagnostics
        .iter()
        .map(|loss| (loss.code.to_string(), loss.path.clone().unwrap_or_default()))
        .collect();
    let wanted: Vec<_> = losses
        .iter()
        .map(|(code, path)| ((*code).to_string(), format!("{base}/{path}")))
        .collect();
    assert_eq!(
        (written.source.as_str(), found),
        (source, wanted),
        "{children}"
    );
    Ok(())
}

const PARAGRAPH: (&str, &str) = (
    r#"{"type":"paragraph","children":[CHILDREN]}"#,
    "/children/0/children",
);
const HEADING: (&str, &str) = (
    r#"{"type":"heading","level":1,"children":[CHILDREN]}"#,
    "/children/0/children",
);
const LINE: (&str, &str) = (
    r#"{"type":"line_block","children":[{"type":"line","children":[CHILDREN]}]}"#,
    "/children/0/children/0/children",
);

const HI: &str = r#"{"type":"comment","form":"line","value":"hi"}"#;

fn text(value: &str) -> String {
    format!(r#"{{"type":"text","value":"{value}"}}"#)
}

/// carve#8517
#[test]
fn a_line_comment_reports_every_text_it_takes() -> Result<(), Error> {
    let (a, x, y) = (text("a"), text("x"), text("y"));
    check(
        PARAGRAPH,
        &format!("{a},{HI},{x},{y}"),
        "a %% hixy\n",
        &[(FIELD, "1/value"), (FIELD, "2/value"), (FIELD, "3/value")],
    )?;
    check(
        PARAGRAPH,
        &format!(r#"{{"type":"small_caps","children":[{a},{HI}]}},{x}"#),
        "a %% hix\n",
        &[
            (NODE, "0"),
            (FIELD, "0/children/1/value"),
            (FIELD, "1/value"),
        ],
    )
}

/// C2-W-124: the comment that another one takes is gone, and an empty pair behind a comment is not in it.
#[test]
fn a_line_comment_that_another_one_takes_is_lost() -> Result<(), Error> {
    let first = r#"{"type":"comment","form":"line","value":"x\ny"}"#;
    let empty = r#"{"type":"strong","children":[]}"#;
    check(
        PARAGRAPH,
        &format!("{first},{HI},{}", text("z")),
        "%% x y %% hiz\n",
        &[(FIELD, "0/value"), (NODE, "1"), (FIELD, "2/value")],
    )?;
    check(
        PARAGRAPH,
        &format!("{},{HI},{empty}", text("a")),
        "a %% hi\n",
        &[(NODE, "2")],
    )
}

/// carve#8523
#[test]
fn a_text_with_a_line_feed_that_a_flattened_node_splits_is_reported() -> Result<(), Error> {
    let raw = |raw: &str| format!(r#"{{"type":"citation_group","raw":"{raw}","children":[]}}"#);
    check(
        PARAGRAPH,
        r#"{"type":"small_caps","children":[{"type":"text","value":"xy\nz"}]}"#,
        "xy\nz\n",
        &[(NODE, "0"), (FIELD, "0/children/0/value")],
    )?;
    check(
        PARAGRAPH,
        &[text("b"), raw("`"), text(r"x`\nz")].join(","),
        "b`x`\nz\n",
        &[(NODE, "1"), (FIELD, "2/value")],
    )?;
    let ruby = r#"{"type":"ruby","pairs":[]}"#.to_string();
    check(
        PARAGRAPH,
        &[text("a"), raw("abc %"), ruby, raw("% ](u)"), text(r"xy\nz")].join(","),
        "aabc %% ](u)xy\nz\n",
        &[(NODE, "1"), (NODE, "2"), (NODE, "3"), (FIELD, "4/value")],
    )
}

/// carve#8619
#[test]
fn a_line_comment_first_in_a_pair_or_a_bracket_keeps_its_space() -> Result<(), Error> {
    let carve = Carve::new();
    for source in [
        "{* %% hi\nz*}\n",
        "{/ %% hi\nz/}\n",
        "{_ %% hi\nz_}\n",
        "{= %% hi\nz=}\n",
        "{* %% hi\n*}\n",
        "[ %% hi\nz](u)\n",
        "[ %% hi\nz]{.c}\n",
        "a^[ %% hi\nz]\n",
        ":wiki[ %% hi\nz]\n",
    ] {
        let tree = carve.parse(source, &ParseOptions::default())?;
        let written = carve.write_with_diagnostics(&tree, &WriteOptions::default())?;
        assert_eq!(written.source, source);
        assert!(written.diagnostics.is_empty(), "{source}");
    }
    let strong = [
        HI,
        HI,
        &text("x"),
        &text(" y"),
        r#"{"type":"soft_break"}"#,
        &text("z"),
    ]
    .join(",");
    check(
        PARAGRAPH,
        &format!(r#"{{"type":"strong","children":[{strong}]}}"#),
        "{* %% hi %% hix y\nz*}\n",
        &[
            (FIELD, "0/children/0/value"),
            (NODE, "0/children/1"),
            (FIELD, "0/children/2/value"),
            (FIELD, "0/children/3/value"),
        ],
    )
}

/// carve#8620
#[test]
fn a_line_feed_in_a_line_comment_is_written_as_a_space() -> Result<(), Error> {
    let comment = |value: &str| format!(r#"{{"type":"comment","form":"line","value":"{value}"}}"#);
    let value = (FIELD, "1/value");
    for (written, source) in [
        (r"hi\nz", "A %% hi z\n"),
        (r"hi\n", "A %% hi\n"),
        (r"\n", "A %%\n"),
    ] {
        let children = [text("A"), comment(written)].join(",");
        check(PARAGRAPH, &children, source, &[value])?;
        let next = format!(r#"{children},{{"type":"soft_break"}},{}"#, text("z"));
        check(PARAGRAPH, &next, &format!("{source}z\n"), &[value])?;
    }
    check(
        PARAGRAPH,
        &[
            text("A"),
            comment(r"hi\n"),
            text(" "),
            text(" "),
            text(" b"),
        ]
        .join(","),
        "A %% hi    b\n",
        &[
            value,
            (FIELD, "2/value"),
            (FIELD, "3/value"),
            (FIELD, "4/value"),
        ],
    )?;
    // The blank behind the heading marker ends no content (C2-W-022).
    check(
        HEADING,
        &[text("A "), comment(r"x\ny")].join(","),
        "= A  %% x y\n",
        &[(FIELD, "0/value"), value],
    )
}

/// carve#8621
#[test]
fn a_soft_break_in_a_line_of_a_line_block_is_the_loss() -> Result<(), Error> {
    let small = r#"{"type":"small_caps","children":[{"type":"soft_break"}]}"#;
    let soft = r#"{"type":"soft_break"}"#;
    let (a, z) = (text("a"), text("z"));
    check(
        LINE,
        &format!("{a},{soft},{z}"),
        "::: |\na\nz\n:::\n",
        &[(NODE, "1")],
    )?;
    check(
        LINE,
        &format!("{a},{small},{z}"),
        "::: |\na\nz\n:::\n",
        &[(NODE, "1"), (NODE, "1/children/0")],
    )?;
    check(
        LINE,
        &format!("{},{small},{z}", text("a ")),
        "::: |\na \nz\n:::\n",
        &[(FIELD, "0/value"), (NODE, "1"), (NODE, "1/children/0")],
    )
}

/// What reads back beside a comment has no loss.
#[test]
fn a_text_outside_a_line_comment_is_not_reported() -> Result<(), Error> {
    let raw = |raw: &str| format!(r#"{{"type":"citation_group","raw":"{raw}","children":[]}}"#);
    let strong = format!(r#"{{"type":"strong","children":[{}]}}"#, text("z"));
    // C2-I-023: percent signs behind a character are text.
    check(
        PARAGRAPH,
        &[text("a"), raw("%%"), strong.clone()].join(","),
        "a%%*z*\n",
        &[(NODE, "1")],
    )?;
    check(
        PARAGRAPH,
        &[strong.clone(), raw("%% x"), strong.clone()].join(","),
        "*z*%% x{*z*}\n",
        &[(NODE, "1")],
    )?;
    // C2-B-135: so are those in a line block.
    check(
        LINE,
        &[raw(" %% "), strong.clone()].join(","),
        "::: |\n %% *z*\n:::\n",
        &[(NODE, "0")],
    )?;
    // The line feed in the code span ends the comment.
    let code = r#"{"type":"code","value":"a\nb"}"#.to_string();
    check(
        PARAGRAPH,
        &[text("a"), HI.to_string(), code, strong].join(","),
        "a %% hi`a\nb`*z*\n",
        &[(FIELD, "1/value"), (NODE, "2")],
    )?;
    let (hard, soft) = (r#"{"type":"hard_break"}"#, r#"{"type":"soft_break"}"#);
    check(
        LINE,
        &[hard, &text("a"), soft, &text("z")].join(","),
        "::: |\n\\\na\nz\n:::\n",
        &[(NODE, "0"), (NODE, "2")],
    )
}

/// Blanks behind a comment do not reach the next block.
#[test]
fn a_block_behind_a_line_comment_changes_no_loss_before_it() -> Result<(), Error> {
    let blank = format!(r#"{{"type":"small_caps","children":[{}]}}"#, text(" "));
    let alone = r#"{"type":"paragraph","children":[CHILDREN]}"#;
    let behind = r#"{"type":"paragraph","children":[CHILDREN]},{"type":"paragraph","children":[{"type":"text","value":"b"}]}"#;
    for (block, source) in [(alone, "%% hi \n"), (behind, "%% hi \n\nb\n")] {
        let children = format!("{HI},{blank}");
        check(
            (block, PARAGRAPH.1),
            &children,
            source,
            &[(NODE, "0"), (NODE, "1")],
        )?;
    }
    Ok(())
}
