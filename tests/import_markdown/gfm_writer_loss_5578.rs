use carve::api::{Carve, ImportFormat, ImportOptions};

fn imported(source: &str) -> String {
    let mut options = ImportOptions::new(ImportFormat::Gfm);
    options.math = true;
    Carve::new()
        .import_document(source, &options)
        .expect("import succeeds")
        .source
}

#[test]
fn lossy_math_and_raw_tags_keep_only_needed_dollar_escapes() {
    for (tag, code) in [("b", "x"), ("i", "x"), ("b", "y")] {
        let input = format!("$$x$$<{tag}><{tag}>$5$`{code}`$1$$x$$y z\n");
        let expected =
            format!("$$`x``<{tag}>`{{=html}}`<{tag}>`{{=html}}$5\\$`{code}`$1\\$$`x`$y z\n");
        assert_eq!(imported(&input), expected, "{input:?}");
    }
}
