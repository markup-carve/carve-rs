//! C2-W-117: a text that reads back as a sign has a report, also where the group has another loss.
use crate::tree_losses::{FIELD, NODE, block, check, comment, row, soft, text};
use carve::api::{Carve, Error, TreeReadOptions, WriteOptions, decode_tree};
use serde_json::{Value, json};

fn sign(kind: &str, glyph: &str, source: &str) -> Value {
    json!({"type": "smart_punctuation", "kind": kind, "glyph": glyph, "source": source})
}

/// A paragraph with a text that joins the sign behind it, and a node that is lost.
fn lossy() -> Value {
    block(
        "paragraph",
        &json!([
            text("<===>"),
            sign("not_equal", "≠", "!="),
            block("emphasis", &json!([]))
        ]),
    )
}

/// carve-rs#6446: behind a text that ends in `>`, `!=` is text, so no source keeps both.
#[test]
fn a_text_in_front_of_a_sign_that_it_joins_is_reported() -> Result<(), Error> {
    for (kind, glyph, source) in [
        ("not_equal", "≠", "!="),
        ("greater_than_or_equal", "≥", ">="),
    ] {
        let joined = json!([text("<===>"), sign(kind, glyph, source)]);
        let blocks = [block("paragraph", &json!([])), block("paragraph", &joined)];
        check(
            &[block("block_quote", &json!(blocks))],
            &format!("> \\<\\===>{source}\n"),
            &[(NODE, "/0/0"), (FIELD, "/0/1/0/value")],
        )?;
    }
    Ok(())
}

/// The comment takes the closer of the pair, so the report of the pair stands for the text in it (C2-W-124).
#[test]
fn a_text_in_a_lost_pair_has_no_report_of_its_own() -> Result<(), Error> {
    let lost = block(
        "superscript",
        &json!([text("==>"), soft(), comment("line", "x")]),
    );
    check(
        &[row(&[json!([lost])])],
        "| {^==> %% x^} |\n",
        &[
            (NODE, "/0/0/0/0/0/0"),
            (NODE, "/0/0/0/0/0/0/1"),
            (FIELD, "/0/0/0/0/0/0/2/value"),
        ],
    )
}

/// The second paragraph takes the result of the first (C2-W-091).
#[test]
fn equal_paragraphs_each_have_their_reports() -> Result<(), Error> {
    let between = block("paragraph", &json!([text("x")]));
    check(
        &[lossy(), between, lossy()],
        "\\<\\===>!=\n\nx\n\n\\<\\===>!=\n",
        &[
            (FIELD, "/0/0/value"),
            (NODE, "/0/2"),
            (FIELD, "/2/0/value"),
            (NODE, "/2/2"),
        ],
    )
}

/// The links read back as text with a sign in it, which is none of the text between them.
#[test]
fn a_text_between_lost_links_with_a_sign_has_no_report() -> Result<(), Error> {
    let link =
        json!({"type": "link", "href": "a b", "tooltip": "q ==> r", "children": [text("x")]});
    check(
        &[block(
            "paragraph",
            &json!([text("z"), link, text(" ==> "), link]),
        )],
        "z[x](a b \"q ==> r\") \\==> [x](a b \"q ==> r\")\n",
        &[(NODE, "/0/1"), (NODE, "/0/3")],
    )
}

/// As above for the format of raw content.
#[test]
fn a_text_between_lost_formats_with_a_sign_has_no_report() -> Result<(), Error> {
    let raw = json!({"type": "raw_inline", "format": "a ==> b", "value": "x"});
    check(
        &[block(
            "paragraph",
            &json!([text("z"), raw, text(" ==> "), raw]),
        )],
        "z`x`{=a ==> b} \\==> `x`{=a ==> b}\n",
        &[(NODE, "/0/1"), (NODE, "/0/3")],
    )
}

/// The source holds the sign of the first paragraph alone: the content of the include stands in its target.
#[test]
fn a_sign_with_no_place_in_the_source_hides_no_report() -> Result<(), Error> {
    let content = block(
        "paragraph",
        &json!([sign("rightwards_double_arrow", "⇒", "==>")]),
    );
    let include =
        json!({"type": "include", "path": "a.crv", "file": "a.crv", "children": [content]});
    check(
        &[lossy(), include],
        "\\<\\===>!=\n\n{{ a.crv }}\n",
        &[(FIELD, "/0/0/value"), (NODE, "/0/2")],
    )
}

/// The first paragraph splits and the empty one is gone, so that the count of the blocks stays the same.
#[test]
fn a_text_behind_a_split_block_has_no_report() -> Result<(), Error> {
    let losses = losses(&[
        block("paragraph", &json!([text("x\n\n==>")])),
        block("paragraph", &json!([text("==>")])),
        block("paragraph", &json!([])),
    ])?;
    assert!(!losses.contains(&"/1/0/value".to_string()), "{losses:?}");
    Ok(())
}

/// The quotes of the tooltips read back as signs, not the one between the links.
#[test]
fn a_quote_between_lost_links_with_tooltips_has_no_report() -> Result<(), Error> {
    let link = json!({"type": "link", "href": "a b", "tooltip": "q", "children": [text("x")]});
    let blocks = [block(
        "paragraph",
        &json!([text("z"), link, text(" \" "), link]),
    )];
    assert_eq!(losses(&blocks)?, ["/0/1", "/0/3"]);
    Ok(())
}

#[test]
fn a_text_in_the_caption_of_an_include_is_reported() -> Result<(), Error> {
    let caption = block("caption", &json!([lossy()]));
    let include = json!({"type": "include", "path": "part.crv", "options": {"code": "rust"},
        "caption": caption});
    let losses = losses(&[include])?;
    assert_eq!(losses, ["/0/caption/0/0/value", "/0/caption/0/2"]);
    Ok(())
}

/// The arrow of the second paragraph is lost too, so that the source holds as many arrows as the tree.
#[test]
fn a_lost_sign_elsewhere_hides_no_report() -> Result<(), Error> {
    let citation = json!({"type": "citation_group", "raw": "\\", "children": []});
    let arrow = sign("rightwards_double_arrow", "⇒", "==>");
    let losses = losses(&[lossy(), block("paragraph", &json!([citation, arrow]))])?;
    assert!(losses.contains(&"/0/0/value".to_string()), "{losses:?}");
    Ok(())
}

/// Small caps have no source form, so their content stands alone and keeps its own reports.
#[test]
fn a_text_in_flattened_small_caps_is_reported() -> Result<(), Error> {
    let caps = block(
        "small_caps",
        &json!([text("<===>"), sign("not_equal", "≠", "!=")]),
    );
    let losses = losses(&[block("paragraph", &json!([caps]))])?;
    assert_eq!(losses, ["/0/0", "/0/0/0/value"]);
    Ok(())
}

/// A block that is gone joins no other block to the first one, so that the bounds hold for each.
#[test]
fn a_lost_block_behind_a_long_one_hides_no_report() -> Result<(), Error> {
    let long = block("paragraph", &json!([text(&"a".repeat(200_000))]));
    let losses = losses(&[lossy(), long, block("paragraph", &json!([]))])?;
    assert_eq!(losses, ["/0/0/value", "/0/2", "/2"]);
    Ok(())
}

/// The second paragraph gives the characters of the half that splits off the first one, which holds the false sign.
#[test]
fn a_block_that_resembles_a_split_half_hides_no_report() -> Result<(), Error> {
    let split = json!([
        text("x\n\n"),
        block("emphasis", &json!([])),
        text("<===>"),
        sign("not_equal", "≠", "!=")
    ]);
    let raw = json!({"type": "raw_inline", "format": "", "value": "<===>!="});
    let losses = losses(&[
        block("paragraph", &split),
        block("paragraph", &json!([raw])),
    ])?;
    assert!(losses.contains(&"/0/2/value".to_string()), "{losses:?}");
    Ok(())
}

/// The brackets of the lost links are more edits than one comparison allows.
#[test]
fn a_lost_block_behind_many_losses_hides_no_report() -> Result<(), Error> {
    let lossy = |at: usize| {
        let link = json!({"type": "link", "href": "a b", "children": [text("y")]});
        let first = text(&format!("w{at} "));
        let empty = block("emphasis", &json!([]));
        let not_equal = sign("not_equal", "≠", "!=");
        let children = json!([first, empty, link, text("<===>"), not_equal]);
        block("paragraph", &children)
    };
    let mut blocks: Vec<_> = (0..300).map(lossy).collect();
    blocks.push(block("paragraph", &json!([])));
    let losses = losses(&blocks)?;
    let values = losses.iter().filter(|path| path.ends_with("/3/value"));
    assert_eq!(values.count(), 300);
    Ok(())
}

/// The lost paragraph has the letters of each block behind it but no place in the source.
#[test]
fn an_intact_text_behind_a_lost_block_with_its_letters_has_no_report() -> Result<(), Error> {
    let mut blocks = vec![json!({"type": "paragraph", "attrs": {"id": "yab"}, "children": []})];
    let link = json!({"type": "link", "href": "a b", "children": [text("y")]});
    let arrow = sign("long_left_right_double_arrow", "⟺", "<===>");
    for at in 0..200 {
        let first = if at % 2 == 0 {
            text("<===>")
        } else {
            arrow.clone()
        };
        let children = json!([first, block("emphasis", &json!([])), link]);
        blocks.push(block("paragraph", &children));
    }
    let losses = losses(&blocks)?;
    assert!(!losses.iter().any(|path| path.ends_with("/value")));
    Ok(())
}

/// Each second block has other signs than its source, so that all blocks join into one run past the bounds.
#[test]
fn many_joined_blocks_hide_no_report() -> Result<(), Error> {
    let not_equal = sign("not_equal", "≠", "!=");
    let mut blocks = Vec::new();
    for at in 0..400 {
        let empty = block("emphasis", &json!([]));
        let first = text(&format!("w{at}\n\n"));
        let split = json!([first, empty, text("<===>"), not_equal]);
        let last = text(&format!(" k{at}"));
        blocks.push(block("paragraph", &split));
        blocks.push(block("paragraph", &json!([text("<===>"), not_equal, last])));
    }
    let losses = losses(&blocks)?;
    let values = losses.iter().filter(|path| path.ends_with("/2/value"));
    assert_eq!(values.count(), 400);
    Ok(())
}

/// The source holds no letter of the lost classes, so that they tell no block from another one.
#[test]
fn many_lost_attributes_hide_no_report() -> Result<(), Error> {
    let caps =
        json!({"type": "small_caps", "attrs": {"classes": ["name"]}, "children": [text("SC")]});
    let blocks: Vec<_> = (0..150)
        .map(|at| {
            let first = text(&format!("Note w{at} "));
            let not_equal = sign("not_equal", "≠", "!=");
            block(
                "paragraph",
                &json!([first, caps, text(" <===>"), not_equal, text(" z")]),
            )
        })
        .collect();
    let losses = losses(&blocks)?;
    let values = losses.iter().filter(|path| path.ends_with("/2/value"));
    assert_eq!(values.count(), 150);
    Ok(())
}

/// The first arrow is lost and the second one is false, each with as many bytes in front of it.
#[test]
fn a_lost_sign_at_the_same_place_of_another_block_hides_no_report() -> Result<(), Error> {
    let citation = |raw: &str| json!({"type": "citation_group", "raw": raw, "children": []});
    let arrow = sign("rightwards_double_arrow", "⇒", "==>");
    let losses = losses(&[
        block("paragraph", &json!([text("a"), citation("\\"), arrow])),
        block("paragraph", &json!([text("a "), citation("="), text("=>")])),
    ])?;
    assert!(losses.contains(&"/1/2/value".to_string()), "{losses:?}");
    Ok(())
}

/// The paths of the reports.
fn losses(blocks: &[Value]) -> Result<Vec<String>, Error> {
    let tree = json!({"type": "document", "astVersion": "3.0", "children": blocks});
    let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default())?;
    let written = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    let paths = written
        .diagnostics
        .iter()
        .filter_map(|loss| loss.path.as_ref());
    Ok(paths.map(|path| path.replace("/children/", "/")).collect())
}
