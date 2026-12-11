//! C2-H-219: a changed item or description keeps the code it holds and the render layout (carve#7954).
use carve::api::{self, RenderOptions};
use serde_json::Value;

const CASES: &str = include_str!("../fixtures/render_diff/diff-render-7954.json");

fn diff(before: &str, after: &str) -> String {
    let opts = RenderOptions::default();
    let old = api::parse(before, &opts.parse_options()).unwrap();
    let next = api::parse(after, &opts.parse_options()).unwrap();
    api::render_diff(&old, &next, &opts).unwrap()
}

#[test]
fn dr_017_and_dr_019_match_the_spec_cases() {
    let file: Value = serde_json::from_str(CASES).unwrap();
    for case in file["cases"].as_array().unwrap() {
        let html = diff(
            case["before"].as_str().unwrap(),
            case["after"].as_str().unwrap(),
        );
        assert_eq!(
            html,
            case["expected"]["html"].as_str().unwrap(),
            "{}",
            case["id"]
        );
    }
}

/// Sibling shapes, expected output from carve-js (carve-js#6455).
const SIBLINGS: &[(&str, &str, &str, &str)] = &[
    (
        "a_task_item_keeps_its_code_content",
        r"- [ ] old

      ```
      x
        y
      ```
",
        r"- [ ] new

      ```
      x
        y
      ```
",
        r#"<ul class="task-list">
  <li class="task" style="list-style: none"><input type="checkbox" disabled aria-label="new"> <del class="carve-diff">old</del><ins class="carve-diff">new</ins>
    <pre><code>x
  y
</code></pre>
  </li>
</ul>"#,
    ),
    (
        "a_quote_keeps_its_code_content",
        r"> old
>
> ```
> x
>   y
> ```
",
        r"> new
>
> ```
> x
>   y
> ```
",
        r#"<blockquote>
  <p><del class="carve-diff">old</del><ins class="carve-diff">new</ins></p>
  <pre><code>x
  y
</code></pre>
</blockquote>"#,
    ),
    (
        "an_unchanged_item_holding_code_is_not_indented_twice",
        r"- a

  ```
  x
    y
  ```
- old
",
        r"- a

  ```
  x
    y
  ```
- new
",
        r#"<ul>
  <li>a
    <pre><code>x
  y
</code></pre>
  </li>
  <li><del class="carve-diff">old</del><ins class="carve-diff">new</ins></li>
</ul>"#,
    ),
    (
        "a_description_lead_change_keeps_its_code_content",
        r":: t
: old

  ```
  x
    y
  ```
",
        r":: t
: new

  ```
  x
    y
  ```
",
        r#"<dl>
  <dt>t</dt>
  <dd>
    <p><del class="carve-diff">old</del><ins class="carve-diff">new</ins></p>
    <pre><code>x
  y
</code></pre>
  </dd>
</dl>"#,
    ),
    (
        "a_nested_item_keeps_its_code_content",
        r"- a

  - old

    ```
    x
      y
    ```
",
        r"- a

  - new

    ```
    x
      y
    ```
",
        r#"<ul>
  <li>a
    <ul>
      <li><del class="carve-diff">old</del><ins class="carve-diff">new</ins>
        <pre><code>x
  y
</code></pre>
      </li>
    </ul>
  </li>
</ul>"#,
    ),
    (
        "an_item_heading_has_no_section_wrapper",
        r"- a

  # H
",
        r"- b

  # H
",
        r#"<ul>
  <li><del class="carve-diff">a</del><ins class="carve-diff">b</ins>
    <h1 id="H">H</h1>
  </li>
</ul>"#,
    ),
    (
        "a_quote_heading_has_no_section_wrapper",
        r"> a
>
> # H
",
        r"> b
>
> # H
",
        r#"<blockquote>
  <p><del class="carve-diff">a</del><ins class="carve-diff">b</ins></p>
  <h1 id="H">H</h1>
</blockquote>"#,
    ),
    (
        "a_description_heading_has_no_section_wrapper",
        r":: t
: a

  # H
",
        r":: t
: b

  # H
",
        r#"<dl>
  <dt>t</dt>
  <dd>
    <p><del class="carve-diff">a</del><ins class="carve-diff">b</ins></p>
    <h1 id="H">H</h1>
  </dd>
</dl>"#,
    ),
];

#[test]
fn sibling_containers_keep_their_code_content() {
    for (name, before, after, expected) in SIBLINGS {
        assert_eq!(diff(before, after), *expected, "{name}");
    }
}
