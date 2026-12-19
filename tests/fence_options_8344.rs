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
        assert!(output.status.success());
        assert_eq!(output.stdout, expected.as_bytes(), "{input}");
    }
}
