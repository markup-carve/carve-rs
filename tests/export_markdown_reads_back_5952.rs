use carve::api::{self, ParseOptions};
use carve::export::{self, ExportOptions};

fn md(source: &str) -> String {
    let tree = api::parse(source, &ParseOptions::default()).expect("valid test data");
    export::to_markdown(&tree, &ExportOptions::default())
        .expect("valid test data")
        .output
}

#[test]
fn markdown_reads_back_as_the_tree() {
    let rows = [
        ("\\![foo](/url \"t\")\n", "\\![foo](/url \"t\")\n"),
        ("a\\![b](/u)\n", "a\\![b](/u)\n"),
        ("a \\\\\\![b](/u)\n", "a \\\\\\![b](/u)\n"),
        ("a\\! [b](/u)\n", "a! [b](/u)\n"),
        ("- Foo\n- ***\n", "- Foo\n- ***\n"),
        ("1. ***\n", "1. ---\n"),
        ("[a](/bar\\/)\n", "[a](/bar\\\\/)\n"),
        ("[a](foo\\bar)\n", "[a](foo\\bar)\n"),
        ("[a](a\\_b)\n", "[a](a\\\\_b)\n"),
        (
            "- ```\n  a\n  ```\n\n  {% c %}\n- ```\n  b\n  ```\n",
            "- ```\n  a\n  ```\n- ```\n  b\n  ```\n",
        ),
        (
            "- {{ a.crv }}\n  ```\n  x\n  ```\n  para\n",
            "- {{ a.crv }}\n  ```\n  x\n  ```\n  para\n",
        ),
        ("- %% c\n  para\n- %% d\n  more\n", "- para\n- more\n"),
        (
            "- %% c\n  ```\n  code\n  ```\n  para\n",
            "- ```\n  code\n  ```\n\n  para\n",
        ),
        (
            "1. ```\n   foo\n   ```\n\n   bar\n",
            "1. ```\n   foo\n   ```\n\n   bar\n",
        ),
        (
            "- foo\n\n  ```\n  bar\n  ```\n",
            "- foo\n  ```\n  bar\n  ```\n",
        ),
    ];
    for (source, expected) in rows {
        assert_eq!(md(source), expected, "{source:?}");
    }
}
