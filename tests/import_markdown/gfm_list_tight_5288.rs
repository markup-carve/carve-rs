//! carve-rs#5288: the tight flags of GFM lists land on the right list when
//! the document mixes bullet and ordered lists, nests them, and holds list
//! tags in raw HTML and code.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn import(markdown: &str) -> String {
    Carve::new()
        .import_from(
            markdown,
            ImportFormat::Gfm,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("the import succeeds")
        .source
}

#[test]
fn tight_and_loose_lists_keep_their_spacing_in_document_order() {
    let markdown = "\
1. one
2. two

   - a
   - b

3. three

text

- x

- y

<ul><li>raw</li></ul>

- `<ol>` code
- last
";
    let expected = "\
. one

. two

  - a
  - b

. three

text

- x

- y

```=html
<ul><li>raw</li></ul>
```

- `<ol>` code
- last
";
    assert_eq!(import(markdown), expected);
}

#[test]
fn a_nested_bullet_list_stays_tight() {
    assert_eq!(import("- one\n  - two\n"), "- one\n  - two\n");
}
