//! Complete HTML pins for preserved comment and sibling-list rows.
use carve::{RenderOptions, render};

// Tagged 0.1.14 sibling-comment row 0: exact HTML.
#[test]
fn compat01_comment_sibling_0() {
    assert_eq!(
        render("- x\n   - # h\n%% c\n- tail\n", &RenderOptions::default()),
        "<ul>\n  <li>x\n    <ul>\n      <li>\n        <h1 id=\"h\">h</h1>\n      </li>\n    </ul>\n  </li>\n  <li>tail</li>\n</ul>"
    );
}

// Tagged 0.1.14 sibling-comment row 1: exact HTML.
#[test]
fn compat01_comment_sibling_1() {
    assert_eq!(
        render("1. x\n   - # h\n%% c\n2. tail\n", &RenderOptions::default()),
        "<ol>\n  <li>x\n    <ul>\n      <li>\n        <h1 id=\"h\">h</h1>\n      </li>\n    </ul>\n  </li>\n  <li>tail</li>\n</ol>"
    );
}

// Tagged 0.1.14 sibling-comment row 2: exact HTML.
#[test]
fn compat01_comment_sibling_2() {
    assert_eq!(
        render("- x\n   - ---\n%% c\n- tail\n", &RenderOptions::default()),
        "<ul>\n  <li>x\n    <ul>\n      <li>—</li>\n    </ul>\n  </li>\n  <li>tail</li>\n</ul>"
    );
}

// Tagged 0.1.14 sibling-comment row 3: exact HTML.
#[test]
fn compat01_comment_sibling_3() {
    assert_eq!(
        render("1. x\n   - ---\n%% c\n2. tail\n", &RenderOptions::default()),
        "<ol>\n  <li>x\n    <ul>\n      <li>—</li>\n    </ul>\n  </li>\n  <li>tail</li>\n</ol>"
    );
}

// Tagged 0.1.14 sibling-comment row 4: exact HTML.
#[test]
fn compat01_comment_sibling_4() {
    assert_eq!(
        render("- x\n   - | a |\n%% c\n- tail\n", &RenderOptions::default()),
        "<ul>\n  <li>x\n    <ul>\n      <li>\n        <table>\n          <tbody>\n            <tr><td>a</td></tr>\n          </tbody>\n        </table>\n      </li>\n    </ul>\n  </li>\n  <li>tail</li>\n</ul>"
    );
}

// Tagged 0.1.14 sibling-comment row 5: exact HTML.
#[test]
fn compat01_comment_sibling_5() {
    assert_eq!(
        render(
            "1. x\n   - | a |\n%% c\n2. tail\n",
            &RenderOptions::default()
        ),
        "<ol>\n  <li>x\n    <ul>\n      <li>\n        <table>\n          <tbody>\n            <tr><td>a</td></tr>\n          </tbody>\n        </table>\n      </li>\n    </ul>\n  </li>\n  <li>tail</li>\n</ol>"
    );
}

// Tagged 0.1.14 sibling-comment row 6: exact HTML.
#[test]
fn compat01_comment_sibling_6() {
    assert_eq!(
        render(
            "- x\n   - ```\n    x\n    ```\n%% c\n- tail\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>x\n    <ul>\n      <li>\n        <pre><code>x\n</code></pre>\n      </li>\n    </ul>\n  </li>\n  <li>tail</li>\n</ul>"
    );
}

// Tagged 0.1.14 sibling-comment row 7: exact HTML.
#[test]
fn compat01_comment_sibling_7() {
    assert_eq!(
        render(
            "1. x\n   - ```\n    x\n    ```\n%% c\n2. tail\n",
            &RenderOptions::default()
        ),
        "<ol>\n  <li>x\n    <ul>\n      <li>\n        <pre><code>x\n</code></pre>\n      </li>\n    </ul>\n  </li>\n  <li>tail</li>\n</ol>"
    );
}

// Tagged 0.1.14 sibling-comment row 8: exact HTML.
#[test]
fn compat01_comment_sibling_8() {
    assert_eq!(
        render(
            "- head\n\n    ```\n    %%%\n    ```\n    %%%\n    zpay\n%%%\n\n  tail\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>head\n    <pre><code>%%%\n</code></pre>\n    <p>tail</p>\n  </li>\n</ul>"
    );
}

// Tagged 0.1.14 sibling-comment row 9: exact HTML.
#[test]
fn compat01_comment_sibling_9() {
    assert_eq!(
        render(
            "- head\n\n    ```\n    %%%\n    ```\n\n    %%%\n    zpay\n%%%\n\n  tail\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>head\n    <pre><code>%%%\n</code></pre>\n    <p>tail</p>\n  </li>\n</ul>"
    );
}

// Tagged 0.1.14 sibling-comment row 10: exact HTML.
#[test]
fn compat01_comment_sibling_10() {
    assert_eq!(
        render(
            "- head\n\n    ```\n    x\n    ```\n    %%%\n    zpay\n%%%\n\n  tail\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>head\n    <pre><code>x\n</code></pre>\n    <p>tail</p>\n  </li>\n</ul>"
    );
}

// Tagged 0.1.14 sibling-comment row 11: exact HTML.
#[test]
fn compat01_comment_sibling_11() {
    assert_eq!(
        render(
            "- head\n\n    ```\n    x\n    ```\n\n    %%%\n    zpay\n%%%\n\n  tail\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>head\n    <pre><code>x\n</code></pre>\n    <p>tail</p>\n  </li>\n</ul>"
    );
}

// Tagged 0.1.14 sibling-comment row 12: exact HTML.
#[test]
fn compat01_comment_sibling_12() {
    assert_eq!(
        render(
            "- head\n\n    ```\n    x\n    y\n    ```\n    %%%\n    zpay\n%%%\n\n  tail\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>head\n    <pre><code>x\ny\n</code></pre>\n    <p>tail</p>\n  </li>\n</ul>"
    );
}

// Tagged 0.1.14 sibling-comment row 13: exact HTML.
#[test]
fn compat01_comment_sibling_13() {
    assert_eq!(
        render(
            "- head\n\n    ```\n    x\n    y\n    ```\n\n    %%%\n    zpay\n%%%\n\n  tail\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>head\n    <pre><code>x\ny\n</code></pre>\n    <p>tail</p>\n  </li>\n</ul>"
    );
}

// Tagged 0.1.14 sibling-comment row 14: exact HTML.
#[test]
fn compat01_comment_sibling_14() {
    assert_eq!(
        render(
            "- head\n\n    ```\n    \n    ```\n    %%%\n    zpay\n%%%\n\n  tail\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>head\n    <pre><code>\n</code></pre>\n    <p>tail</p>\n  </li>\n</ul>"
    );
}

// Tagged 0.1.14 sibling-comment row 15: exact HTML.
#[test]
fn compat01_comment_sibling_15() {
    assert_eq!(
        render(
            "- head\n\n    ```\n    \n    ```\n\n    %%%\n    zpay\n%%%\n\n  tail\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>head\n    <pre><code>\n</code></pre>\n    <p>tail</p>\n  </li>\n</ul>"
    );
}
