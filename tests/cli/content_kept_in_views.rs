//! Output that a view of the document lost or changed: contents lists, extension slots, profiles, indexes, imports.
use crate::cli_stdin::WriteStdin;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn run_in(dir: &Path, args: &[&str], input: &str) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_carve"))
        .current_dir(dir)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("start carve");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all_or_broken_pipe(input.as_bytes())
        .expect("write input");
    let output = child.wait_with_output().expect("wait for carve");
    String::from_utf8(output.stdout).expect("UTF-8 output")
}

fn run(args: &[&str], input: &str) -> String {
    run_in(&std::env::temp_dir(), args, input)
}

fn dir(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("carve-views-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create a directory");
    for (file, text) in files {
        std::fs::write(dir.join(file), text).expect("write a file");
    }
    dir
}

#[test]
fn a_contents_list_copies_a_title_without_its_notes_and_ids() {
    let input = "= a [sp]{#dup} *b[^m]* [^m]\n\nz\n\n[^m]: x\n";
    let entry = r##"<a href="#a-sp-b">a <span>sp</span> <strong>b</strong></a>"##;
    for extensions in [
        r#"["carve.toc"]"#,
        r#"["carve.headingNumbers","carve.toc"]"#,
    ] {
        let html = run(&["render", "--extensions", extensions], input);
        assert!(html.contains(entry), "{html}");
        assert!(html.contains(r#"<span id="dup">sp</span>"#), "{html}");
        assert_eq!(html.matches(r#"role="doc-backlink""#).count(), 2, "{html}");
    }
    let placed = run(
        &["render", "--extensions", r#"["carve.tocPlacement"]"#],
        &format!("::: toc\n:::\n\n{input}"),
    );
    assert!(placed.contains(entry), "{placed}");
}

#[test]
fn a_heading_shift_reaches_the_slots_of_an_extension() {
    // The contents list makes the render take the view for transforms.
    for extensions in [r#"["carve.details"]"#, r#"["carve.details","carve.toc"]"#] {
        let html = run(
            &["render", "--heading-shift", "2", "--extensions", extensions],
            "::: details \"T\"\n= A\n:::\n",
        );
        assert!(html.contains(r#"<h3 id="A">A</h3>"#), "{html}");
    }
}

#[test]
fn an_included_heading_in_a_tab_opens_no_section() {
    let dir = dir(
        "tab",
        &[
            (
                "t.crv",
                ":::: tabs\n::: tab \"A\"\n{{ h.crv }}\n:::\n::::\n",
            ),
            ("h.crv", "= Inner\n\nx\n"),
        ],
    );
    let html = run_in(
        &dir,
        &["render", "--extensions", r#"["carve.tabs"]"#, "t.crv"],
        "",
    );
    assert!(html.contains(r#"<h1 id="Inner">Inner</h1>"#), "{html}");
    assert!(!html.contains("<section"), "{html}");
}

#[test]
fn a_degraded_block_keeps_the_text_of_claimed_extensions() {
    let input = "= Hello :wiki[Main Page]\n\n| :cite[doe] | b |\n";
    let extensions = r#"["carve.wiki","carve.cite"]"#;
    let args = ["render", "--profile", "comment", "--extensions", extensions];
    assert_eq!(
        run(&args, input),
        "<p># Hello Main Page</p>\n<p>doe | b</p>\n"
    );
    assert_eq!(
        run(&[&args[..], &["--to", "markdown"]].concat(), input),
        "\\# Hello Main Page\n\ndoe | b\n"
    );
}

#[test]
fn an_index_entry_reads_abbreviations_in_the_file_of_the_index() {
    let own = "*[AB]: exp7\n\n:index[AB]\n";
    let dir = dir(
        "index",
        &[
            ("main.crv", "::: index\n:::\n\n{{ b.crv }}\n"),
            ("b.crv", own),
        ],
    );
    let args = ["render", "--extensions", r#"["carve.index"]"#];
    let html = run_in(&dir, &[&args[..], &["main.crv"]].concat(), "");
    assert!(html.contains("<li>AB <a "), "{html}");
    let html = run(&args, &format!("::: index\n:::\n\n{own}"));
    assert!(
        html.contains(r#"<li><abbr title="exp7">AB</abbr> <a "#),
        "{html}"
    );
}

#[test]
fn a_profile_keeps_the_notes_that_never_had_a_reference() {
    let input = "a\n\n[^x]: unused note [^y]\n\n[^y]: second\n";
    let export = |to, input| run(&["render", "--to", to, "--profile", "article"], input);
    assert_eq!(
        export("markdown", input),
        "a\n\n[^x]: unused note [^y]\n[^y]: second\n"
    );
    assert_eq!(
        export("plain", input),
        "a\n\n[^x]: unused note [y]\n[^y]: second\n"
    );
    // Notes that only name each other never had a reference in the text either.
    let cycle = "a\n\n[^c]: one [^d]\n\n[^d]: two [^c]\n";
    assert_eq!(
        export("markdown", cycle),
        "a\n\n[^c]: one [^d]\n[^d]: two [^c]\n"
    );
    // No export writes the named slots of an extension, so a reference there keeps no note and drops none.
    let slot = r#"{"type":"document","astVersion":"3.0","extensions":[{"name":"x.y","version":"1.0.0","required":false,"slots":["s"]}],"children":[{"type":"block_extension","name":"x.y","version":"1.0.0","children":[],"slots":{"s":[{"type":"paragraph","children":[{"type":"footnote_ref","key":"a","namespace":"footnote"}]}]},"fallback":[{"type":"paragraph","children":[{"type":"text","value":"fb"}]}]},{"type":"footnote","key":"a","namespace":"footnote","children":[{"type":"paragraph","children":[{"type":"text","value":"note a"}]}]}]}"#;
    let args = ["render", "--from-ast", "--to", "markdown"];
    assert_eq!(
        run(&[&args[..], &["--profile", "article"]].concat(), slot),
        "fb\n\n[^a]: note a\n"
    );
    // The heading degrades with its reference, so its note is not written (C2-H-094).
    let degraded = run(
        &["render", "--to", "markdown", "--profile", "comment"],
        "= a [^x]\n\n[^x]: note\n",
    );
    assert!(!degraded.contains("note"), "{degraded}");
}

#[test]
fn a_profile_keeps_the_title_that_a_definition_gives() {
    let markdown = run(
        &["render", "--to", "markdown", "--profile", "comment"],
        "a [t][r]\n\n[r]: /u {title=\"T\"}\n",
    );
    assert_eq!(markdown, "a [t](/u \"T\")\n");
}

#[test]
fn a_profile_without_definitions_writes_none() {
    let input = "a [t][k]\n\n[k]: /k {title=\"K\"}\n\n[u]: /u {title=\"U\"}\n";
    for (profile, to, expected) in [
        ("comment", "markdown", "a [t](/k \"K\")\n"),
        ("comment", "plain", "a t\n"),
        ("minimal", "markdown", "a t\n"),
        ("minimal", "plain", "a t\n"),
    ] {
        let text = run(&["render", "--to", to, "--profile", profile], input);
        assert_eq!(text, expected, "{profile} {to}");
    }
}

/// C2-H-165 reads the fallback in a degraded block; a heading id reads the children.
#[test]
fn a_fallback_is_text_of_a_degraded_block_only() {
    let render = |children: &str, profile| {
        let json = format!(
            r#"{{"type":"document","astVersion":"3.0","extensions":[{{"name":"acme.x","version":"1.0.0","required":false,"slots":[]}}],"children":[{{"type":"heading","level":1,"children":[{{"type":"text","value":"A "}},{{"type":"inline_extension","name":"acme.x","version":"1.0.0","children":[{children}],"fallback":[{{"type":"text","value":"F"}}]}}]}}]}}"#
        );
        let tree = carve::api::decode_tree(&json, &carve::api::TreeReadOptions::default())
            .expect("a valid tree");
        let mut options = carve::api::RenderOptions::default();
        options.profile = profile;
        carve::api::render_tree(&tree, &options).expect("a render")
    };
    for (children, id) in [("", "A"), (r#"{"type":"text","value":"C"}"#, "A-C")] {
        let html = render(children, carve::api::Profile::Full);
        assert!(html.contains(&format!("id=\"{id}\"")), "{html}");
        let html = render(children, carve::api::Profile::Minimal);
        assert_eq!(html.trim_end(), "<p># A F</p>");
    }
}

#[test]
fn dropped_lines_at_the_end_of_a_paragraph_leave_no_blank_line() {
    let input = "- a\n  %% c\n  %% d\n  ```\n  x\n  ```\n- b\n";
    let markdown = run(&["render", "--to", "markdown"], input);
    assert_eq!(markdown, "- a\n  ```\n  x\n  ```\n- b\n");
}

/// carve#8724: a blank text behind a break of a cell is left out, whatever stands behind it.
#[test]
fn text_behind_a_break_in_a_cell_stays_text() {
    for (cell, last) in [
        (
            "<b>Bob<br></b> <i>CEO</i> #tag *x* [z](u)",
            r"+ /CEO/ \#tag \*x* \[z](u) |",
        ),
        ("<b>a<br></b> <i>c</i> *x* {+y+}", r"+ /c/ \*x\* \{+y+} |"),
    ] {
        let html = format!("<table><tr><td>{cell}</td></tr></table>");
        let carve = run(&["import", "--from", "html"], &html);
        assert_eq!(carve.lines().last(), Some(last), "{carve}");
        let read = run(&["render"], &carve);
        assert!(read.contains("*x*"), "{read}");
        assert_eq!(run(&["render"], &run(&["fmt"], &carve)), read);
    }
}

/// A no-break space at the end of a cell has no spelling; the loss names that node only.
#[test]
fn a_lost_no_break_space_of_a_cell_is_reported_once() {
    let cell = r#"{"type":"cell_paragraph","children":[{"type":"text","value":"a"},{"type":"non_breaking_space"}]}"#;
    let tree = format!(
        r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"table","columns":[{{"type":"table_column"}}],"children":[{{"type":"table_body","children":[{{"type":"table_row","children":[{{"type":"table_cell","header":false,"children":[{cell}]}}]}}]}}]}}]}}"#
    );
    let tree = carve::api::decode_tree(&tree, &carve::api::TreeReadOptions::default())
        .expect("a valid tree");
    let written = carve::api::Carve::new()
        .write_with_diagnostics(&tree, &carve::api::WriteOptions::default())
        .expect("a written tree");
    let paths: Vec<_> = written
        .diagnostics
        .iter()
        .map(|entry| entry.path.as_deref().unwrap_or_default())
        .collect();
    let path = "/children/0/children/0/children/0/children/0/children/0/children/1";
    assert_eq!(paths, [path]);
}
