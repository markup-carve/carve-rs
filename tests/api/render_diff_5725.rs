//! C2-H-219, C2-H-096: a diff fragment resolves against its whole tree (carve-rs#5725).
use carve::api::{self, ParseOptions, RenderOptions};
use carve::options::Profile;
use serde_json::Value;

const CASES: &str = include_str!("../fixtures/render_diff/diff-render-5725.json");

fn diff(before: &str, after: &str, opts: &RenderOptions) -> String {
    let old = api::parse(before, &opts.parse_options()).unwrap();
    let next = api::parse(after, &opts.parse_options()).unwrap();
    api::render_diff(&old, &next, opts).unwrap()
}

#[test]
fn dr_014_matches_the_spec_case() {
    let file: Value = serde_json::from_str(CASES).unwrap();
    for case in file["cases"].as_array().unwrap() {
        let html = diff(
            case["before"].as_str().unwrap(),
            case["after"].as_str().unwrap(),
            &RenderOptions::default(),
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
        r"# See </#e1> old

{#e1}
$$`x`
^ Equation #: M
",
        r"# See </#e1> new

{#e1}
$$`x`
^ Equation #: M
",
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
        r"{#e1}
$$`x`
^ Equation #: A

P
",
        r"{#e1}
$$`x`
^ Equation #: A

{#e2}
$$`y`
^ Equation #: B

P
",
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
        r"# Intro

See [Intro][] old.
",
        r"# Intro

See [Intro][] new.
",
        r##"<section id="Intro">
  <h1>Intro</h1>
  <p>See <a href="#Intro">Intro</a> <del class="carve-diff">old</del><ins class="carve-diff">new</ins>.</p>
</section>"##,
    ),
    (
        "a_cross_reference_names_a_heading_outside_the_block",
        r"# Intro

See </#Intro> old.
",
        r"# Intro

See </#Intro> new.
",
        r##"<section id="Intro">
  <h1>Intro</h1>
  <p>See <a href="#Intro">Intro</a> <del class="carve-diff">old</del><ins class="carve-diff">new</ins>.</p>
</section>"##,
    ),
    (
        "a_deleted_block_reads_the_old_tree_targets",
        r"# Intro

See </#Intro>.
",
        r"# Intro
",
        r##"<section id="Intro">
  <h1>Intro</h1>
  <del class="carve-diff">
    <p>See <a href="#Intro">Intro</a>.</p>
  </del>
</section>"##,
    ),
    (
        "a_changed_cell_reads_a_target_outside_the_table",
        r"{#e1}
$$`x`
^ Equation #: M

|= A |
| </#e1> a |
",
        r"{#e1}
$$`x`
^ Equation #: M

|= A |
| </#e1> b |
",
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
            diff(before, after, &RenderOptions::default()),
            *expected,
            "{name}"
        );
    }
}

#[test]
fn a_degraded_profile_reads_the_authored_targets() {
    let mut opts = RenderOptions::default();
    opts.profile = Profile::Comment;
    assert_eq!(
        diff(
            r"> q

- See </#t> old
",
            r"{#t}
$$`x`
^ Equation #: Mass

- See </#t> new
",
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

fn without_positions(value: &mut Value) {
    match value {
        Value::Object(map) => {
            map.remove("pos");
            map.values_mut().for_each(without_positions);
        }
        Value::Array(items) => items.iter_mut().for_each(without_positions),
        _ => {}
    }
}

fn positionless(src: &str) -> api::Tree {
    let mut value: Value = serde_json::from_str(&api::encode_tree(
        &api::parse(src, &ParseOptions::default()).unwrap(),
    ))
    .unwrap();
    without_positions(&mut value);
    api::decode_tree(&value.to_string(), &api::TreeReadOptions::default()).unwrap()
}

fn descendants_without_positions(src: &str) -> api::Tree {
    let mut value: Value = serde_json::from_str(&api::encode_tree(
        &api::parse(src, &ParseOptions::default()).expect("source parses"),
    ))
    .expect("tree encodes");
    for block in value["children"].as_array_mut().expect("document children") {
        if let Some(fields) = block.as_object_mut() {
            for (key, child) in fields {
                if key != "pos" {
                    without_positions(child);
                }
            }
        }
    }
    api::decode_tree(&value.to_string(), &api::TreeReadOptions::default())
        .expect("mixed-position tree decodes")
}

#[test]
fn a_tree_without_positions_keeps_its_document_numbers() {
    let before = "{#e1}\n$$`x`\n^ Equation #: A\n\nP\n";
    let after = "{#e1}\n$$`x`\n^ Equation #: A\n\n{#e2}\n$$`y`\n^ Equation #: B\n\nSee </#e2>.\n";
    let html = api::render_diff(
        &positionless(before),
        &positionless(after),
        &RenderOptions::default(),
    )
    .unwrap();
    assert!(
        html.contains("<figcaption>Equation 2: B</figcaption>"),
        "{html}"
    );
    assert!(html.contains("<a href=\"#e2\">Equation 2</a>"), "{html}");
}

#[test]
fn identical_positionless_equations_keep_their_own_numbers() {
    let before = "P\n";
    let after = "{#a}\n$$`x`\n^ Equation #: Same\n\n{#b}\n$$`x`\n^ Equation #: Same\n";
    let html = api::render_diff(
        &positionless(before),
        &positionless(after),
        &RenderOptions::default(),
    )
    .unwrap();
    assert!(
        html.contains("<figcaption>Equation 1: Same</figcaption>")
            && html.contains("<figcaption>Equation 2: Same</figcaption>"),
        "{html}"
    );
}

#[test]
fn identical_idless_positionless_equations_keep_their_own_numbers() {
    let before = "P\n";
    let after = "$$`x`\n^ Equation #: Same\n\n$$`x`\n^ Equation #: Same\n";
    let html = api::render_diff(
        &positionless(before),
        &positionless(after),
        &RenderOptions::default(),
    )
    .expect("diff renders");
    assert_eq!(
        html.matches("<figcaption>Equation 1: Same</figcaption>")
            .count(),
        1,
        "{html}"
    );
    assert_eq!(
        html.matches("<figcaption>Equation 2: Same</figcaption>")
            .count(),
        1,
        "{html}"
    );
}

#[test]
fn identical_idless_positionless_figures_keep_their_own_numbers() {
    let after = "![alt](image.png)\n^ Figure #: Same\n\n![alt](image.png)\n^ Figure #: Same\n";
    let html = api::render_diff(
        &positionless("P\n"),
        &positionless(after),
        &RenderOptions::default(),
    )
    .expect("diff renders");
    assert_eq!(
        html.matches("<figcaption>Figure 1: Same</figcaption>")
            .count(),
        1,
        "{html}"
    );
    assert_eq!(
        html.matches("<figcaption>Figure 2: Same</figcaption>")
            .count(),
        1,
        "{html}"
    );
}

#[test]
fn identical_equations_with_positionless_descendants_keep_their_numbers() {
    let after = "$$`x`\n^ Equation #: Same\n\n$$`x`\n^ Equation #: Same\n";
    let html = api::render_diff(
        &descendants_without_positions("P\n"),
        &descendants_without_positions(after),
        &RenderOptions::default(),
    )
    .expect("diff renders");
    assert!(
        html.contains("<figcaption>Equation 1: Same</figcaption>"),
        "{html}"
    );
    assert!(
        html.contains("<figcaption>Equation 2: Same</figcaption>"),
        "{html}"
    );
}

#[test]
fn synthetic_positions_do_not_write_source_lines() {
    let before = positionless("P\n");
    let after = positionless("$$`x`\n^ Equation #: Same\n\n$$`x`\n^ Equation #: Same\n");
    let mut opts = RenderOptions::default();
    opts.source_lines = true;
    let html = api::render_diff(&before, &after, &opts).expect("diff renders");
    assert!(!html.contains("data-source-line"), "{html}");
    assert!(
        html.contains("<figcaption>Equation 2: Same</figcaption>"),
        "{html}"
    );
}

#[test]
fn positionless_task_list_degrades_without_rechecking_internal_positions() {
    let before = positionless("P\n");
    let after = positionless("- [ ] Task\n");
    let mut opts = RenderOptions::default();
    opts.profile = Profile::Article;
    let html = api::render_diff(&before, &after, &opts).expect("article diff renders");
    assert!(html.contains("Task"), "{html}");
}

struct PrependHeading;

impl api::DocumentTransform for PrependHeading {
    fn transform(&self, view: api::Tree) -> Result<api::Tree, api::Error> {
        let mut value: Value = serde_json::from_str(&api::encode_tree(&view)).unwrap();
        let added: Value = serde_json::from_str(&api::encode_tree(
            &api::parse("{#t}\n# Added\n", &ParseOptions::default()).unwrap(),
        ))
        .unwrap();
        let heading = added["children"][0].clone();
        value["children"].as_array_mut().unwrap().insert(0, heading);
        api::decode_tree(&value.to_string(), &api::TreeReadOptions::default())
    }
}

#[test]
fn a_target_a_transform_adds_still_resolves() {
    let mut declaration = api::ExtensionDeclaration::new("", "");
    declaration.name = "test.prepend".into();
    declaration.version = "1".into();
    declaration.required = false;
    declaration.slots = Vec::new();
    let mut host = api::Carve::new();
    host.register_extension(api::Extension::new(declaration).with_transform(PrependHeading))
        .unwrap();
    let opts = RenderOptions::default();
    let old = api::parse("P\n", &opts.parse_options()).unwrap();
    let next = api::parse("See </#t>.\n", &opts.parse_options()).unwrap();
    let html = host.render_diff(&old, &next, &opts).unwrap();
    assert!(html.contains("<a href=\"#t\">"), "{html}");
}

#[test]
fn a_render_inside_a_callback_resolves_its_own_tree() {
    let mut opts = RenderOptions::default();
    opts.code_block_renderer = Some(carve::options::CodeBlockRenderer::new(|_| {
        let inner =
            api::parse("{#in}\n# Inner\n\nSee </#in>.\n", &ParseOptions::default()).unwrap();
        Some(api::render_tree(&inner, &RenderOptions::default()).unwrap())
    }));
    let before = "P\n";
    let after = "{#e1}\n$$`x`\n^ Equation #: A\n\nSee </#e1>.\n\n``` text\ncode\n```\n";
    let html = diff(before, after, &opts);
    assert!(html.contains("<a href=\"#in\">Inner</a>"), "{html}");
    assert!(html.contains("<a href=\"#e1\">Equation 1</a>"), "{html}");
}

struct RenameHeading;

impl api::DocumentTransform for RenameHeading {
    fn transform(&self, view: api::Tree) -> Result<api::Tree, api::Error> {
        let text = api::encode_tree(&view).replace("\"Original \"", "\"Changed \"");
        api::decode_tree(&text, &api::TreeReadOptions::default())
    }
}

#[test]
fn a_target_a_transform_changes_reads_its_changed_text() {
    let mut declaration = api::ExtensionDeclaration::new("", "");
    declaration.name = "test.rename".into();
    declaration.version = "1".into();
    declaration.required = false;
    declaration.slots = Vec::new();
    let mut host = api::Carve::new();
    host.register_extension(api::Extension::new(declaration).with_transform(RenameHeading))
        .unwrap();
    let opts = RenderOptions::default();
    let old = api::parse("P\n", &opts.parse_options()).unwrap();
    let next = api::parse("{#t}\n# Original </#t>\n", &opts.parse_options()).unwrap();
    let html = host.render_diff(&old, &next, &opts).unwrap();
    let whole = host.render_tree(&next, &opts).unwrap();
    assert!(whole.contains(">Changed </a>"), "{whole}");
    assert!(html.contains(">Changed </a>"), "{html}");
}

#[test]
fn a_positionless_cross_reference_reads_transformed_target_text() {
    let mut host = api::Carve::new();
    host.register_extension(
        api::Extension::new(api::ExtensionDeclaration::new("test.rename", "1"))
            .with_transform(RenameHeading),
    )
    .expect("extension registers");
    let old = positionless("{#t}\n# Original *x*\n\nP\n");
    let next = positionless("{#t}\n# Original *x*\n\nSee </#t>.\n");
    let html = host
        .render_diff(&old, &next, &RenderOptions::default())
        .expect("diff renders");
    assert!(html.contains("<a href=\"#t\">Changed x</a>"), "{html}");
}

#[test]
fn a_reference_reads_a_target_a_transform_changes_in_another_block() {
    let mut declaration = api::ExtensionDeclaration::new("", "");
    declaration.name = "test.rename".into();
    declaration.version = "1".into();
    declaration.required = false;
    declaration.slots = Vec::new();
    let mut host = api::Carve::new();
    host.register_extension(api::Extension::new(declaration).with_transform(RenameHeading))
        .unwrap();
    let opts = RenderOptions::default();
    let old = api::parse("{#t}\n# Original *x*\n\nP\n", &opts.parse_options()).unwrap();
    let next = api::parse(
        "{#t}\n# Original *x*\n\nSee </#t>.\n",
        &opts.parse_options(),
    )
    .unwrap();
    let html = host.render_diff(&old, &next, &opts).unwrap();
    let whole = host.render_tree(&next, &opts).unwrap();
    assert!(whole.contains("<a href=\"#t\">Changed x</a>"), "{whole}");
    assert!(html.contains("<a href=\"#t\">Changed x</a>"), "{html}");
}
