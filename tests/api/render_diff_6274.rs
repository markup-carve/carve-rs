use carve::api::{self, ParseOptions, RenderOptions};

#[test]
fn staged_diff_render_cases() {
    let rows = [
        (
            "DR-001",
            "",
            "New.\n",
            "<ins class=\"carve-diff\">\n  <p>New.</p>\n</ins>",
        ),
        (
            "DR-002",
            "Old.\n",
            "",
            "<del class=\"carve-diff\">\n  <p>Old.</p>\n</del>",
        ),
        (
            "DR-003",
            "A.\n\nB.\n",
            "B.\n\nA.\n",
            "<ins class=\"carve-diff\">\n  <p>B.</p>\n</ins>\n<p>A.</p>\n<del class=\"carve-diff\">\n  <p>B.</p>\n</del>",
        ),
        (
            "DR-004",
            "The old word.\n",
            "The new word.\n",
            "<p>The <del class=\"carve-diff\">old</del><ins class=\"carve-diff\">new</ins> word.</p>",
        ),
        (
            "DR-005",
            "|= Name |= Value |\n| key | old |\n",
            "|= Name |= Value |\n| key | new |\n",
            "<table>\n  <thead>\n    <tr><th scope=\"col\">Name</th><th scope=\"col\">Value</th></tr>\n  </thead>\n  <tbody>\n    <tr><td>key</td><td><del class=\"carve-diff\">old</del><ins class=\"carve-diff\">new</ins></td></tr>\n  </tbody>\n</table>",
        ),
        ("DR-006", "Same.\n", "Same.\n", "<p>Same.</p>"),
        (
            "DR-007",
            "{#same .old}\nOld.\n",
            "{#same}\nNew.\n",
            "<del class=\"carve-diff\">\n  <p class=\"old\">Old.</p>\n</del>\n<ins class=\"carve-diff\">\n  <p id=\"same\">New.</p>\n</ins>",
        ),
        (
            "DR-008",
            "Old.\n\nStable.\n",
            "Stable.\n\nNew.\n",
            "<del class=\"carve-diff\">\n  <p>Old.</p>\n</del>\n<p>Stable.</p>\n<ins class=\"carve-diff\">\n  <p>New.</p>\n</ins>",
        ),
        (
            "DR-009",
            "Smile 😀.\n",
            "Smile 😃.\n",
            "<p>Smile <del class=\"carve-diff\">😀</del><ins class=\"carve-diff\">😃</ins>.</p>",
        ),
        (
            "DR-010",
            "Old.\n",
            "New.\n\nOther.\n",
            "<p><del class=\"carve-diff\">Old</del><ins class=\"carve-diff\">New</ins>.</p>\n<ins class=\"carve-diff\">\n  <p>Other.</p>\n</ins>",
        ),
        (
            "DR-011",
            "```\nold\n```\n",
            "```\nnew\n```\n",
            "<del class=\"carve-diff\">\n  <pre><code>old\n</code></pre>\n</del>\n<ins class=\"carve-diff\">\n  <pre><code>new\n</code></pre>\n</ins>",
        ),
        (
            "DR-012",
            "Use `old`.\n",
            "Use `new`.\n",
            "<p>Use <del class=\"carve-diff\"><code>old</code></del><ins class=\"carve-diff\"><code>new</code></ins>.</p>",
        ),
    ];
    let opts = RenderOptions::default();
    for (id, before, after, expected) in rows {
        let old = api::parse(before, &opts.parse_options()).unwrap();
        let next = api::parse(after, &opts.parse_options()).unwrap();
        let actual = api::render_diff(&old, &next, &opts).unwrap();
        assert_eq!(actual, expected, "{id}");
    }
}

#[test]
fn generated_diff_render_comparison() {
    let Ok(path) = std::env::var("CARVE_DIFF_VARIANTS") else {
        return;
    };
    let text = std::fs::read_to_string(path).unwrap();
    let rows: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap();
    let mut failures = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let old = api::parse(row["old"].as_str().unwrap(), &ParseOptions::default()).unwrap();
        let next = api::parse(row["next"].as_str().unwrap(), &ParseOptions::default()).unwrap();
        let mut opts = RenderOptions::default();
        if let Some(value) = row
            .pointer("/options/sections")
            .and_then(serde_json::Value::as_bool)
        {
            opts.sections = value;
        }
        if let Some(value) = row
            .pointer("/options/rawHtml")
            .and_then(serde_json::Value::as_bool)
        {
            opts.raw_html = value;
        }
        if let Some(value) = row
            .pointer("/options/roundtrip")
            .and_then(serde_json::Value::as_bool)
        {
            opts.roundtrip = value;
        }
        if let Some(value) = row
            .pointer("/options/sourceLines")
            .and_then(serde_json::Value::as_bool)
        {
            opts.source_lines = value;
        }
        if let Some(value) = row
            .pointer("/options/smartTypography")
            .and_then(serde_json::Value::as_bool)
        {
            opts.smart_typography = value;
        }
        if let Some(name) = row
            .pointer("/options/profile")
            .and_then(serde_json::Value::as_str)
        {
            opts.profile = name.parse::<carve::options::Profile>().ok().unwrap();
        }
        let Some(expected) = row["expected"].as_str() else {
            continue;
        };
        let actual = api::render_diff(&old, &next, &opts).unwrap();
        if actual != expected {
            failures.push(format!(
                "{index}: {:?} -> {:?} {} => {:?}, expected {:?}",
                row["old"], row["next"], row["options"], actual, row["expected"]
            ));
        }
    }
    if let Ok(out) = std::env::var("CARVE_DIFF_FAILURES") {
        std::fs::write(out, failures.join("\n")).unwrap();
    }
    assert!(
        failures.is_empty(),
        "{} of {} diverged:\n{}",
        failures.len(),
        rows.len(),
        failures.into_iter().take(20).collect::<Vec<_>>().join("\n")
    );
}

#[test]
fn live_footnote_targets_follow_the_after_tree() {
    let before = "First[^a].\n\nSecond[^b].\n\n[^a]: A.\n[^b]: B.\n";
    let after = "First changed[^a].\n\nSecond[^b].\n\n[^a]: A.\n[^b]: B.\n";
    let opts = RenderOptions::default();
    let html = api::render_diff(
        &api::parse(before, &opts.parse_options()).unwrap(),
        &api::parse(after, &opts.parse_options()).unwrap(),
        &opts,
    )
    .unwrap();
    assert!(
        html.contains("id=\"fnref2\" href=\"#fn2\" role=\"doc-noteref\"><sup>2</sup>"),
        "{html}"
    );
}

#[test]
fn ordered_items_keep_their_after_ordinals() {
    let opts = RenderOptions::default();
    let before = api::parse("1. One\n2. Two\n3. Three\n", &opts.parse_options()).unwrap();
    let after = api::parse("1. One\n2. Three\n", &opts.parse_options()).unwrap();
    let html = api::render_diff(&before, &after, &opts).unwrap();
    assert!(html.contains("<li value=\"2\">Three</li>"), "{html}");
}

#[test]
fn deleted_code_renderer_output_is_escaped() {
    let mut opts = RenderOptions::default();
    opts.code_block_renderer = Some(carve::options::CodeBlockRenderer::new(|_| {
        Some("<img src=x onerror=alert(1)>".into())
    }));
    let before = api::parse("```\nold\n```\n", &ParseOptions::default()).unwrap();
    let after = api::parse("", &ParseOptions::default()).unwrap();
    let html = api::render_diff(&before, &after, &opts).unwrap();
    assert!(
        html.contains("&lt;img src=x onerror=alert(1)&gt;"),
        "{html}"
    );
    assert!(!html.contains("<img"), "{html}");
}
