//! C2-T command dispatch and error categories through the public binary.
use crate::cli_stdin::WriteStdin;
use std::process::{Command, Stdio};

fn run(args: &[&str], input: &str) -> (i32, String, String) {
    let binary = std::env::var("CARVE_CLI_TEST_BIN")
        .unwrap_or_else(|_| env!("CARGO_BIN_EXE_carve").to_string());
    let mut child = Command::new(binary)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // The binary may exit before reading stdin (usage error), closing the pipe.
    child
        .stdin
        .take()
        .unwrap()
        .write_all_or_broken_pipe(input.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    (
        output.status.code().unwrap(),
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

#[test]
fn commands_use_the_same_file_and_error_contract() {
    assert_eq!(run(&["fmt", "-"], "a\n"), (0, "a\n".into(), String::new()));
    assert_eq!(
        run(&["import", "--from", "html", "-"], "<p>a</p>"),
        (0, "a\n".into(), String::new())
    );
    let (status, stdout, stderr) = run(&["migrate-ast", "-"], "not json\n");
    assert_eq!((status, stdout), (2, String::new()));
    assert!(stderr.starts_with("carve[ast-json-invalid]:"));
    let (status, stdout, stderr) = run(&["render", "--bogus", "-"], "a\n");
    assert_eq!((status, stdout), (2, String::new()));
    assert!(stderr.starts_with("carve[usage]:"));
}

/// C2-T-034 (carve#7524): a `field-unspellable` loss is reported beside the
/// nearest source and the file exits 0; `--strict-losses` fails it with
/// `render-loss`. An allowed code is no loss (C2-T-025, carve#6746).
#[test]
fn import_writes_the_nearest_source_of_a_writer_loss() {
    let html = "<table><tr><td valign=\"baseline\">a</td></tr></table>";
    let line =
        "field-unspellable Carve source cannot spell field valign of a table_cell node here\n";
    let (status, stdout, stderr) = run(&["import", "--from", "html", "-"], html);
    assert_eq!((status, stdout.as_str()), (0, "| a |\n"));
    assert_eq!(stderr, format!("<stdin>: warning {line}"));
    assert_eq!(
        run(
            &[
                "import",
                "--from",
                "html",
                "--allow-loss",
                "field-unspellable",
                "-"
            ],
            html
        ),
        (0, "| a |\n".into(), String::new())
    );
    let (status, stdout, stderr) = run(&["import", "--from", "html", "--strict-losses", "-"], html);
    assert_eq!((status, stdout), (1, String::new()));
    assert_eq!(
        stderr,
        format!("carve[render-loss]: <stdin>: the import lost content\n<stdin>: error {line}")
    );
    let root =
        std::env::temp_dir().join(format!("carve-import-writer-loss-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let lost = root.join("lost.html");
    let kept = root.join("kept.html");
    std::fs::write(&lost, html).unwrap();
    std::fs::write(&kept, "<p>ok</p>").unwrap();
    let (status, stdout, _) = run(
        &[
            "import",
            "--from",
            "html",
            lost.to_str().unwrap(),
            kept.to_str().unwrap(),
        ],
        "",
    );
    assert_eq!((status, stdout), (0, "| a |\nok\n".into()));
}

/// carve#6746: CC-2107, CC-2108 and the document `lang` of C2-M-004 write the
/// source and report the loss without `--allow-loss` (C2-T-034, carve#7524),
/// and write it with no report with it, also under `--strict-losses` (C2-T-026).
#[test]
fn import_writes_the_source_of_an_allowed_writer_loss() {
    let cases = [
        (
            r#"<table><tr><td>a</td><td rowspan="2">r</td></tr><tr><td colspan="2">w</td></tr></table>"#,
            "| a | r |\n| w | < |\n",
        ),
        (
            r#"<table><thead><tr><th>a</th><th rowspan="2">r</th></tr><tr><th colspan="2">w</th></tr></thead></table>"#,
            "|= a |= r |\n|= w |= < |\n",
        ),
        (
            r#"<table><tr><td>a</td><td rowspan="3">r</td></tr><tr><td colspan="2">w</td></tr><tr><td>b</td></tr></table>"#,
            "| a | r |\n| w | < |\n| b | ^ |\n",
        ),
        (
            r#"<table><tr><td>a</td><td>b</td><td rowspan="2">r</td></tr><tr><td>c</td><td colspan="2">w</td></tr></table>"#,
            "| a | b | r |\n| c | w | < |\n",
        ),
        (
            r#"<html lang="en"><body><table><tr><td>a</td><td rowspan="2">r</td></tr><tr><td colspan="2">w</td></tr></table></body></html>"#,
            "| a | r |\n| w | < |\n",
        ),
    ];
    for (html, source) in cases {
        let (status, stdout, stderr) = run(&["import", "--from", "html", "-"], html);
        assert_eq!((status, stdout.as_str()), (0, source), "{html}");
        assert!(
            stderr.starts_with("<stdin>: warning field-unspellable "),
            "{stderr}"
        );
        for strict in [false, true] {
            let mut args = vec![
                "import",
                "--from",
                "html",
                "--allow-loss",
                "field-unspellable",
            ];
            if strict {
                args.push("--strict-losses");
            }
            args.push("-");
            assert_eq!(
                run(&args, html),
                (0, source.into(), String::new()),
                "{html}"
            );
        }
    }
}

#[test]
fn region_command_restores_inclusive_ranges_and_code_markers() {
    assert_eq!(
        run(
            &["region", "demo", "-"],
            "%% #region demo\nline\n%% #endregion\n"
        ),
        (0, "{\"end\":2,\"start\":2}\n".into(), String::new())
    );
    assert_eq!(
        run(
            &["region", "--code", "demo", "-"],
            "// #region demo\ncode\n// #endregion\n"
        ),
        (0, "{\"end\":2,\"start\":2}\n".into(), String::new())
    );
    // carve-rs#5634: the C2-T-040 category format, with the status it had.
    let (status, _, stderr) = run(&["region", "missing", "-"], "plain\n");
    assert_eq!(status, 1);
    assert_eq!(
        stderr,
        "carve[include-unresolved]: -: region missing is not opened in the file\n"
    );
    let (status, _, stderr) = run(&["region", "--bogus", "demo", "-"], "");
    assert_eq!(status, 2);
    assert!(stderr.starts_with("carve[usage]: "), "{stderr}");
}

#[test]
fn directory_import_converts_links_assets_and_reports_without_overwrite() {
    let root = std::env::temp_dir().join(format!(
        "carve-import-directory-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let source = root.join("source");
    let target = root.join("target");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(source.join("a.md"), "Hello\n\n[Next](b.md)\n").unwrap();
    std::fs::write(source.join("b.md"), "# Next\n").unwrap();
    std::fs::write(source.join("image.png"), b"asset").unwrap();
    let args = [
        "import",
        "--from",
        "gfm",
        "--directory",
        source.to_str().unwrap(),
        "--output",
        target.to_str().unwrap(),
    ];
    let (status, stdout, stderr) = run(&args, "");
    assert_eq!((status, stderr.as_str()), (0, ""));
    assert!(stdout.contains("2 file(s) converted; 1 asset(s) copied"));
    assert_eq!(
        std::fs::read_to_string(target.join("a.crv")).unwrap(),
        "Hello\n\n[Next](b.crv)\n"
    );
    assert_eq!(
        std::fs::read_to_string(target.join("b.crv")).unwrap(),
        "= Next\n"
    );
    assert_eq!(std::fs::read(target.join("image.png")).unwrap(), b"asset");
    let report: serde_json::Value =
        serde_json::from_slice(&std::fs::read(target.join("migration-report.json")).unwrap())
            .unwrap();
    assert_eq!(report["files"][0]["links"][0]["status"], "rewritten");
    let (again, _, _) = run(&args, "");
    assert_eq!(again, 2);
    let mut ignored = args.to_vec();
    ignored.extend(["--allow-loss", "bogus"]);
    let (status, _, stderr) = run(&ignored, "");
    assert_eq!(status, 2);
    assert!(stderr.contains("not supported for directory import"));
}

#[test]
fn directory_import_rejects_source_containment_and_reports_missing_links() {
    let root = std::env::temp_dir().join(format!(
        "carve-import-directory-safety-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let source = root.join("source");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(source.join("a.md"), "[Missing](absent.md)\n").unwrap();
    let nested = source.join("nested");
    let args = [
        "import",
        "--from",
        "gfm",
        "--directory",
        source.to_str().unwrap(),
        "--output",
        nested.to_str().unwrap(),
    ];
    assert_eq!(run(&args, "").0, 2);
    assert!(!nested.exists());
    let output = root.join("output");
    let args = [
        "import",
        "--from",
        "gfm",
        "--directory",
        source.to_str().unwrap(),
        "--output",
        output.to_str().unwrap(),
    ];
    assert_eq!(run(&args, "").0, 0);
    let report: serde_json::Value =
        serde_json::from_slice(&std::fs::read(output.join("migration-report.json")).unwrap())
            .unwrap();
    assert_eq!(report["files"][0]["links"][0]["status"], "unresolved");
    assert_eq!(report["review"], serde_json::json!(["a.md"]));
}

/// Raw HTML, and the status of a link to `#x`.
fn deep_tag_cases() -> Vec<(String, &'static str)> {
    let deep = "<div>".repeat(700);
    let blocks = "<div>".repeat(20);
    let bold = (0..610).fold(String::new(), |bold, at| {
        bold + &format!("<b id=\"b{at}\">")
    });
    let templates = |closed| {
        format!(
            "<div>{}{deep}{}",
            "<template>".repeat(700),
            "</template>".repeat(closed)
        )
    };
    vec![
        (format!("{deep}<svg><template/></svg><i id=\"x\">"), "valid"),
        (
            format!("{deep}<svg><template><a id=\"x\"></a></template></svg>"),
            "valid",
        ),
        (
            format!("{deep}<svg><title/><style/></svg><i id=\"x\">"),
            "valid",
        ),
        (
            format!("{deep}<svg><p><template><i id=\"x\"></i></template>"),
            "unresolved",
        ),
        (
            format!(
                "{deep}<svg><foreignObject><template><i id=\"x\"></i></template></foreignObject></svg>"
            ),
            "unresolved",
        ),
        (format!("{deep}<template/><i id=\"x\"></i>"), "unresolved"),
        (
            format!("{deep}<script/>\"<i id='x'>\"</script>"),
            "unresolved",
        ),
        (
            format!("{deep}<div><svg></div><style>/*<!--*/</style><i id=\"x\">"),
            "valid",
        ),
        (
            format!("{deep}<svg><style><![CDATA[ a > b <!-- ]]></style></svg><i id=\"x\">"),
            "valid",
        ),
        (
            format!("{deep}<svg><desc><template><i id=\"x\"></i></template></desc></svg>"),
            "unresolved",
        ),
        (
            format!("{deep}<math><mtext><script>\"<i id='x'>\"</script></mtext></math>"),
            "unresolved",
        ),
        (
            format!("{deep}<template><svg><template></template></svg><i id=\"x\"></i></template>"),
            "unresolved",
        ),
        (format!("{}<i id=\"x\"></i>", templates(699)), "unresolved"),
        (format!("{}<i id=\"x\"></i>", templates(700)), "valid"),
        (format!("{}<i id=\"x\"></i>", templates(200)), "unresolved"),
        (format!("<form>{deep}<form id=\"x\">"), "unresolved"),
        (
            format!("<div><template>{deep}</template><form id=\"x\">"),
            "valid",
        ),
        (format!("{deep}<tr id=\"x\">"), "unresolved"),
        (
            format!(
                "<div>{}<svg></p><style>/*<!--*/</style><i id=\"x\">",
                "<b><div></b>".repeat(320)
            ),
            "valid",
        ),
        // The tag of the template, or the text, opens the elements that pass the limit.
        (
            format!(
                "<div><p>{bold}</p>{blocks}<span><template><i id=\"x\"></i></template></span></div>"
            ),
            "unresolved",
        ),
        (
            format!("<div><template><p>{bold}</p>{blocks}x<i id=\"x\"></i></template></div>"),
            "unresolved",
        ),
    ]
}

/// carve#8840: past the depth limit, template, SVG and text content stay apart.
#[test]
fn directory_import_keeps_the_context_of_deep_tags() {
    let root = std::env::temp_dir().join(format!(
        "carve-import-directory-flat-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let (source, output) = (root.join("source"), root.join("output"));
    std::fs::create_dir_all(&source).unwrap();
    let cases = deep_tag_cases();
    for (at, (html, _)) in cases.iter().enumerate() {
        std::fs::write(
            source.join(format!("{at:02}.md")),
            format!("[x](#x)\n\n{html}\n"),
        )
        .unwrap();
    }
    let args = [
        "import",
        "--from",
        "gfm",
        "--directory",
        source.to_str().unwrap(),
        "--output",
        output.to_str().unwrap(),
    ];
    assert_eq!(run(&args, "").0, 0);
    let report: serde_json::Value =
        serde_json::from_slice(&std::fs::read(output.join("migration-report.json")).unwrap())
            .unwrap();
    for (at, (_, status)) in cases.iter().enumerate() {
        assert_eq!(
            report["files"][at]["links"][0]["status"], *status,
            "case {at}"
        );
    }
}

/// carve#8840: raw HTML nested far past the depth limit.
#[test]
fn directory_import_checks_raw_html_past_the_depth_limit() {
    let root = std::env::temp_dir().join(format!(
        "carve-import-directory-deep-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let (source, output) = (root.join("source"), root.join("output"));
    std::fs::create_dir_all(&source).unwrap();
    let deep = "<div>".repeat(100_000);
    std::fs::write(
        source.join("image.md"),
        format!("{deep}<img src=\"g.png\">\n"),
    )
    .unwrap();
    let mixed = format!(
        "[a](#deep) [b](#hidden)\n\n{deep}<p id=\"deep\"><script>\"<img src='no.png'>\"</script>\
         <template><i id=\"hidden\"></i></template><svg><title/><use xlink:href=\"u.svg\"/></svg>\
         <a href=\"image.md\">x</a>\n"
    );
    std::fs::write(source.join("mixed.md"), mixed).unwrap();
    let args = [
        "import",
        "--from",
        "gfm",
        "--directory",
        source.to_str().unwrap(),
        "--output",
        output.to_str().unwrap(),
    ];
    assert_eq!(run(&args, "").0, 0);
    let report: serde_json::Value =
        serde_json::from_slice(&std::fs::read(output.join("migration-report.json")).unwrap())
            .unwrap();
    assert_eq!(
        report["files"][0]["links"],
        serde_json::json!([
            {"target": "g.png", "status": "unresolved", "reason": "target missing from output"},
        ])
    );
    assert_eq!(
        report["files"][1]["links"],
        serde_json::json!([
            {"target": "#deep", "status": "valid"},
            {"target": "#hidden", "status": "unresolved", "reason": "fragment missing from target"},
            {"target": "image.md", "status": "unresolved", "reason": "raw HTML link needs manual rewrite"},
            {"target": "u.svg", "status": "unresolved", "reason": "target missing from output"},
        ])
    );
}

#[test]
fn directory_import_checks_urls_in_raw_html() {
    let root = std::env::temp_dir().join(format!(
        "carve-import-directory-raw-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let (source, output) = (root.join("source"), root.join("output"));
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(source.join("chart.png"), b"png").unwrap();
    std::fs::write(
        source.join("other.md"),
        "# Other\n\n<table><tr><td id=\"cell\">x</td></tr></table>\n",
    )
    .unwrap();
    std::fs::write(
        source.join("block.md"),
        "<img src=\"gone.png\">\n\n<div><img src=\" chart.png \" srcset=\"data:x 1x\"></div>\n",
    )
    .unwrap();
    std::fs::write(
        source.join("inline.md"),
        "A <a href=\"other.md\">page</a>, <a href=\"other.md#nope\">part</a>, \
         <img src=\"chart.png\">, <img src=\"chart.png/\">, \
         <a href=\"other.markdown\">name</a> and [cell](other.md#cell).\n",
    )
    .unwrap();
    let args = [
        "import",
        "--from",
        "gfm",
        "--directory",
        source.to_str().unwrap(),
        "--output",
        output.to_str().unwrap(),
    ];
    assert_eq!(run(&args, "").0, 0);
    let report: serde_json::Value =
        serde_json::from_slice(&std::fs::read(output.join("migration-report.json")).unwrap())
            .unwrap();
    assert_eq!(
        report["files"][0]["links"],
        serde_json::json!([
            {"target": "gone.png", "status": "unresolved", "reason": "target missing from output"},
            {"target": "chart.png", "status": "valid"},
            {"target": "data:x 1x", "status": "unresolved", "reason": "raw HTML srcset needs manual review"},
        ])
    );
    assert_eq!(
        report["files"][1]["links"],
        serde_json::json!([
            {"target": "other.md", "status": "unresolved", "reason": "raw HTML link needs manual rewrite"},
            {"target": "other.md#nope", "status": "unresolved", "reason": "fragment missing from target"},
            {"target": "chart.png", "status": "valid"},
            {"target": "chart.png/", "status": "unresolved", "reason": "target missing from output"},
            {"target": "other.markdown", "status": "unresolved", "reason": "target missing from output"},
            {"target": "other.md#cell", "status": "rewritten"},
        ])
    );
    assert_eq!(
        report["review"],
        serde_json::json!(["block.md", "inline.md"])
    );
}

#[test]
fn directory_import_matches_no_numbered_heading_id_by_case() {
    let root = std::env::temp_dir().join(format!(
        "carve-import-directory-numbered-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let source = root.join("source");
    let output = root.join("output");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(
        source.join("a.md"),
        "# Intro\n\n# Intro\n\n# Intro\n\n# Part 2\n\n<h1 id=\"Raw\">Raw</h1>\n",
    )
    .unwrap();
    std::fs::write(
        source.join("b.md"),
        "[third](a.md#intro-2) [exact](a.md#Intro-2) [first](a.md#intro) [part](a.md#part-2) [raw](a.md#raw)\n",
    )
    .unwrap();
    let args = [
        "import",
        "--from",
        "gfm",
        "--directory",
        source.to_str().unwrap(),
        "--output",
        output.to_str().unwrap(),
    ];
    assert_eq!(run(&args, "").0, 0);
    assert_eq!(
        std::fs::read_to_string(output.join("b.crv")).unwrap(),
        "[third](a.md#intro-2) [exact](a.crv#Intro-2) [first](a.crv#Intro) [part](a.crv#Part-2) [raw](a.md#raw)\n"
    );
    let report: serde_json::Value =
        serde_json::from_slice(&std::fs::read(output.join("migration-report.json")).unwrap())
            .unwrap();
    assert_eq!(
        report["files"][1]["links"][0],
        serde_json::json!({
            "target": "a.md#intro-2",
            "status": "unresolved",
            "reason": "fragment missing from target"
        })
    );
    assert_eq!(report["review"], serde_json::json!(["b.md"]));
}

#[test]
fn directory_import_reports_invalid_utf8_as_loss() {
    let root = std::env::temp_dir().join(format!(
        "carve-import-invalid-utf8-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let source = root.join("source");
    let target = root.join("target");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(source.join("a.md"), b"a\xffb\n").unwrap();
    let (status, _, _) = run(
        &[
            "import",
            "--from",
            "gfm",
            "--directory",
            source.to_str().unwrap(),
            "--output",
            target.to_str().unwrap(),
            "--strict-losses",
        ],
        "",
    );
    assert_eq!(status, 1);
    let report: serde_json::Value =
        serde_json::from_slice(&std::fs::read(target.join("migration-report.json")).unwrap())
            .unwrap();
    assert_eq!(report["review"], serde_json::json!(["a.md"]));
    assert!(
        report["files"][0]["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["code"] == "invalid-utf8-replaced" && row["severity"] == "warning")
    );
}

#[test]
fn directory_import_helper_returns_authored_destination_spelling() {
    let (imported, destinations) =
        carve::try_migrate_markdown_for_directory_with_destinations("[x](a\\(b\\).md)\n").unwrap();
    assert!(imported.source.contains("a(b).md"));
    assert_eq!(
        destinations.get("a(b).md").map(String::as_str),
        Some("a\\(b\\).md")
    );
    let (_, referenced) = carve::try_migrate_markdown_for_directory_with_destinations(
        "[x][ref]\n\n[ref]: a\\(b\\).md\n",
    )
    .unwrap();
    assert_eq!(
        referenced.get("a(b).md").map(String::as_str),
        Some("a\\(b\\).md")
    );
    let (_, fenced) = carve::try_migrate_markdown_for_directory_with_destinations(
        "```text\n[x](a\\(b\\).md)\n```\n\n[x](a(b).md)\n",
    )
    .unwrap();
    assert_eq!(fenced.get("a(b).md").map(String::as_str), Some("a(b).md"));
    let (_, entity) =
        carve::try_migrate_markdown_for_directory_with_destinations("[x](a&amp;b.md)\n").unwrap();
    assert_eq!(entity.get("a&b.md").map(String::as_str), Some("a&amp;b.md"));
    let (_, multiline) =
        carve::try_migrate_markdown_for_directory_with_destinations("[x](\n a\\(b\\).md\n)\n")
            .unwrap();
    assert_eq!(
        multiline.get("a(b).md").map(String::as_str),
        Some("a\\(b\\).md")
    );
}

#[test]
fn ast_and_reports_are_json_values() {
    let (status, stdout, stderr) = run(&["ast", "--no-positions", "--no-includes", "-"], "a\n");
    assert_eq!(status, 0);
    assert_eq!(stderr, "");
    let tree: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(tree["astVersion"], "3.0");
    assert_eq!(tree["children"][0]["children"][0]["value"], "a");
    assert!(tree["children"][0].get("pos").is_none());

    let (status, stdout, stderr) = run(&["ast", "--envelope", "--no-positions", "-"], "a\n");
    assert_eq!((status, stderr.as_str()), (0, ""));
    let envelope: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert!(envelope["document"]["children"][0].get("pos").is_none());

    let (status, stdout, stderr) = run(&["diagnostics", "--json", "--no-includes", "-"], "a\n");
    assert_eq!(status, 0);
    assert_eq!(stderr, "");
    let report: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(report["files"][0]["file"], "<stdin>");
    assert_eq!(report["files"][0]["diagnostics"], serde_json::json!([]));
}

#[test]
fn render_from_ast_exports_the_supplied_tree() {
    let (status, tree, stderr) = run(&["ast", "--no-positions", "-"], "a\n");
    assert_eq!((status, stderr.as_str()), (0, ""));
    let (status, output, stderr) = run(&["render", "--from-ast", "--to", "plain", "-"], &tree);
    assert_eq!((status, output, stderr), (0, "a\n".into(), String::new()));
}

#[test]
fn batch_flag_on_another_command_is_a_usage_error() {
    // carve-rs#5634: the differential `--batch` mode is gone on every command.
    for args in [
        &["fmt", "--batch", "-"][..],
        &["--batch", "/nonexistent/in", "/nonexistent/out"][..],
        &["render", "--batch", "/nonexistent/in", "/nonexistent/out"][..],
    ] {
        let (status, stdout, stderr) = run(args, "a\n");
        assert_eq!((status, stdout), (2, String::new()), "{args:?}");
        assert!(stderr.starts_with("carve[usage]:"), "{args:?}");
    }
}

/// C2-T-027: an export loss code is a value of `--allow-loss` only for an export
/// (carve#7732); `import` and an HTML render refuse it as carve-js does.
#[test]
fn an_export_loss_code_allows_a_loss_only_for_an_export() {
    let code = "markdown-container-flattened";
    for args in [
        ["import", "--from", "html", "--allow-loss", code].as_slice(),
        ["render", "--allow-loss", code].as_slice(),
    ] {
        let (status, _, stderr) = run(args, "<p>a</p>\n");
        assert_eq!(status, 2, "{args:?}");
        assert!(
            stderr.contains("is no code of the render-loss channel"),
            "{stderr}"
        );
    }
    let (status, stdout, _) = run(
        &["render", "--to", "markdown", "--allow-loss", code],
        "::: note\nx\n:::\n",
    );
    assert_eq!((status, stdout.as_str()), (0, "x\n"));
}
