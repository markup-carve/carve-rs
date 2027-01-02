//! carve#8907: a fix leaves text alone that is code once the bullets around it are fixed.
use crate::cli_stdin::WriteStdin;
use std::process::{Command, Stdio};

fn fix(input: &str, rules: &str) -> (String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args(["fix", "--rules", rules, "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all_or_broken_pipe(input.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    (
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

const BULLETS: &str = r#"{"djot-plus-bullet":"on"}"#;

#[test]
fn a_plus_line_that_becomes_code_stays() {
    for (source, expected, fixes) in [
        (
            "+ + ```diff\n    + added\n    ```\n",
            "- - ```diff\n    + added\n    ```\n",
            2,
        ),
        (
            "+ ```diff\n  + added\n  ```\n",
            "- ```diff\n  + added\n  ```\n",
            1,
        ),
        (
            "+ + + ```\n      + a\n      ```\n",
            "- - - ```\n      + a\n      ```\n",
            3,
        ),
        (
            "+ ```diff\n  + a\n\n  + b\n  - c\n  ```\n+ d\n",
            "- ```diff\n  + a\n\n  + b\n  - c\n  ```\n- d\n",
            2,
        ),
        (
            "+ a\n\n  + ```\n    + b\n    ```\n",
            "- a\n\n  - ```\n    + b\n    ```\n",
            2,
        ),
        (
            "> + ```\n>   + b\n>   ```\n",
            "> - ```\n>   + b\n>   ```\n",
            1,
        ),
        (
            "1. + ```\n     + b\n     ```\n",
            "1. - ```\n     + b\n     ```\n",
            1,
        ),
        (
            "+ > ```\n  > + b\n  > ```\n",
            "- > ```\n  > + b\n  > ```\n",
            1,
        ),
        (
            "+ ```=html\n  + b\n  ```\n",
            "- ```=html\n  + b\n  ```\n",
            1,
        ),
        ("+ a `x\n  + b` c\n", "- a `x\n  + b` c\n", 1),
    ] {
        let (output, errors) = fix(source, BULLETS);
        assert_eq!(output, expected, "{source:?}");
        assert!(
            errors.contains(&format!("fixed djot-plus-bullet {fixes}\n")),
            "{source:?}: {errors}"
        );
        assert_eq!(fix(expected, BULLETS).0, expected);
    }
}

#[test]
fn a_fix_of_another_rule_leaves_that_code_alone() {
    for (source, expected) in [
        (
            "+ ``` js \"t **t**\"\n  + b\n  ```\n  ^ c\n",
            "- ``` js \"t *t*\"\n  + b\n  ```\n  ^ c\n",
        ),
        (
            "+ ```\n  a\n\n  **x**\n  ```\n",
            "- ```\n  a\n\n  **x**\n  ```\n",
        ),
        (
            "+ ```\n  a\n\n  # x ##\n  ```\n",
            "- ```\n  a\n\n  # x ##\n  ```\n",
        ),
    ] {
        assert_eq!(fix(source, BULLETS).0, expected);
    }
    let (output, _) = fix(
        "+ ```\n  > a\n  +\n  b\n  ```\n",
        r#"{"djot-plus-bullet":"on","plus-attach":"on"}"#,
    );
    assert_eq!(output, "- ```\n  > a\n  +\n  b\n  ```\n");
}

#[test]
fn a_block_with_code_is_still_attached() {
    let (output, _) = fix(
        "+ a\n+\n```\n+ b\n```\n",
        r#"{"djot-plus-bullet":"on","plus-attach":"on"}"#,
    );
    assert_eq!(output, "- a\n\n  ```\n  + b\n  ```\n");
}

#[test]
fn a_bullet_that_stays_makes_no_code() {
    assert_eq!(
        fix(
            "Intro **a**.\n\n+ ```\n  **q**\n\nOutro **b** and ~~c~~.\n",
            BULLETS
        )
        .0,
        "Intro *a*.\n\n+ ```\n  *q*\n\nOutro *b* and {~c~}.\n"
    );
}

#[test]
fn a_bullet_that_stays_keeps_no_other_rule_back() {
    let source = "# Usage of **carve**\n\n+ ```\n + **x**\n ```\n*u\n: u\n";
    assert_eq!(fix(source, BULLETS).0, source.replace("**", "*"));
}

#[test]
fn a_later_attempt_makes_no_code_of_an_earlier_fix() {
    let rules = r#"{"djot-plus-bullet":"on","plus-attach":"on"}"#;
    let (output, _) = fix("1. ```\n+\n```\n+ ```\n+\n**k**\n```\n", rules);
    assert_eq!(output, "1. ```\n\n   ```\n- ```\n\n  **k**\n  ```\n");
}

#[test]
fn a_line_that_a_fix_adds_moves_no_held_edit() {
    let source = "+ ```js {2}\n  x\n  ```\n\n+ + ```diff\n    + d\n    ```\n\n+ last\n";
    let expected =
        "- {data-highlight=2}\n  ```js\n  x\n  ```\n\n- - ```diff\n    + d\n    ```\n\n- last\n";
    assert_eq!(fix(source, BULLETS).0, expected);
}

#[test]
fn an_edit_far_from_an_added_finding_is_made() {
    let rest = "+ ```diff\n  + b\n  ```\n\n<b>x</b>\n\n<i>y</i>\n\nz\n";
    assert_eq!(
        fix(
            &format!("**one** and **two**.\n\n**three**\n\n{rest}"),
            BULLETS
        )
        .0,
        format!("*one* and *two*.\n\n*three*\n\n{rest}")
    );
}

#[test]
fn a_fence_title_below_backticks_in_an_attribute_is_fixed() {
    let source = "{k=\"```\"}\n``` js \"t **t**\"\n**c**\n```\n";
    assert_eq!(fix(source, BULLETS).0, source.replace("**t**", "*t*"));
}

#[test]
fn many_code_titles_are_fixed() {
    let source = "+ ```js \"t **u**\"\n  + x\n  ```\n\n".repeat(300);
    let expected = source.replace("+ ```", "- ```").replace("**u**", "*u*");
    let begun = std::time::Instant::now();
    assert_eq!(fix(&source, BULLETS).0, expected);
    assert!(begun.elapsed().as_secs() < 5, "{:?}", begun.elapsed());
}

#[test]
fn a_plus_keeps_what_it_attaches_to() {
    for (source, expected) in [
        (
            "+ a\n+\n+ ```diff\n  + b\n  - c\n  ```\n",
            "- a\n\n  - ```diff\n    + b\n    - c\n    ```\n",
        ),
        (
            "+ a\n+\n+ ```\n  x\n\n  **y**\n  ```\n",
            "- a\n\n  - ```\n    x\n\n    **y**\n    ```\n",
        ),
        (
            "+ a\n+\n- ```\n  + c\n  ```\n",
            "- a\n\n  - ```\n    + c\n    ```\n",
        ),
        ("+ ```\n+\n```\n+ c\n", "- ```\n\n  ```\n- c\n"),
        ("+ c\n  ```\n+\nd\n", "- c\n  ```\n\n  d\n"),
        (
            "- a\n+ c\n  ```\n  x\n+\nd\n",
            "- a\n- c\n  ```\n  x\n\n  d\n",
        ),
        ("- a\n  + b\n+\nc\n", "- a\n  - b\n\n  c\n"),
        (
            "- a\n+\nb\n\nx\n\n- ```\n+\nc\n",
            "- a\n\n  b\n\nx\n\n- ```\n\n  c\n",
        ),
        (
            "- a\n+\nb\n\n+ ```\n  > a\n  +\n  b\n  ```\n",
            "- a\n\n  b\n\n- ```\n  > a\n  +\n  b\n  ```\n",
        ),
    ] {
        let rules = r#"{"djot-plus-bullet":"on","plus-attach":"on"}"#;
        assert_eq!(fix(source, rules).0, expected);
    }
}

#[test]
fn many_bullets_with_code_are_fixed() {
    let source = "+ + ```diff\n    + added\n    ```\n".repeat(400);
    assert_eq!(
        fix(&source, BULLETS).0,
        source.replace("+ + ```", "- - ```")
    );
}

#[test]
fn options_that_leave_a_fence_line_are_no_code() {
    for (source, expected) in [
        (
            "- {data-highlight=9}\n  ```js {1}\n  a\n  ```\n",
            "- {data-highlight=9}\n  ```js\n  a\n  ```\n",
        ),
        (
            "+ q\n\n{data-highlight=9}\n```js {1}\n+ a\n```\n",
            "- q\n\n{data-highlight=9}\n```js\n+ a\n```\n",
        ),
        (
            "+ q\n\n{.x}\n%% {note}\n```js showLineNumbers\na\n```\n",
            "- q\n\n{.x .line-numbers}\n%% {note}\n```js\na\n```\n",
        ),
        (
            "+ q\n\n{.x}\n%% {note}\n```js \"ä **t**\" {2}\na\n```\n",
            "- q\n\n{.x data-highlight=2}\n%% {note}\n```js \"ä *t*\"\na\n```\n",
        ),
        (
            "+ q\n\n{.x}\n%% ``` c\n``` js \"t **t**\"\na\n```\n",
            "- q\n\n{.x}\n%% ``` c\n``` js \"t *t*\"\na\n```\n",
        ),
        (
            "{.x}\n```js {2} showLineNumbers=3\na\n```\n",
            "{.x .line-numbers data-highlight=2 data-line-start=3}\n```js\na\n```\n",
        ),
        (
            "{data-highlight=9}\r\n```js {1}\r\na\r\n```\r\n",
            "{data-highlight=9}\r\n```js\r\na\r\n```\r\n",
        ),
    ] {
        assert_eq!(fix(source, BULLETS).0, expected, "{source:?}");
    }
}

#[test]
fn a_key_of_an_attribute_line_in_a_bullet_wins_over_the_option() {
    for (source, expected) in [
        (
            "+ {data-highlight=9}\n  ```js {1}\n  + a\n  ```\n",
            "- {data-highlight=9}\n  ```js\n  + a\n  ```\n",
        ),
        (
            "+ + {.x}\n    ```js {1}\n    a\n    ```\n",
            "- - {.x data-highlight=1}\n    ```js\n    a\n    ```\n",
        ),
        (
            "+ {data-highlight=9}\n  %% c\n  ```js {1}\n  a\n  ```\n",
            "- {data-highlight=9}\n  %% c\n  ```js\n  a\n  ```\n",
        ),
        (
            "+ {.x}\n  {data-highlight=9}\n  ```js {1}\n  a\n  ```\n",
            "- {.x}\n  {data-highlight=9}\n  ```js\n  a\n  ```\n",
        ),
        (
            "+ # H\n  {data-highlight=9}\n  ```js {1}\n  a\n  ```\n",
            "- # H\n  {data-highlight=9}\n  ```js\n  a\n  ```\n",
        ),
        (
            "+ {data-highlight=9}\n  {.y}\n  %% c\n  ```js {1}\n  a\n  ```\n",
            "- {data-highlight=9}\n  {.y}\n  %% c\n  ```js\n  a\n  ```\n",
        ),
        (
            "+ ```js {1}\n  a\n  ```\n",
            "- {data-highlight=1}\n  ```js\n  a\n  ```\n",
        ),
    ] {
        assert_eq!(fix(source, BULLETS).0, expected, "{source:?}");
    }
}

#[test]
fn a_fence_apart_from_a_bullet_does_not_wait_for_it() {
    let nested = format!("{}a\n\n```js {{2}}\nx\n```\n", "+ ".repeat(10));
    let expected = format!(
        "{}a\n\n{{data-highlight=2}}\n```js\nx\n```\n",
        "- ".repeat(10)
    );
    assert_eq!(fix(&nested, BULLETS).0, expected);
    for source in [
        "+ {n}\n\n```js \"t **t**\" {2}\nx\n```\n\n{x}\n",
        "+ a\n\n```js \"t **t**\" {2}\nx\n```\n\n+ {n}\n\n{x}\n",
    ] {
        let expected = source.replace(
            "```js \"t **t**\" {2}",
            "{data-highlight=2}\n```js \"t *t*\"",
        );
        // carve#8929: the bullet that stays does not hold the other one.
        let expected = expected.replace("+ a", "- a");
        assert_eq!(fix(source, BULLETS).0, expected);
    }
}

#[test]
fn a_bullet_that_stays_leaves_the_other_fixes_free() {
    for (source, expected) in [
        (
            "```js {2}\nx\n```\n\n+ a ~~b~~\n+\n\nText\n",
            "{data-highlight=2}\n```js\nx\n```\n\n+ a {~b~}\n+\n\nText\n",
        ),
        (
            "```js\nx\n```\n\n+ a ~~b~~\n+\n\nText\n",
            "```js\nx\n```\n\n+ a {~b~}\n+\n\nText\n",
        ),
    ] {
        assert_eq!(fix(source, BULLETS).0, expected, "{source:?}");
    }
}
