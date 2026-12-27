//! carve-rs#6388: a heading line stays in the list or code block below a task item. The expected
//! sources are those of carve-js.

use carve::api::{Carve, ImportFormat, ImportOptions};

#[test]
fn a_heading_line_stays_in_its_block() {
    for (input, source) in [
        (
            "- [ ] deploy\n\n  - ```\n    # install\n    npm ci\n    ```\n",
            "- [ ] deploy\n  - ```\n    # install\n    npm ci\n    ```\n",
        ),
        (
            "- [ ] deploy\n\n  1. ~~~\n     ## a\n     ~~~\n",
            "- [ ] deploy\n  . ```\n    ## a\n    ```\n",
        ),
        (
            "- [ ] - ```\n        # a\n        ```\n",
            "- [ ] - ```\n        # a\n        ```\n",
        ),
        (
            "- [ ] a\n\n  - b\n\n    ```\n    # c\n    ```\n",
            "- [ ] a\n  - b\n\n    ```\n    # c\n    ```\n",
        ),
        (
            "- [ ] a\n\n  - - ```\n      # c\n      ```\n",
            "- [ ] a\n  - - ```\n      # c\n      ```\n",
        ),
        (
            "- [ ] a\n\n  - ``` =html\n    # c\n    ```\n",
            "- [ ] a\n  - ```=html\n    # c\n    ```\n",
        ),
        (
            "- [ ] a\n\n  : ```\n    # c\n    ```\n",
            "- [ ] a\n\n  :: %%\n  : ```\n    # c\n    ```\n",
        ),
        (
            "- [ ] a\n\n  - ```\n    # c\n    ```\n\n  # h\n",
            "- [ ] a\n  - ```\n    # c\n    ```\n\n  = h\n",
        ),
        (
            "- [ ] a\n\n  - ```\n    # c\n  # h\n",
            "- [ ] a\n  - ```\n    # c\n    ```\n\n  = h\n",
        ),
        (
            "- [ ] a\n\n  - [ ] ```\n        # c\n        ```\n",
            "- [ ] a\n  - [ ] ```\n    # c\n    ```\n",
        ),
        (
            "- [ ] a\n\n  ::: x\n  ```\n  # c\n  ```\n  :::\n",
            "- [ ] a\n\n  ::: x\n  ```\n  # c\n  ```\n  :::\n",
        ),
        ("- [ ] a\n\n  - b\n    # h\n", "- [ ] a\n  - b\n    # h\n"),
        (
            "- [ ] a\n\n  - > ```\n    > # c\n    > ```\n",
            "- [ ] a\n  - > ```\n    > # c\n    > ```\n",
        ),
        (
            "- [ ] a\n\n  - ```\n      # c\n     ## d\n\n    # e\n    ```\n    t\n",
            "- [ ] a\n  - ```\n      # c\n     ## d\n\n    # e\n    ```\n\n    t\n",
        ),
        (
            "- [ ] a\n\n  - c\n\n    # h\n",
            "- [ ] a\n  - c\n\n    = h\n",
        ),
        ("- [x] - {.c}\n       # h\n", "- [x] - {.c}\n        = h\n"),
        ("- [x] - b\n  - c\n    # h\n", "- [x] - b\n  - c\n\n  = h\n"),
        (
            "- [x] - b\n\n  - c\n\n      # h\n",
            "- [x] - b\n\n  - c\n\n  = h\n",
        ),
        (
            "  - [ ] - b\n    - c\n         # h\n",
            "- [ ] - b\n  - c\n    # h\n",
        ),
        (
            "- [ ] [^n]: text\n    # h\n\nsee [^n]\n",
            "- [ ] = h\n\n[^n]: text\n\nsee [^n]\n",
        ),
        (
            "- [ ] 10. - b\n        - c\n          # h\n",
            "- [ ] {start=10}\n  . - b\n    - c\n\n    = h\n",
        ),
        (
            "- [ ] -\n  x\n\n  - b\n      # h\n",
            "- [ ] - %%\n\n  x\n\n  - b\n    # h\n",
        ),
        (
            "- [ ] i. b\n  j. c\n  ii. d\n      # h\n",
            "- [ ] {start=9}\n  a. b\n  b. c\n  ii. d\n      # h\n",
        ),
    ] {
        let imported = Carve::new()
            .import_document(input, &ImportOptions::new(ImportFormat::Djot))
            .unwrap();
        assert_eq!(imported.source, source, "{input}");
        assert!(
            imported
                .diagnostics
                .iter()
                .all(|entry| entry.channel.as_str() == "import-assessment"),
            "{input}"
        );
    }
}
