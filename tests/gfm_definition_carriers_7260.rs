use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn gfm(input: &str) -> String {
    Carve::new()
        .import_from(
            input,
            ImportFormat::Gfm,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
        .source
}

#[test]
fn rebuilds_a_nested_definition_list() {
    let input = "<!-- carve: :: Outer -->\n**Outer**\n\n<!-- carve: : -->\nbody\n\n<!-- carve:2 :: Inner -->\n**Inner**\n\n<!-- carve:2 : -->\ninner body\n\n<!-- carve:2 -->\n\n<!-- carve: -->\n";
    let source = ":: Outer\n: body\n\n  :: Inner\n  : inner body\n";
    assert_eq!(gfm(input), source);
    assert_eq!(
        carve::render(source, &carve::Options::default()),
        "<dl>\n  <dt>Outer</dt>\n  <dd>\n    <p>body</p>\n    <dl>\n      <dt>Inner</dt>\n      <dd>inner body</dd>\n    </dl>\n  </dd>\n</dl>"
    );
}

#[test]
fn keeps_terms_descriptions_and_term_content() {
    let input = "<!-- carve: :: A -->\n**A *x***\n\n<!-- carve: :: B -->\n**B**\n\n<!-- carve: : -->\none\n\ntwo\n\n<!-- carve: : -->\nthree\n\n<!-- carve: -->\n";
    assert_eq!(gfm(input), ":: A /x/\n:: B\n: one\n\n  two\n: three\n");
}

#[test]
fn rebuilds_inside_list_item_and_quote() {
    assert_eq!(
        gfm(
            "- item\n\n  <!-- carve: :: T -->\n  **T**\n\n  <!-- carve: : -->\n  d\n\n  <!-- carve: -->\n"
        ),
        "- item\n\n  :: T\n  : d\n"
    );
    assert_eq!(
        gfm("> <!-- carve: :: Q -->\n> **Q**\n>\n> <!-- carve: : -->\n> q\n>\n> <!-- carve: -->\n"),
        "> :: Q\n> : q\n"
    );
}

#[test]
fn attaches_attribute_preludes() {
    assert_eq!(
        gfm(
            "<!-- carve: {#d .c} -->\n<!-- carve: :: T -->\n**T**\n\n<!-- carve: : -->\nd\n\n<!-- carve: -->\n"
        ),
        "{#d .c}\n:: T\n: d\n"
    );
    let nested = "<!-- carve: :: T -->\n**T**\n\n<!-- carve: : -->\nd\n\n<!-- carve: {#n} -->\n<!-- carve:2 :: U -->\n**U**\n\n<!-- carve:2 : -->\ne\n\n<!-- carve:2 -->\n\n<!-- carve: -->\n";
    assert_eq!(gfm(nested), ":: T\n: d\n\n  {#n}\n  :: U\n  : e\n");
}

#[test]
fn pairs_with_admonition_carriers_in_either_order() {
    assert_eq!(
        gfm(
            "<!-- carve: :: T -->\n**T**\n\n<!-- carve: : -->\nd\n\n<!-- carve: ::: note -->\nn\n\n<!-- carve: ::: -->\n\n<!-- carve: -->\n"
        ),
        ":: T\n: d\n\n  ::: note\n  n\n  :::\n"
    );
    assert_eq!(
        gfm(
            "<!-- carve: :::: tip -->\n<!-- carve: :: T -->\n**T**\n\n<!-- carve: : -->\nd\n\n<!-- carve: -->\n\n<!-- carve: :::: -->\n"
        ),
        "::: tip\n:: T\n: d\n:::\n"
    );
}

#[test]
fn leaves_unbalanced_sets_as_comments() {
    assert_eq!(
        gfm("<!-- carve: :: T -->\n**T**\n\n<!-- carve: : -->\nd\n"),
        "%% carve: :: T\n\n*T*\n\n%% carve: :\n\nd\n"
    );
    assert_eq!(
        gfm("<!-- carve:2 :: T -->\n**T**\n\n<!-- carve:2 : -->\nd\n\n<!-- carve:2 -->\n"),
        "%% carve:2 :: T\n\n*T*\n\n%% carve:2 :\n\nd\n\n%% carve:2\n"
    );
    assert_eq!(
        gfm("<!-- carve: :: T -->\nplain\n\n<!-- carve: : -->\nd\n\n<!-- carve: -->\n"),
        "%% carve: :: T\n\nplain\n\n%% carve: :\n\nd\n\n%% carve:\n"
    );
    assert_eq!(
        gfm("<!-- carve: :: T -->\n**T**\n\nKEEP\n\n<!-- carve: : -->\nd\n\n<!-- carve: -->\n"),
        "%% carve: :: T\n\n*T*\n\nKEEP\n\n%% carve: :\n\nd\n\n%% carve:\n"
    );
}
