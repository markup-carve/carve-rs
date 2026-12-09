use carve::api::{self, Options};
use carve::options::Profile;

fn diff(before: &str, after: &str, opts: &Options) -> String {
    let old = api::parse(before, opts).unwrap();
    let next = api::parse(after, opts).unwrap();
    api::render_diff(&old, &next, opts).unwrap()
}

#[test]
fn snippet_uses_are_expanded_before_the_trees_are_compared() {
    let html = diff(
        "{$a}: x\n\n{{ $a }}\n",
        "{$a}: y\n\n{{ $a }}\n",
        &Options::default(),
    );
    assert_eq!(
        html,
        "<p><del class=\"carve-diff\">x</del><ins class=\"carve-diff\">y</ins></p>"
    );
}

#[test]
fn dr_013_degraded_note_references_write_no_endnotes() {
    let mut opts = Options::default();
    opts.profile = Profile::Comment;
    let html = diff(
        "{$a}: x\n\n{{ $a }}\n",
        "{$s}: [^n]\n\n{{ $s }} and {{ $s }}.\n\n[^n]: Note\n",
        &opts,
    );
    assert_eq!(
        html,
        "<p><ins class=\"carve-diff\">[^n]</ins><del class=\"carve-diff\">x</del><ins class=\"carve-diff\"> and </ins><ins class=\"carve-diff\">[^n]</ins><ins class=\"carve-diff\">.</ins></p>"
    );
}

/// Generated variants with carve-js outputs: `CARVE_SNIPPET_DIFF_VARIANTS=<rows.json>`.
#[test]
fn generated_snippet_diff_comparison() {
    let Ok(path) = std::env::var("CARVE_SNIPPET_DIFF_VARIANTS") else {
        return;
    };
    let text = std::fs::read_to_string(&path).unwrap();
    let rows: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap();
    let mut failures = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let old = api::parse(row["old"].as_str().unwrap(), &Options::default()).unwrap();
        let next = api::parse(row["next"].as_str().unwrap(), &Options::default()).unwrap();
        let mut opts = Options::default();
        opts.profile = match row.pointer("/options/profile").and_then(|v| v.as_str()) {
            Some("comment") => Profile::Comment,
            Some("minimal") => Profile::Minimal,
            Some("article") => Profile::Article,
            _ => Profile::Full,
        };
        let flag = |key: &str| {
            row.pointer(&format!("/options/{key}"))
                .and_then(serde_json::Value::as_bool)
        };
        opts.sections = flag("sections").unwrap_or(opts.sections);
        opts.roundtrip = flag("roundtrip").unwrap_or(opts.roundtrip);
        let actual = api::render_diff(&old, &next, &opts).unwrap_or_else(|e| format!("ERROR: {e}"));
        if actual != row["expected"].as_str().unwrap() {
            failures.push(serde_json::json!({"index": index, "row": row, "actual": actual}));
        }
    }
    if let Ok(out) = std::env::var("CARVE_SNIPPET_DIFF_OUT") {
        std::fs::write(out, serde_json::to_string(&failures).unwrap()).unwrap();
    }
    assert!(
        failures.is_empty(),
        "{} of {} diverged",
        failures.len(),
        rows.len()
    );
}
