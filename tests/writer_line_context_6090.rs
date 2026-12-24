//! Joined fields follow the line context of the reader (C2-B-130, C2-B-135, C2-I-023).
use carve::api::{Carve, Error, TreeReadOptions, WriteOptions, decode_tree};

fn check(wire: &str, source: &str, fields: &[&str]) -> Result<(), Error> {
    let tree = decode_tree(wire, &TreeReadOptions::default())?;
    let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    assert_eq!(result.source, source);
    let paths: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|entry| entry.code == "field-unspellable")
        .filter_map(|entry| entry.path.as_deref())
        .collect();
    assert_eq!(paths, fields);
    Ok(())
}

#[test]
fn a_line_block_preserves_its_leading_space() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0","children":[
        {"type":"line_block","children":[{"type":"line","children":[
            {"type":"text","value":" a"},{"type":"text","value":"b\r"}
        ]}]}
    ]}"#;
    check(
        wire,
        "::: |\n ab\r\n:::\n",
        &["/children/0/children/0/children/1/value"],
    )
}

#[test]
fn an_open_line_comment_consumes_text_through_the_next_lf() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0","children":[
        {"type":"paragraph","children":[
            {"type":"text","value":"a"},{"type":"comment","form":"line","value":"note"},
            {"type":"text","value":"x"},{"type":"text","value":" y"},{"type":"text","value":"\nd"}
        ]}
    ]}"#;
    check(
        wire,
        "a %% notex y\nd\n",
        &[
            "/children/0/children/1/value",
            "/children/0/children/2/value",
            "/children/0/children/3/value",
            "/children/0/children/4/value",
        ],
    )
}

#[test]
fn a_line_block_keeps_the_space_before_literal_percent_marks() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0","children":[
        {"type":"line_block","children":[{"type":"line","children":[
            {"type":"text","value":"a\r\nb"},{"type":"text","value":"c "},
            {"type":"citation_group","raw":"%% hi","children":[]}
        ]}]}
    ]}"#;
    check(
        wire,
        "::: |\na\r\nbc %% hi\n:::\n",
        &["/children/0/children/0/children/0/value"],
    )
}

#[test]
fn a_flattened_child_can_leave_a_line_comment_open() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0","children":[
        {"type":"paragraph","children":[
            {"type":"text","value":"a"},{"type":"small_caps","children":[
                {"type":"text","value":"foo"},{"type":"comment","form":"line","value":"hi"}
            ]},{"type":"text","value":"x"},{"type":"text","value":" y"},{"type":"text","value":"\nz"}
        ]}
    ]}"#;
    check(
        wire,
        "afoo %% hix y\nz\n",
        &[
            "/children/0/children/1/children/1/value",
            "/children/0/children/2/value",
            "/children/0/children/3/value",
            "/children/0/children/4/value",
        ],
    )
}

#[test]
fn an_inline_delimiter_does_not_start_a_physical_line() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0","children":[
        {"type":"paragraph","children":[{"type":"strong","children":[
            {"type":"comment","form":"line","value":"hi"},{"type":"text","value":"x"},
            {"type":"text","value":"y"},{"type":"text","value":"\nz"}
        ]}]}
    ]}"#;
    check(
        wire,
        "{* %% hixy\nz*}\n",
        &[
            "/children/0/children/0/children/0/value",
            "/children/0/children/0/children/1/value",
            "/children/0/children/0/children/2/value",
            "/children/0/children/0/children/3/value",
        ],
    )
}

#[test]
fn a_comment_with_a_line_ending_takes_the_text_behind_it() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0","children":[
        {"type":"paragraph","children":[
            {"type":"text","value":"a"},{"type":"comment","form":"line","value":"hi\n%% next"},
            {"type":"text","value":"x"},{"type":"text","value":" y"},
            {"type":"soft_break"},{"type":"text","value":"z"}
        ]}
    ]}"#;
    check(
        wire,
        "a %% hi %% nextx y\nz\n",
        &[
            "/children/0/children/1/value",
            "/children/0/children/2/value",
            "/children/0/children/3/value",
        ],
    )?;
    for last in ["word%% next", "`a %% next`", "\\%% next"] {
        let input = wire.replace("%% next", &last.replace('\\', "\\\\"));
        check(
            &input,
            &format!("a %% hi {last}x y\nz\n"),
            &[
                "/children/0/children/1/value",
                "/children/0/children/2/value",
                "/children/0/children/3/value",
            ],
        )?;
    }
    Ok(())
}

#[test]
fn the_two_percent_marks_can_come_from_different_siblings() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0","children":[
        {"type":"paragraph","children":[
            {"type":"text","value":" a"},{"type":"text","value":" b "},
            {"type":"citation_group","raw":"%","children":[]},
            {"type":"citation_group","raw":"% hi","children":[]}
        ]}
    ]}"#;
    check(
        wire,
        " a b %% hi\n",
        &[
            "/children/0/children/0/value",
            "/children/0/children/1/value",
        ],
    )
}

#[test]
fn an_image_opened_by_a_sibling_keeps_percent_marks_literal() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0","children":[
        {"type":"paragraph","children":[
            {"type":"text","value":"a"},{"type":"citation_group","raw":"![","children":[]},
            {"type":"citation_group","raw":" %% ](u)","children":[]},
            {"type":"text","value":"x"},{"type":"text","value":"y"},{"type":"text","value":"\nz"}
        ]}
    ]}"#;
    check(
        wire,
        "a![ %% ](u)xy\nz\n",
        &["/children/0/children/5/value"],
    )
}

#[test]
fn a_literal_initial_pair_does_not_hide_the_next_opener() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0","children":[
        {"type":"paragraph","children":[{"type":"strong","children":[
            {"type":"comment","form":"line","value":"hi"},{"type":"comment","form":"line","value":"hi"},
            {"type":"text","value":"x"},{"type":"text","value":" y"},
            {"type":"soft_break"},{"type":"text","value":"z"}
        ]}]}
    ]}"#;
    check(
        wire,
        "{* %% hi %% hix y\nz*}\n",
        &[
            "/children/0/children/0/children/0/value",
            "/children/0/children/0/children/2/value",
            "/children/0/children/0/children/3/value",
        ],
    )
}

#[test]
fn repeated_comment_lines_do_not_consume_text_before_the_padding() -> Result<(), Error> {
    let raw = " ".repeat(2000) + &"a %% hi\n".repeat(2000);
    let wire = r#"{"type":"document","astVersion":"3.0","children":[
        {"type":"paragraph","children":[{"type":"text","value":"a"},{"type":"text","value":"b"},
            {"type":"citation_group","raw":"RAW","children":[]}
        ]}
    ]}"#
    .replace("RAW", &raw.replace('\n', "\\n"));
    check(&wire, &format!("ab{raw}"), &[])
}

#[test]
fn a_joined_cell_line_feed_is_padding_before_a_comment() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0","children":[{
        "type":"table","columns":[{"type":"table_column"},{"type":"table_column"}],
        "children":[{"type":"table_body","children":[{"type":"table_row","children":[
            {"type":"table_cell","header":false,"children":[{"type":"cell_paragraph",
                "children":[{"type":"text","value":" a"},{"type":"text","value":" b "},
                    {"type":"text","value":"\n"},{"type":"comment","form":"line","value":"hi"}]}]},
            {"type":"table_cell","header":false,"children":[{"type":"cell_paragraph",
                "children":[{"type":"code","value":"c"}]}]}
        ]}]}]}]}"#;
    check(
        wire,
        "|  a b  %% hi | `c` |\n",
        &[
            "/children/0/children/0/children/0/children/0/children/0/children/0/value",
            "/children/0/children/0/children/0/children/0/children/0/children/1/value",
            "/children/0/children/0/children/0/children/0/children/0/children/2/value",
        ],
    )
}

#[test]
fn an_initial_heading_comment_prevents_an_opaque_atom_from_opening() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0","children":[
        {"type":"heading","level":1,"children":[
            {"type":"comment","form":"line","value":"`a\nb %% c`"},
            {"type":"text","value":"x"},{"type":"text","value":" y"}
        ]}
    ]}"#;
    check(
        wire,
        "= %% `a b %% c`x y\n",
        &[
            "/children/0/children/0/value",
            "/children/0/children/1/value",
            "/children/0/children/2/value",
        ],
    )
}

#[test]
fn a_folded_break_inside_a_wrapper_precedes_the_comment() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0","children":[{
        "type":"table","columns":[{"type":"table_column"},{"type":"table_column"}],
        "children":[{"type":"table_body","children":[{"type":"table_row","children":[
            {"type":"table_cell","header":false,"children":[{"type":"cell_paragraph",
                "children":[{"type":"text","value":" a"},{"type":"text","value":" b "},
                    {"type":"small_caps","children":[{"type":"soft_break"},
                        {"type":"comment","form":"line","value":"hi"}]}]}]},
            {"type":"table_cell","header":false,"children":[{"type":"cell_paragraph",
                "children":[{"type":"code","value":"c"}]}]}
        ]}]}]}]}"#;
    check(
        wire,
        "|  a b %% hi | `c` |\n",
        &["/children/0/children/0/children/0/children/0/children/0/children/0/value"],
    )
}

#[test]
fn padding_before_an_exposed_or_a_direct_break_is_dropped() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0","children":[
        {"type":"paragraph","children":[
            {"type":"text","value":" a"},{"type":"text","value":" b "},TAIL
        ]}
    ]}"#;
    let tail = r#"{"type":"soft_break"},{"type":"text","value":"z"}"#;
    let wrapped = format!(r#"{{"type":"small_caps","children":[{tail}]}}"#);
    check(
        &wire.replace("TAIL", &wrapped),
        " a b\nz\n",
        &["/children/0/children/0/value"],
    )?;
    check(
        &wire.replace("TAIL", tail),
        " a b\nz\n",
        &["/children/0/children/0/value"],
    )
}

fn check_exposed_end(tail: &str, source: &str, below: &[&str]) -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0","children":[
        {"type":"paragraph","children":[
            {"type":"text","value":" a"},{"type":"text","value":" b "},TAIL
        ]}
    ]}"#;
    check(
        &wire.replace("TAIL", tail),
        source,
        &[
            &[
                "/children/0/children/0/value",
                "/children/0/children/1/value",
            ],
            below,
        ]
        .concat(),
    )
}

/// carve#8641: an empty wrapper writes nothing, so the blank before it ends the line.
#[test]
fn an_empty_wrapper_leaves_the_soft_break_trim_alone() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0","children":[
        {"type":"paragraph","children":[
            {"type":"text","value":" a"},{"type":"text","value":" b "},TAIL
        ]}
    ]}"#;
    for blank in ["", r#"{"type":"text","value":" "},"#] {
        let tail = format!(
            r#"{{"type":"small_caps","children":[]}},{blank}{{"type":"soft_break"}},{{"type":"text","value":"z"}}"#
        );
        check(
            &wire.replace("TAIL", &tail),
            " a b\nz\n",
            &["/children/0/children/0/value"],
        )?;
    }
    Ok(())
}

#[test]
fn padding_before_a_wrapped_line_feed_still_ends_the_line() -> Result<(), Error> {
    check_exposed_end(
        r#"{"type":"small_caps","children":[{"type":"text","value":" \nz"}]}"#,
        " a b  \nz\n",
        &["/children/0/children/2/children/0/value"],
    )
}

#[test]
fn a_folded_soft_break_already_trimmed_the_direct_text() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0","children":[{
        "type":"table","columns":[{"type":"table_column"},{"type":"table_column"}],
        "children":[{"type":"table_body","children":[{"type":"table_row","children":[
            {"type":"table_cell","header":false,"children":[{"type":"cell_paragraph",
                "children":[{"type":"text","value":" a"},{"type":"text","value":" b "},
                    {"type":"soft_break"},{"type":"comment","form":"line","value":"hi"}]}]},
            {"type":"table_cell","header":false,"children":[{"type":"cell_paragraph",
                "children":[{"type":"code","value":"c"}]}]}
        ]}]}]}]}"#;
    check(
        wire,
        "|  a b %% hi | `c` |\n",
        &["/children/0/children/0/children/0/children/0/children/0/children/0/value"],
    )
}

#[test]
fn a_directional_text_owns_the_trim_before_its_soft_break() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0","children":[
        {"type":"paragraph","children":[
            {"type":"text","value":" a"},{"type":"text","value":" b "},
            {"type":"text","value":" ","dir":"rtl"},{"type":"soft_break"},
            {"type":"text","value":"z"}
        ]}
    ]}"#;
    check(
        wire,
        " a b\nz\n",
        &["/children/0/children/0/value", "/children/0/children/2/dir"],
    )
}

#[test]
fn an_embedded_lf_exempts_only_its_own_text_run() -> Result<(), Error> {
    let wire = r#"{"type":"document","astVersion":"3.0","children":[
        {"type":"paragraph","children":[
            {"type":"text","value":" a"},{"type":"text","value":" b "},
            {"type":"small_caps","children":[]},{"type":"text","value":"\nz"}
        ]}
    ]}"#;
    check(
        wire,
        " a b \nz\n",
        &[
            "/children/0/children/0/value",
            "/children/0/children/1/value",
            "/children/0/children/3/value",
        ],
    )
}
