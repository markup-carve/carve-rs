use carve::api::{self, Options};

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
    let opts = Options::default();
    for (id, before, after, expected) in rows {
        let old = api::parse(before, &opts).unwrap();
        let next = api::parse(after, &opts).unwrap();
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
    let opts = Options::default();
    let mut failures = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let old = api::parse(row["old"].as_str().unwrap(), &opts).unwrap();
        let next = api::parse(row["next"].as_str().unwrap(), &opts).unwrap();
        let actual = api::render_diff(&old, &next, &opts).unwrap();
        if actual != row["expected"].as_str().unwrap() {
            failures.push(format!(
                "{index}: {:?} => {:?}, expected {:?}",
                row["old"], actual, row["expected"]
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} diverged:\n{}",
        failures.len(),
        rows.len(),
        failures.into_iter().take(20).collect::<Vec<_>>().join("\n")
    );
}
