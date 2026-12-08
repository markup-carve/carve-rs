//! carve#7835: a whitespace-only code line in a container keeps its spaces past
//! the fence column, as djot.js 0.3.2 reads it.
use carve::api::{Carve, ImportFormat, ImportOptions};

fn source(input: &str) -> String {
    Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .unwrap_or_else(|e| panic!("{input:?}: {e:?}"))
        .source
}

#[test]
fn keeps_the_spaces_past_the_fence_column() {
    for (input, expected) in [
        (
            "- - x\n\n    ```\n     \n    ```\n",
            "- - x\n\n    ```\n     \n    ```\n",
        ),
        ("- x\n\n  ```\n   \n  ```\n", "- x\n\n  ```\n   \n  ```\n"),
        (
            "- - x\n\n    ```\n    \n    ```\n",
            "- - x\n\n    ```\n\n    ```\n",
        ),
        (
            "a[^n]\n\n[^n]: x\n\n  ```\n     \n  ```\n",
            "a[^n]\n\n[^n]: x\n\n  ```\n     \n  ```\n",
        ),
        // The space after `>` belongs to the quote prefix on a blank line too.
        (
            "> x\n>\n> ```\n>    \n> ```\n",
            "> x\n>\n> ```\n>    \n> ```\n",
        ),
        (
            "> - - x\n>\n>     ```\n>        \n>     ```\n",
            "> - - x\n>\n>     ```\n>        \n>     ```\n",
        ),
        ("- > ```\n  >    \n  > ```\n", "- > ```\n  >    \n  > ```\n"),
    ] {
        assert_eq!(source(input), expected, "{input:?}");
        let crlf = input.replace('\n', "\r\n");
        assert_eq!(source(&crlf), expected, "{crlf:?}");
    }
}
