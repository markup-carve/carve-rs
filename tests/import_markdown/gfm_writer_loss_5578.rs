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
fn math_before_raw_tags_is_parted_and_its_dollars_escaped() {
    for (tag, code) in [("b", "x"), ("i", "x"), ("b", "y")] {
        let input = format!("$$x$$<{tag}><{tag}>$5$`{code}`$1$$x$$y z\n");
        // carve#8604, shared row test-gfm-edfd8d8f05: a braced comment parts the math from the tag.
        let expected = format!(
            "$$`x`{{%%}}`<{tag}>`{{=html}}`<{tag}>`{{=html}}\\$5\\$`{code}`\\$1\\$$`x`\\$y z\n"
        );
        assert_eq!(imported(&input), expected, "{input:?}");
    }
}
