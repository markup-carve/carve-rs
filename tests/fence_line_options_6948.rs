use carve::api::{self, ImportFormat, ImportOptions};

#[test]
fn import_moves_known_options_to_code_attributes() {
    let input = "```js {1,3-5} showLineNumbers=42\na\n```\n";
    let expected = "{.line-numbers data-highlight=1,3-5 data-line-start=42}\n```js\na\n```\n";
    for from in [ImportFormat::Markdown, ImportFormat::Gfm] {
        let imported = api::import_document(input, &ImportOptions::new(from)).unwrap();
        assert_eq!(imported.source, expected);
        assert!(
            imported
                .diagnostics
                .iter()
                .all(|d| d.code != "import-attribute-dropped")
        );
    }
}

#[test]
fn lint_fix_moves_options_and_keeps_list_and_existing_keys() {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let rows = [
        (
            "```js {1,3-5} showLineNumbers=42\na\n```\n",
            "{.line-numbers data-highlight=1,3-5 data-line-start=42}\n```js\na\n```\n",
        ),
        (
            "{data-highlight=9}\n```js {1} showLineNumbers\na\n```\n",
            "{data-highlight=9 .line-numbers}\n```js\na\n```\n",
        ),
        (
            "- ```js {1}\n  a\n  ```\n",
            "- {data-highlight=1}\n  ```js\n  a\n  ```\n",
        ),
        (
            "- > ```js {1}\n  > a\n  > ```\n",
            "- > {data-highlight=1}\n  > ```js\n  > a\n  > ```\n",
        ),
        (
            "- {x=1}\n- ```js {1}\n  a\n  ```\n",
            "- {x=1}\n- {data-highlight=1}\n  ```js\n  a\n  ```\n",
        ),
        (
            "{.line-numbers-extra}\n```js showLineNumbers\na\n```\n",
            "{.line-numbers-extra .line-numbers}\n```js\na\n```\n",
        ),
        (
            "text\n```js {1}\na\n```\n",
            "text\n\n{data-highlight=1}\n```js\na\n```\n",
        ),
        (
            "text\n{x=1}\n```js {1}\na\n```\n",
            "text\n{x=1}\n\n{data-highlight=1}\n```js\na\n```\n",
        ),
        (
            "- {data-highlight=9}\n  ```js {1}\n  a\n  ```\n",
            "- {data-highlight=9}\n  ```js\n  a\n  ```\n",
        ),
        (
            "a. ```js {1}\n   a\n   ```\n",
            "a. {data-highlight=1}\n   ```js\n   a\n   ```\n",
        ),
        (
            "```js \"title\" {1}\na\n```\n",
            "{data-highlight=1}\n```js \"title\"\na\n```\n",
        ),
        (
            "```js [label] {1}\na\n```\n",
            "{data-highlight=1}\n```js [label]\na\n```\n",
        ),
        (
            "```js\t{1}\na\n```\n",
            "{data-highlight=1}\n```js\na\n```\n",
        ),
    ];
    for (input, expected) in rows {
        let mut child = Command::new(env!("CARGO_BIN_EXE_carve"))
            .args(["lint", "--fix", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("start carve");
        child
            .stdin
            .take()
            .expect("stdin")
            .write_all(input.as_bytes())
            .expect("write input");
        let output = child.wait_with_output().expect("wait carve");
        assert_eq!(String::from_utf8(output.stdout).expect("utf8"), expected);
    }
}
