//! C2-H-219, C2-H-096: a diff fragment resolves against its whole tree (carve-rs#5725).
use carve::api::{self, Options};
use carve::options::Profile;
use serde_json::Value;

const CASES: &str = include_str!("../fixtures/render_diff/diff-render-5725.json");

fn diff(before: &str, after: &str, opts: &Options) -> String {
    let old = api::parse(before, opts).unwrap();
    let next = api::parse(after, opts).unwrap();
    api::render_diff(&old, &next, opts).unwrap()
}

#[test]
fn dr_014_matches_the_spec_case() {
    let file: Value = serde_json::from_str(CASES).unwrap();
    for case in file["cases"].as_array().unwrap() {
        let html = diff(
            case["before"].as_str().unwrap(),
            case["after"].as_str().unwrap(),
            &Options::default(),
        );
        assert_eq!(
            html,
            case["expected"]["html"].as_str().unwrap(),
            "{}",
            case["id"]
        );
    }
}

/// Sibling shapes, expected output from carve-js.
const SIBLINGS: &[(&str, &str, &str, &str)] = &[
    (
        "a_changed_heading_reads_a_target_after_it",
        r#"# See </#e1> old

{#e1}
$$`x`
^ Equation #: M
"#,
        r#"# See </#e1> new

{#e1}
$$`x`
^ Equation #: M
"#,
        r##"<section id="See-new">
  <h1>See <a href="#e1">Equation 1</a> <del class="carve-diff">old</del><ins class="carve-diff">new</ins></h1>
  <figure id="e1">
    <p><span class="math display" role="math">\[x\]</span></p>
    <figcaption>Equation 1: M</figcaption>
  </figure>
</section>"##,
    ),
    (
        "an_inserted_equation_keeps_its_document_number",
        r#"{#e1}
$$`x`
^ Equation #: A

P
"#,
        r#"{#e1}
$$`x`
^ Equation #: A

{#e2}
$$`y`
^ Equation #: B

P
"#,
        r#"<figure id="e1">
  <p><span class="math display" role="math">\[x\]</span></p>
  <figcaption>Equation 1: A</figcaption>
</figure>
<ins class="carve-diff">
  <figure id="e2">
    <p><span class="math display" role="math">\[y\]</span></p>
    <figcaption>Equation 2: B</figcaption>
  </figure>
</ins>
<p>P</p>"#,
    ),
    (
        "a_reference_link_names_a_heading_outside_the_block",
        r#"# Intro

See [Intro][] old.
"#,
        r#"# Intro

See [Intro][] new.
"#,
        r##"<section id="Intro">
  <h1>Intro</h1>
  <p>See <a href="#Intro">Intro</a> <del class="carve-diff">old</del><ins class="carve-diff">new</ins>.</p>
</section>"##,
    ),
    (
        "a_cross_reference_names_a_heading_outside_the_block",
        r#"# Intro

See </#Intro> old.
"#,
        r#"# Intro

See </#Intro> new.
"#,
        r##"<section id="Intro">
  <h1>Intro</h1>
  <p>See <a href="#Intro">Intro</a> <del class="carve-diff">old</del><ins class="carve-diff">new</ins>.</p>
</section>"##,
    ),
    (
        "a_deleted_block_reads_the_old_tree_targets",
        r#"# Intro

See </#Intro>.
"#,
        r#"# Intro
"#,
        r##"<section id="Intro">
  <h1>Intro</h1>
  <del class="carve-diff">
    <p>See <a href="#Intro">Intro</a>.</p>
  </del>
</section>"##,
    ),
    (
        "a_changed_cell_reads_a_target_outside_the_table",
        r#"{#e1}
$$`x`
^ Equation #: M

|= A |
| </#e1> a |
"#,
        r#"{#e1}
$$`x`
^ Equation #: M

|= A |
| </#e1> b |
"#,
        r##"<figure id="e1">
  <p><span class="math display" role="math">\[x\]</span></p>
  <figcaption>Equation 1: M</figcaption>
</figure>
<table>
  <thead>
    <tr><th scope="col">A</th></tr>
  </thead>
  <tbody>
    <tr><td><a href="#e1">Equation 1</a> <del class="carve-diff">a</del><ins class="carve-diff">b</ins></td></tr>
  </tbody>
</table>"##,
    ),
];

#[test]
fn sibling_shapes_match_carve_js() {
    for (name, before, after, expected) in SIBLINGS {
        assert_eq!(
            diff(before, after, &Options::default()),
            *expected,
            "{name}"
        );
    }
}

#[test]
fn a_degraded_profile_reads_the_authored_targets() {
    let mut opts = Options::default();
    opts.profile = Profile::Comment;
    assert_eq!(
        diff(
            r#"> q

- See </#t> old
"#,
            r#"{#t}
$$`x`
^ Equation #: Mass

- See </#t> new
"#,
            &opts,
        ),
        r#"<del class="carve-diff">
  <blockquote><p>q</p></blockquote>
</del>
<ins class="carve-diff">
  <p>x</p>
</ins>
<ins class="carve-diff">
  <p>Equation 1: Mass</p>
</ins>
<ul>
  <li>See <del class="carve-diff">&lt;/#t&gt;</del><ins class="carve-diff">Equation 1</ins> <del class="carve-diff">old</del><ins class="carve-diff">new</ins></li>
</ul>"#
    );
}
