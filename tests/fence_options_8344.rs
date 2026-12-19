use std::io::Write;
use std::process::{Command, Stdio};

#[test]
fn preserves_attached_keys_and_continues_the_same_item() {
    for (input, expected) in [
        (
            "{data-highlight=2}\n{.x}\n```js {1} showLineNumbers\na\nb\n```\n",
            "{data-highlight=2}\n{.x .line-numbers}\n```js\na\nb\n```\n",
        ),
        (
            ". ```js showLineNumbers\n  a\n  ```\n",
            ". {.line-numbers}\n  ```js\n  a\n  ```\n",
        ),
        (
            "> . {data-line-start=7}\n>   {.line-numbers}\n>   {.x}\n>   ```js {2} showLineNumbers=3\n>   a\n>   ```\n",
            "> . {data-line-start=7}\n>   {.line-numbers}\n>   {.x data-highlight=2}\n>   ```js\n>   a\n>   ```\n",
        ),
        (
            "{:en}\n```js showLineNumbers\na\n```\n",
            "{:en .line-numbers}\n```js\na\n```\n",
        ),
        (
            "{DATA-HIGHLIGHT=7}\n{data-highlight=9}\n```js {1} showLineNumbers\na\n```\n",
            "{DATA-HIGHLIGHT=7}\n{data-highlight=9 .line-numbers}\n```js\na\n```\n",
        ),
        (
            "{.x}\n%% {note}\n```js showLineNumbers\na\n```\n",
            "{.x .line-numbers}\n%% {note}\n```js\na\n```\n",
        ),
        (
            "{table}\n```csv showLineNumbers\na,b\n1,2\n```\n",
            "{table}\n```csv showLineNumbers\na,b\n1,2\n```\n",
        ),
    ] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_carve"))
            .args(["lint", "--fix", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("start carve");
        child
            .stdin
            .take()
            .expect("stdin")
            .write_all(input.as_bytes())
            .expect("write input");
        let output = child.wait_with_output().expect("lint --fix");
        assert_eq!(output.status.code(), Some(i32::from(input == expected)));
        assert_eq!(output.stdout, expected.as_bytes(), "{input}");
    }
}
