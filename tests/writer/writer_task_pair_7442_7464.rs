//! markup-carve/carve#7442, markup-carve/carve#7464: the text behind an escaped task-shaped pair at the start of an
//! item keeps bare emphasis delimiters (C2-W-069), and its bracket runs take a backslash (C2-W-088).

use carve::api::{Carve, FormatOptions, ImportFormat, ImportOptions, LossOptions, json::call};
use serde_json::{Value, json};

const LEADS: [&str; 6] = ["- ", ". ", "> - ", "- - ", "- > - ", "- a\n- "];

fn fmt(input: &str) -> String {
    Carve::new()
        .format(input, &FormatOptions::default())
        .expect("format")
        .to_string()
}

fn import(input: &str) -> String {
    Carve::new()
        .import_from(
            input,
            ImportFormat::Gfm,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("import")
        .source
}

#[test]
fn emphasis_keeps_the_bare_delimiters() {
    for lead in LEADS {
        for tail in [
            "/b/ w",
            "*b* w",
            "/b/ [z](/u)",
            "/b/ w \\[c]",
            "*b* w \\[c]",
            "/b/ /c/ \\[d]",
            "/b/ *c* \\[d]",
        ] {
            for end in ["\n", "\n\n[y]: /u\n"] {
                let source = format!("{lead}\\[x] {tail}{end}");
                assert_eq!(fmt(&source), source);
            }
        }
    }
}

#[test]
fn emphasis_keeps_them_behind_more_than_one_space() {
    for gap in ["  ", "    ", "     ", "      "] {
        let source = format!("- \\[x]{gap}/b/ w \\[c]\n");
        assert_eq!(fmt(&source), source);
    }
}

#[test]
fn every_bracket_run_takes_a_backslash() {
    for lead in LEADS {
        for pair in ["\\[x]", "\\[ ]", "\\[>]", "\\[-]"] {
            for (tail, want) in [
                (" w [c]", " w \\[c]"),
                (" [c]", " \\[c]"),
                (" [ ] w", " \\[ ] w"),
                (" [c] [d]", " \\[c] \\[d]"),
                (" /[c]/ w", " /\\[c]/ w"),
                (" [l](/u) [c]", " [l](/u) \\[c]"),
            ] {
                let want = format!("{lead}{pair}{want}\n");
                assert_eq!(fmt(&format!("{lead}{pair}{tail}\n")), want);
                assert_eq!(fmt(&want), want);
            }
        }
    }
}

#[test]
fn brackets_stay_bare_behind_a_box_the_tree_holds() {
    for source in ["- [x] [c] w\n", "- [ ] w [c]\n"] {
        assert_eq!(fmt(source), source);
    }
}

#[test]
fn gfm_import_keeps_the_bare_delimiters() {
    assert_eq!(import("- \\[x] *b* [z](/u)\n"), "- \\[x] /b/ [z](/u)\n");
    assert_eq!(import("- \\[x] *b* w [c]\n"), "- \\[x] /b/ w \\[c]\n");
}

#[test]
fn reads_a_pair_that_stands_in_several_text_nodes() {
    for parts in [
        vec!["[", "x] w "],
        vec!["[x", "] w "],
        vec!["[x]", " w "],
        vec!["[x] ", "w "],
        vec!["[", "x", "]", " ", "w "],
    ] {
        let mut children: Vec<Value> = parts
            .iter()
            .map(|value| json!({"type":"text","value":value}))
            .collect();
        children.push(json!({"type":"emphasis","children":[{"type":"text","value":"b"}]}));
        children.push(json!({"type":"text","value":" [c]"}));
        let tree = json!({"type":"document","astVersion":"3.0","children":[
            {"type":"list","marker":{"char":"-","kind":"bullet"},"spacing":"tight","children":[
                {"type":"list_item","children":[{"type":"paragraph","children":children}]}]},
            {"type":"link_reference_definition","namespace":"link","key":"y","href":"/u"}
        ]});
        let output: Value =
            serde_json::from_str(&call(&json!({"call":"write","tree":tree}).to_string()))
                .expect("json");
        assert_eq!(
            output["ok"]["output"], "- \\[x] w /b/ \\[c]\n\n[y]: /u\n",
            "{parts:?} {output}"
        );
    }
}
