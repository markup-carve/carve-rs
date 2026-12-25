//! Complete HTML pins for preserved nested closed-block rows.
use carve::{RenderOptions, render};

// Tagged 0.1.14 nested closed-block row ticket.
#[test]
fn compat01_nested_ticket() {
    assert_eq!(
        render("- - ```\n    ```\nx\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <ul>\n      <li>\n        <pre><code></code></pre>\n      </li>\n    </ul>\n  </li>\n</ul>\n<p>x</p>"
    );
}

// Tagged 0.1.14 nested closed-block row fence_line_bare.
#[test]
fn compat01_nested_fence_line_bare() {
    assert_eq!(
        render("- - ```\n    ```\n```\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <ul>\n      <li>\n        <pre><code></code></pre>\n      </li>\n    </ul>\n  </li>\n</ul>\n<pre><code></code></pre>"
    );
}

// Tagged 0.1.14 nested closed-block row fence_line_lang.
#[test]
fn compat01_nested_fence_line_lang() {
    assert_eq!(
        render("- - ```\n    ```\n```rust\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <ul>\n      <li>\n        <pre><code></code></pre>\n      </li>\n    </ul>\n  </li>\n</ul>\n<pre><code class=\"language-rust\"></code></pre>"
    );
}

// Tagged 0.1.14 nested closed-block row three_levels.
#[test]
fn compat01_nested_three_levels() {
    assert_eq!(
        render("- - - ```\n      ```\nx\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <ul>\n      <li>\n        <ul>\n          <li>\n            <pre><code></code></pre>\n          </li>\n        </ul>\n      </li>\n    </ul>\n  </li>\n</ul>\n<p>x</p>"
    );
}

// Tagged 0.1.14 nested closed-block row fence_line_then_text.
#[test]
fn compat01_nested_fence_line_then_text() {
    assert_eq!(
        render("- - ```\n    ```\n```rust\nx\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <ul>\n      <li>\n        <pre><code></code></pre>\n      </li>\n    </ul>\n  </li>\n</ul>\n<pre><code class=\"language-rust\">x\n</code></pre>"
    );
}

// Tagged 0.1.14 nested closed-block row ctrl_heading.
#[test]
fn compat01_nested_ctrl_heading() {
    assert_eq!(
        render("- - # h\nx\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <ul>\n      <li>\n        <h1 id=\"h\">h</h1>\n      </li>\n    </ul>\n  </li>\n</ul>\n<p>x</p>"
    );
}

// Tagged 0.1.14 nested closed-block row ctrl_table.
#[test]
fn compat01_nested_ctrl_table() {
    assert_eq!(
        render("- - | a |\nx\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <ul>\n      <li>\n        <table>\n          <tbody>\n            <tr><td>a</td></tr>\n          </tbody>\n        </table>\n      </li>\n    </ul>\n  </li>\n</ul>\n<p>x</p>"
    );
}

// Tagged 0.1.14 nested closed-block row ctrl_comment.
#[test]
fn compat01_nested_ctrl_comment() {
    assert_eq!(
        render("- - %% c\nx\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <ul>\n      <li></li>\n    </ul>\n  </li>\n</ul>\n<p>x</p>"
    );
}

// Tagged 0.1.14 nested closed-block row ctrl_closer_ahead.
#[test]
fn compat01_nested_ctrl_closer_ahead() {
    assert_eq!(
        render("- - ```\n    ```\n```\n```\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <ul>\n      <li>\n        <pre><code></code></pre>\n      </li>\n    </ul>\n  </li>\n</ul>\n<pre><code></code></pre>"
    );
}

// Tagged 0.1.14 nested closed-block row ctrl_blank_ends_it.
#[test]
fn compat01_nested_ctrl_blank_ends_it() {
    assert_eq!(
        render("- - ```\n    ```\n\nx\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <ul>\n      <li>\n        <pre><code></code></pre>\n      </li>\n    </ul>\n  </li>\n</ul>\n<p>x</p>"
    );
}

// Tagged 0.1.14 nested closed-block row ctrl_marker_below.
#[test]
fn compat01_nested_ctrl_marker_below() {
    assert_eq!(
        render("- - ```\n    ```\n- y\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <ul>\n      <li>\n        <pre><code></code></pre>\n      </li>\n    </ul>\n  </li>\n  <li>y</li>\n</ul>"
    );
}

// Tagged 0.1.14 nested closed-block row ctrl_single_level.
#[test]
fn compat01_nested_ctrl_single_level() {
    assert_eq!(
        render("- ```\n  ```\nx\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <pre><code></code></pre>\n  </li>\n</ul>\n<p>x</p>"
    );
}

// Tagged 0.1.14 nested closed-block row ctrl_document.
#[test]
fn compat01_nested_ctrl_document() {
    assert_eq!(
        render("```\n```\nx\n", &RenderOptions::default()),
        "<pre><code></code></pre>\n<p>x</p>"
    );
}

// Tagged 0.1.14 nested closed-block row ctrl_open_paragraph.
#[test]
fn compat01_nested_ctrl_open_paragraph() {
    assert_eq!(
        render("- - p\nx\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <ul>\n      <li>p\nx</li>\n    </ul>\n  </li>\n</ul>"
    );
}

// Tagged 0.1.14 nested closed-block row ctrl_quote.
#[test]
fn compat01_nested_ctrl_quote() {
    assert_eq!(
        render("- - > q\nx\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <ul>\n      <li>\n        <blockquote><p>q\nx</p></blockquote>\n      </li>\n    </ul>\n  </li>\n</ul>"
    );
}

// Tagged 0.1.14 nested closed-block row ctrl_fence_not_on_the_lead.
#[test]
fn compat01_nested_ctrl_fence_not_on_the_lead() {
    assert_eq!(
        render(
            "- - b\n  %% c\n    ```\ntail\n    ```\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>\n    <ul>\n      <li>b\n        <pre><code></code></pre>\n      </li>\n    </ul>\n  </li>\n</ul>\n<p>tail</p>\n<pre><code></code></pre>"
    );
}

// Tagged 0.1.14 nested closed-block row body_fence_lang.
#[test]
fn compat01_nested_body_fence_lang() {
    assert_eq!(
        render(
            ":: t\n: - ```\n    ```\n```rust\n",
            &RenderOptions::default()
        ),
        "<dl>\n  <dt>t</dt>\n  <dd>\n    <ul>\n      <li>\n        <pre><code></code></pre>\n      </li>\n    </ul>\n  </dd>\n</dl>\n<pre><code class=\"language-rust\"></code></pre>"
    );
}
