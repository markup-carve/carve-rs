//! Complete source, formatted source, and HTML pins for preserved closed-fence rows.
use carve::api::{Carve, FormatOptions};
use carve::{RenderOptions, render};

fn check(source: &str, expected_html: &str, expected_formatted: &str) {
    let formatter = Carve::new();
    let formatted = formatter
        .format(source, &FormatOptions::default())
        .expect("fmt");
    assert_eq!(render(source, &RenderOptions::default()), expected_html);
    assert_eq!(formatted, expected_formatted);
    assert_eq!(render(&formatted, &RenderOptions::default()), expected_html);
    assert_eq!(
        formatter
            .format(&formatted, &FormatOptions::default())
            .expect("refmt"),
        formatted
    );
}

// list_closed_text: exact output and formatting for the 0.1.14 assertion input.
#[test]
fn compat01_closed_list_closed_text() {
    check(
        "- - ```\n    ```\nx\n",
        "<ul>\n  <li>\n    <ul>\n      <li>\n        <pre><code></code></pre>\n      </li>\n    </ul>\n  </li>\n</ul>\n<p>x</p>",
        "- - ```\n    ```\n\nx\n",
    );
}

// list_closed_fence: exact output and formatting for the 0.1.14 assertion input.
#[test]
fn compat01_closed_list_closed_fence() {
    check(
        "- - ```\n    ```\n```\n",
        "<ul>\n  <li>\n    <ul>\n      <li>\n        <pre><code></code></pre>\n      </li>\n    </ul>\n  </li>\n</ul>\n<pre><code></code></pre>",
        "- - ```\n    ```\n\n```\n```\n",
    );
}

// list_unfinished: exact output and formatting for the 0.1.14 assertion input.
#[test]
fn compat01_closed_list_unfinished() {
    check(
        "- - ```\n    x\n",
        "<ul>\n  <li>\n    <ul>\n      <li>\n        <pre><code>x\n</code></pre>\n      </li>\n    </ul>\n  </li>\n</ul>",
        "- - ```\n    x\n    ```\n",
    );
}

// description_closed_text: exact output and formatting for the 0.1.14 assertion input.
#[test]
fn compat01_closed_description_closed_text() {
    check(
        ":: t\n: - - ```\n      ```\nx\n",
        "<dl>\n  <dt>t</dt>\n  <dd>\n    <ul>\n      <li>\n        <ul>\n          <li>\n            <pre><code></code></pre>\n          </li>\n        </ul>\n      </li>\n    </ul>\n  </dd>\n</dl>\n<p>x</p>",
        ":: t\n: - - ```\n      ```\n\nx\n",
    );
}

// description_closed_fence: exact output and formatting for the 0.1.14 assertion input.
#[test]
fn compat01_closed_description_closed_fence() {
    check(
        ":: t\n: - - ```\n      ```\n```\n",
        "<dl>\n  <dt>t</dt>\n  <dd>\n    <ul>\n      <li>\n        <ul>\n          <li>\n            <pre><code></code></pre>\n          </li>\n        </ul>\n      </li>\n    </ul>\n  </dd>\n</dl>\n<pre><code></code></pre>",
        ":: t\n: - - ```\n      ```\n\n```\n```\n",
    );
}

// description_unfinished: exact output and formatting for the 0.1.14 assertion input.
#[test]
fn compat01_closed_description_unfinished() {
    check(
        ":: t\n: - - ```\n      x\n",
        "<dl>\n  <dt>t</dt>\n  <dd>\n    <ul>\n      <li>\n        <ul>\n          <li>\n            <pre><code>x\n</code></pre>\n          </li>\n        </ul>\n      </li>\n    </ul>\n  </dd>\n</dl>",
        ":: t\n: - - ```\n      x\n      ```\n",
    );
}
