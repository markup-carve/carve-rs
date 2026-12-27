//! carve-rs#5288: the tight flags of GFM lists land on the right list when
//! the document mixes bullet and ordered lists, nests them, and holds list
//! tags in raw HTML and code.

use carve::api::{Carve, ImportFormat, ImportOptions};

fn import(markdown: &str) -> String {
    Carve::new()
        .import_document(markdown, &ImportOptions::new(ImportFormat::Gfm))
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

/// Only a paragraph shows the spacing of a list, so one without an item paragraph is tight, as in carve-js.
#[test]
fn a_list_without_an_item_paragraph_is_tight() {
    for (markdown, expected) in [
        (
            "- <!-- a -->\n\n- <!-- b -->\n\n  <!-- c -->\n",
            "- %% a\n- %% b\n  %% c\n",
        ),
        (
            "- ```\n  a\n  ```\n\n- ```\n  b\n  ```\n",
            "- ```\n  a\n  ```\n- ```\n  b\n  ```\n",
        ),
        ("- <!-- a -->\n\n- b\n", "- %% a\n\n- b\n"),
    ] {
        assert_eq!(import(markdown), expected, "{markdown}");
    }
}
