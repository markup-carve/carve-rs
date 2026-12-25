//! Include clauses that neither the corpus nor the reference vectors hold.
use carve::include::{Cause, Includes, Request};
use carve::options::{Profile, RenderOptions};
use serde_json::Value;
use std::sync::Arc;

fn with(files: &[(&'static str, &'static str)]) -> RenderOptions {
    let files: Vec<(&'static str, &'static str)> = files.to_vec();
    let resolver = Arc::new(move |r: &Request<'_>| {
        (files
            .iter()
            .find(|(n, _)| *n == r.path)
            .map(|(n, t)| (t.as_bytes().to_vec(), (*n).to_string()))
            .ok_or(Cause::NotFound))
        .map(|(text, id)| carve::api::IncludeAnswer::new(text, id))
    });
    {
        let mut value = RenderOptions::default();
        value.includes = Some(Includes::new(resolver));
        value
    }
}

fn tree(input: &str, opts: &RenderOptions) -> Value {
    serde_json::from_str(&carve::tree_json(input, opts)).unwrap()
}

#[test]
fn c2_n_020_a_line_selection_is_a_document_positioned_in_its_file() {
    let opts = with(&[("a.crv", "x\n---\na: 1\n---\nbody\n")]);
    let t = tree("{{ a.crv @lines:2-5 }}", &opts);
    let kids = &t["children"][0]["children"];
    assert_eq!(kids[0]["type"], "paragraph");
    assert_eq!(kids[0]["pos"]["startLine"], 2);
    assert_eq!(kids[0]["children"][0]["pos"]["startOffset"], 2);
    assert_eq!(kids[0]["pos"]["file"], "a.crv");
}

#[test]
fn c2_n_003_no_resolver_reports_each_include() {
    let out =
        carve::render_with_diagnostics("{{ a.crv }}\n\n- {{ b.crv }}", &RenderOptions::default());
    let codes = out.codes();
    assert_eq!(
        codes.iter().filter(|c| *c == "include-no-resolver").count(),
        2
    );
    assert_eq!(
        codes.iter().filter(|c| *c == "include-unresolved").count(),
        2
    );
}

#[test]
fn c2_n_062_a_file_read_keeps_file_on_a_later_failure() {
    let opts = with(&[("a.crv", "Text.\n")]);
    let t = tree("{{ a.crv #missing }}\n\n{{ b.crv }}", &opts);
    assert_eq!(t["children"][0]["file"], "a.crv");
    assert!(t["children"][0].get("children").is_none());
    assert!(t["children"][1].get("file").is_none());
}

#[test]
fn c2_n_047_cols_names_reorder_the_columns() {
    let opts = with(&[("t.csv", "a,b,c\n1,2,3\n")]);
    let html = carve::render("{table}\n{{ t.csv @cols:\"c,a\" @code:csv }}", &opts);
    assert!(
        html.contains("<th scope=\"col\">c</th><th scope=\"col\">a</th>"),
        "{html}"
    );
    assert!(html.contains("<td>3</td><td>1</td>"), "{html}");
    let out = carve::render_with_diagnostics("{table}\n{{ t.csv @cols:\"a,a\" @code:csv }}", &opts);
    assert!(out.codes().iter().any(|c| c == "include-cols-duplicate"));
}

#[test]
fn c2_n_047_a_short_record_keeps_a_selected_value_under_its_own_head() {
    // carve#7169, ported from carve-js test/include-clauses.test.ts.
    let opts = with(&[("data.csv", "A,B,C\na,b\nx\n,,z\n")]);
    let html = |cols: &str| {
        carve::render(
            &format!("{{table}}\n{{{{ data.csv @code:csv @cols:\"{cols}\" }}}}"),
            &opts,
        )
    };
    let table = |head: &[&str], rows: &[&[&str]]| {
        let mut lines = vec!["<table>".to_string(), "  <thead>".into()];
        let heads = head.join("</th><th scope=\"col\">");
        let heads = format!("<th scope=\"col\">{heads}</th>");
        lines.push(format!("    <tr>{heads}</tr>"));
        lines.extend(["  </thead>".to_string(), "  <tbody>".into()]);
        for row in rows {
            let cells = format!("<td>{}</td>", row.join("</td><td>"));
            lines.push(format!("    <tr>{cells}</tr>"));
        }
        lines.extend(["  </tbody>".to_string(), "</table>".into()]);
        lines.join("\n")
    };
    assert_eq!(
        html("C,A"),
        table(&["C", "A"], &[&["", "a"], &["", "x"], &["z", ""]])
    );
    assert_eq!(
        html("A,C"),
        table(&["A", "C"], &[&["a"], &["x"], &["", "z"]])
    );
    assert_eq!(
        html("C,B,A"),
        table(
            &["C", "B", "A"],
            &[&["", "b", "a"], &["", "", "x"], &["z", "", ""]]
        )
    );
}

#[test]
fn c2_n_055_a_note_is_reached_in_its_own_file_first() {
    let opts = with(&[("a.crv", "In [^n].\n\n[^n]: Inner.\n")]);
    let html = carve::render("Out [^n].\n\n{{ a.crv }}\n\n[^n]: Outer.", &opts);
    assert!(html.contains("<li id=\"fn1\">\n      <p>Outer."), "{html}");
    assert!(html.contains("<li id=\"fn2\">\n      <p>Inner."), "{html}");
}

#[test]
fn c2_n_077_a_profile_without_include_writes_the_directive() {
    let mut opts = with(&[("a.crv", "Text.\n")]);
    opts.profile = Profile::Comment;
    let out = carve::render_with_diagnostics("{{ a.crv }}", &opts);
    assert_eq!(out.html, "<p>{{ a.crv }}</p>");
    assert!(
        out.codes()
            .iter()
            .any(|c| c == "profile-construct-degraded")
    );
}

#[test]
fn c2_n_079_the_loss_names_the_path_and_the_place_of_each_include() {
    let mut opts = with(&[("a.crv", "A\n"), ("b.crv", "{{ a.crv }}\n")]);
    opts.roundtrip = true;
    let out = carve::render_with_diagnostics("x\n\n{{ a.crv }}\n\n> {{ b.crv }}\n", &opts);
    let found: Vec<_> = out
        .diagnostics
        .iter()
        .map(|d| (d.pos.map(|p| (p.start_line, p.start_column)), &*d.message))
        .collect();
    let message = |path: &str| {
        format!(
            "Include \"{path}\" was expanded, so the roundtrip HTML holds the included content and not the directive."
        )
    };
    assert_eq!(
        found,
        [
            (Some((3, 1)), &*message("a.crv")),
            (Some((5, 3)), &*message("b.crv")),
        ]
    );
}

#[test]
fn c2_n_079_only_the_definitions_of_the_document_get_a_template() {
    let mut opts = with(&[("a.crv", "*[AB]: inner\n\nAB\n")]);
    opts.roundtrip = true;
    assert_eq!(
        carve::render("{{ a.crv }}\n", &opts),
        "<p><abbr title=\"inner\">AB</abbr></p>"
    );
    // The run of the document ends where the included file starts.
    assert_eq!(
        carve::render("*[CD]: own\n\n{{ a.crv }}\n\n*[EF]: last\n", &opts),
        "<template data-carve-abbreviations>*[CD]: own</template>\n\
         <p><abbr title=\"inner\">AB</abbr></p>\n\
         <template data-carve-abbreviations>*[EF]: last</template>"
    );
}

#[test]
fn c2_n_078_c2_n_079_losses_of_expanded_and_unexpanded_includes() {
    let mut opts = with(&[("a.crv", "{{ b.crv }}\n")]);
    opts.roundtrip = true;
    let out = carve::render_with_diagnostics("{{ a.crv }}", &opts);
    let codes = out.codes();
    assert_eq!(
        codes
            .iter()
            .filter(|c| *c == "include-expanded-roundtrip")
            .count(),
        1
    );
    opts.roundtrip = false;
    opts.strict_losses = true;
    assert!(carve::try_render("{{ a.crv }}", &opts).is_err());
    let ok = with(&[("a.crv", "A.\n")]);
    let strict = {
        let mut value = ok;
        value.strict_losses = true;
        value
    };
    assert_eq!(
        carve::try_render("{{ a.crv }}", &strict).as_deref(),
        Ok("<p>A.</p>")
    );
}

#[test]
fn c2_n_006_expansion_lists_its_stage() {
    let t = tree("a", &with(&[]));
    assert_eq!(t["stages"][0], "includeExpansion");
    let t = tree("a", &RenderOptions::default());
    assert_eq!(t["stages"][0], "referenceResolution");
}
