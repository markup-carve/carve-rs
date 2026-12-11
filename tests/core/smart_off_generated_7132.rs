//! carve#7132: generated labels use the source spelling while smart typography is off.
use carve::api::extensions::{self, IndexOptions};
use carve::api::{self, Carve, ParseOptions, RenderOptions};
use carve::export::{self, ExportOptions, Target};

const SOURCE: &str = "# \"Q\" it's\n\n</#Q-it-s>\n\n- [ ] \"q\"\n";

#[test]
fn generated_cross_reference_and_task_name_use_source_spelling() {
    let html = api::render(SOURCE, &{
        let mut value = RenderOptions::default();
        value.smart_typography = false;
        value
    })
    .unwrap();
    assert!(
        html.contains("<a href=\"#Q-it-s\">\"Q\" it's</a>"),
        "{html}"
    );
    assert!(html.contains("aria-label=\"&quot;q&quot;\""), "{html}");
    assert!(html.contains("<section id=\"Q-it-s\">"), "{html}");
}

#[test]
fn exports_use_source_spelling_for_the_generated_reference() {
    let tree = api::parse(SOURCE, &ParseOptions::default()).unwrap();
    let opts = {
        let mut value = ExportOptions::default();
        value.smart_typography = false;
        value
    };
    for target in [Target::Markdown, Target::Plain, Target::Ansi] {
        let output = export::export_to(target, &tree, &opts).unwrap().output;
        assert!(output.contains("\"Q\" it's"), "{target:?}: {output}");
        assert!(
            !output.contains('“') && !output.contains('’'),
            "{target:?}: {output}"
        );
    }
}

#[test]
fn index_back_reference_name_uses_source_spelling() {
    let mut host = Carve::new();
    host.register(extensions::index(IndexOptions::default()))
        .unwrap();
    let html = host
        .render(":index[\"quoted\" term]\n\n::: index\n:::\n", &{
            let mut value = RenderOptions::default();
            value.smart_typography = false;
            value
        })
        .unwrap();
    assert!(
        html.contains("aria-label=\"Back to &quot;quoted&quot; term\""),
        "{html}"
    );
}
