//! carve#7223: report the attributes lost when a description-list group is flattened.

use carve::api::{self, ImportOptions, RenderOptions};

#[test]
fn reports_the_group_class_without_changing_content() {
    let input = "<dl><div class=\"row\"><dt>Term</dt><dd>Definition</dd></div></dl>";
    let got = api::import_document(input, &ImportOptions::default()).unwrap();
    assert_eq!(got.source, ":: Term\n: Definition\n");
    assert_eq!(
        api::render(&got.source, &RenderOptions::default()).unwrap(),
        "<dl>\n  <dt>Term</dt>\n  <dd>Definition</dd>\n</dl>"
    );
    assert_eq!(got.diagnostics.len(), 1);
    let warning = &got.diagnostics[0];
    assert_eq!(warning.code, "import-attribute-dropped");
    assert_eq!(warning.foreign_type.as_deref(), Some("div"));
    assert_eq!(
        warning.message,
        "Attribute class of a description list group dropped"
    );
    let range = warning.range.as_ref().unwrap();
    assert_eq!(range.start_offset, 4);
    assert_eq!(range.end_offset, input.find("</div>").unwrap() + 6);

    let bare = api::import_document(
        "<dl><div><dt>Term</dt><dd>Definition</dd></div></dl>",
        &ImportOptions::default(),
    )
    .unwrap();
    assert!(bare.diagnostics.is_empty());
}

#[test]
fn reports_each_authored_attribute_and_leaves_invalid_ones_to_the_audit() {
    let got = api::import_document(
        "<dl><div id=\"g\" style=\"color:red\" lang=\"de\" dir=\"rtl\" x:y=\"1\"><dt>T</dt><dd>D</dd></div></dl>",
        &ImportOptions::default(),
    )
    .unwrap();
    assert_eq!(got.source, ":: T\n: D\n");
    assert_eq!(got.diagnostics.len(), 5, "{:?}", got.diagnostics);
    assert!(got.diagnostics.iter().all(|finding| {
        finding.code == "import-attribute-dropped" && finding.foreign_type.as_deref() == Some("div")
    }));
}
