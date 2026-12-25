//! Complete HTML pins for the 0.1.14 below-column fence matrix.
use carve::{RenderOptions, render};

// corpus 620-6 footnote in code
#[test]
fn compat01_fence_0() {
    assert_eq!(
        render(
            "- para\n%% c\n```\n- a\n  [^f]: t\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>- a\n  [^f]: t\n</code></pre>"
    );
}

// generated row 1/backticks-3/item/indented-footnote
#[test]
fn compat01_fence_1() {
    assert_eq!(
        render("- para\n```\n- a\n  [^f]: t\n", &RenderOptions::default()),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>- a\n  [^f]: t\n</code></pre>"
    );
}

// generated row 1/backticks-3/item/footnote
#[test]
fn compat01_fence_2() {
    assert_eq!(
        render("- para\n```\n- a\n[^f]: t\n", &RenderOptions::default()),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>- a\n[^f]: t\n</code></pre>"
    );
}

// generated row 1/backticks-3/item/link
#[test]
fn compat01_fence_3() {
    assert_eq!(
        render("- para\n```\n- a\n  [d]: /u\n", &RenderOptions::default()),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>- a\n  [d]: /u\n</code></pre>"
    );
}

// generated row 1/backticks-3/item/abbreviation
#[test]
fn compat01_fence_4() {
    assert_eq!(
        render("- para\n```\n- a\n  *[A]: x\n", &RenderOptions::default()),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>- a\n  *[A]: x\n</code></pre>"
    );
}

// generated row 1/backticks-3/paragraph/indented-footnote
#[test]
fn compat01_fence_5() {
    assert_eq!(
        render("- para\n```\na\n  [^f]: t\n", &RenderOptions::default()),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>a\n  [^f]: t\n</code></pre>"
    );
}

// generated row 1/backticks-3/paragraph/footnote
#[test]
fn compat01_fence_6() {
    assert_eq!(
        render("- para\n```\na\n[^f]: t\n", &RenderOptions::default()),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>a\n[^f]: t\n</code></pre>"
    );
}

// generated row 1/backticks-3/paragraph/link
#[test]
fn compat01_fence_7() {
    assert_eq!(
        render("- para\n```\na\n  [d]: /u\n", &RenderOptions::default()),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>a\n  [d]: /u\n</code></pre>"
    );
}

// generated row 1/backticks-3/paragraph/abbreviation
#[test]
fn compat01_fence_8() {
    assert_eq!(
        render("- para\n```\na\n  *[A]: x\n", &RenderOptions::default()),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>a\n  *[A]: x\n</code></pre>"
    );
}

// generated row 1/backticks-4/item/indented-footnote
#[test]
fn compat01_fence_9() {
    assert_eq!(
        render("- para\n````\n- a\n  [^f]: t\n", &RenderOptions::default()),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>- a\n  [^f]: t\n</code></pre>"
    );
}

// generated row 1/backticks-4/item/footnote
#[test]
fn compat01_fence_10() {
    assert_eq!(
        render("- para\n````\n- a\n[^f]: t\n", &RenderOptions::default()),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>- a\n[^f]: t\n</code></pre>"
    );
}

// generated row 1/backticks-4/item/link
#[test]
fn compat01_fence_11() {
    assert_eq!(
        render("- para\n````\n- a\n  [d]: /u\n", &RenderOptions::default()),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>- a\n  [d]: /u\n</code></pre>"
    );
}

// generated row 1/backticks-4/item/abbreviation
#[test]
fn compat01_fence_12() {
    assert_eq!(
        render("- para\n````\n- a\n  *[A]: x\n", &RenderOptions::default()),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>- a\n  *[A]: x\n</code></pre>"
    );
}

// generated row 1/backticks-4/paragraph/indented-footnote
#[test]
fn compat01_fence_13() {
    assert_eq!(
        render("- para\n````\na\n  [^f]: t\n", &RenderOptions::default()),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>a\n  [^f]: t\n</code></pre>"
    );
}

// generated row 1/backticks-4/paragraph/footnote
#[test]
fn compat01_fence_14() {
    assert_eq!(
        render("- para\n````\na\n[^f]: t\n", &RenderOptions::default()),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>a\n[^f]: t\n</code></pre>"
    );
}

// generated row 1/backticks-4/paragraph/link
#[test]
fn compat01_fence_15() {
    assert_eq!(
        render("- para\n````\na\n  [d]: /u\n", &RenderOptions::default()),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>a\n  [d]: /u\n</code></pre>"
    );
}

// generated row 1/backticks-4/paragraph/abbreviation
#[test]
fn compat01_fence_16() {
    assert_eq!(
        render("- para\n````\na\n  *[A]: x\n", &RenderOptions::default()),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>a\n  *[A]: x\n</code></pre>"
    );
}

// generated row 2/backticks-3/item/indented-footnote
#[test]
fn compat01_fence_17() {
    assert_eq!(
        render(
            "- para\n%% c\n```\n- a\n  [^f]: t\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>- a\n  [^f]: t\n</code></pre>"
    );
}

// generated row 2/backticks-3/item/footnote
#[test]
fn compat01_fence_18() {
    assert_eq!(
        render(
            "- para\n%% c\n```\n- a\n[^f]: t\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>- a\n[^f]: t\n</code></pre>"
    );
}

// generated row 2/backticks-3/item/link
#[test]
fn compat01_fence_19() {
    assert_eq!(
        render(
            "- para\n%% c\n```\n- a\n  [d]: /u\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>- a\n  [d]: /u\n</code></pre>"
    );
}

// generated row 2/backticks-3/item/abbreviation
#[test]
fn compat01_fence_20() {
    assert_eq!(
        render(
            "- para\n%% c\n```\n- a\n  *[A]: x\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>- a\n  *[A]: x\n</code></pre>"
    );
}

// generated row 2/backticks-3/paragraph/indented-footnote
#[test]
fn compat01_fence_21() {
    assert_eq!(
        render(
            "- para\n%% c\n```\na\n  [^f]: t\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>a\n  [^f]: t\n</code></pre>"
    );
}

// generated row 2/backticks-3/paragraph/footnote
#[test]
fn compat01_fence_22() {
    assert_eq!(
        render("- para\n%% c\n```\na\n[^f]: t\n", &RenderOptions::default()),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>a\n[^f]: t\n</code></pre>"
    );
}

// generated row 2/backticks-3/paragraph/link
#[test]
fn compat01_fence_23() {
    assert_eq!(
        render(
            "- para\n%% c\n```\na\n  [d]: /u\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>a\n  [d]: /u\n</code></pre>"
    );
}

// generated row 2/backticks-3/paragraph/abbreviation
#[test]
fn compat01_fence_24() {
    assert_eq!(
        render(
            "- para\n%% c\n```\na\n  *[A]: x\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>a\n  *[A]: x\n</code></pre>"
    );
}

// generated row 2/backticks-4/item/indented-footnote
#[test]
fn compat01_fence_25() {
    assert_eq!(
        render(
            "- para\n%% c\n````\n- a\n  [^f]: t\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>- a\n  [^f]: t\n</code></pre>"
    );
}

// generated row 2/backticks-4/item/footnote
#[test]
fn compat01_fence_26() {
    assert_eq!(
        render(
            "- para\n%% c\n````\n- a\n[^f]: t\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>- a\n[^f]: t\n</code></pre>"
    );
}

// generated row 2/backticks-4/item/link
#[test]
fn compat01_fence_27() {
    assert_eq!(
        render(
            "- para\n%% c\n````\n- a\n  [d]: /u\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>- a\n  [d]: /u\n</code></pre>"
    );
}

// generated row 2/backticks-4/item/abbreviation
#[test]
fn compat01_fence_28() {
    assert_eq!(
        render(
            "- para\n%% c\n````\n- a\n  *[A]: x\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>- a\n  *[A]: x\n</code></pre>"
    );
}

// generated row 2/backticks-4/paragraph/indented-footnote
#[test]
fn compat01_fence_29() {
    assert_eq!(
        render(
            "- para\n%% c\n````\na\n  [^f]: t\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>a\n  [^f]: t\n</code></pre>"
    );
}

// generated row 2/backticks-4/paragraph/footnote
#[test]
fn compat01_fence_30() {
    assert_eq!(
        render(
            "- para\n%% c\n````\na\n[^f]: t\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>a\n[^f]: t\n</code></pre>"
    );
}

// generated row 2/backticks-4/paragraph/link
#[test]
fn compat01_fence_31() {
    assert_eq!(
        render(
            "- para\n%% c\n````\na\n  [d]: /u\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>a\n  [d]: /u\n</code></pre>"
    );
}

// generated row 2/backticks-4/paragraph/abbreviation
#[test]
fn compat01_fence_32() {
    assert_eq!(
        render(
            "- para\n%% c\n````\na\n  *[A]: x\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>a\n  *[A]: x\n</code></pre>"
    );
}

// generated row 3/backticks-3/item/indented-footnote
#[test]
fn compat01_fence_33() {
    assert_eq!(
        render(
            "- para\n%%%\nx\n%%%\n```\n- a\n  [^f]: t\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>- a\n  [^f]: t\n</code></pre>"
    );
}

// generated row 3/backticks-3/item/footnote
#[test]
fn compat01_fence_34() {
    assert_eq!(
        render(
            "- para\n%%%\nx\n%%%\n```\n- a\n[^f]: t\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>- a\n[^f]: t\n</code></pre>"
    );
}

// generated row 3/backticks-3/item/link
#[test]
fn compat01_fence_35() {
    assert_eq!(
        render(
            "- para\n%%%\nx\n%%%\n```\n- a\n  [d]: /u\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>- a\n  [d]: /u\n</code></pre>"
    );
}

// generated row 3/backticks-3/item/abbreviation
#[test]
fn compat01_fence_36() {
    assert_eq!(
        render(
            "- para\n%%%\nx\n%%%\n```\n- a\n  *[A]: x\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>- a\n  *[A]: x\n</code></pre>"
    );
}

// generated row 3/backticks-3/paragraph/indented-footnote
#[test]
fn compat01_fence_37() {
    assert_eq!(
        render(
            "- para\n%%%\nx\n%%%\n```\na\n  [^f]: t\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>a\n  [^f]: t\n</code></pre>"
    );
}

// generated row 3/backticks-3/paragraph/footnote
#[test]
fn compat01_fence_38() {
    assert_eq!(
        render(
            "- para\n%%%\nx\n%%%\n```\na\n[^f]: t\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>a\n[^f]: t\n</code></pre>"
    );
}

// generated row 3/backticks-3/paragraph/link
#[test]
fn compat01_fence_39() {
    assert_eq!(
        render(
            "- para\n%%%\nx\n%%%\n```\na\n  [d]: /u\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>a\n  [d]: /u\n</code></pre>"
    );
}

// generated row 3/backticks-3/paragraph/abbreviation
#[test]
fn compat01_fence_40() {
    assert_eq!(
        render(
            "- para\n%%%\nx\n%%%\n```\na\n  *[A]: x\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>a\n  *[A]: x\n</code></pre>"
    );
}

// generated row 3/backticks-4/item/indented-footnote
#[test]
fn compat01_fence_41() {
    assert_eq!(
        render(
            "- para\n%%%\nx\n%%%\n````\n- a\n  [^f]: t\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>- a\n  [^f]: t\n</code></pre>"
    );
}

// generated row 3/backticks-4/item/footnote
#[test]
fn compat01_fence_42() {
    assert_eq!(
        render(
            "- para\n%%%\nx\n%%%\n````\n- a\n[^f]: t\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>- a\n[^f]: t\n</code></pre>"
    );
}

// generated row 3/backticks-4/item/link
#[test]
fn compat01_fence_43() {
    assert_eq!(
        render(
            "- para\n%%%\nx\n%%%\n````\n- a\n  [d]: /u\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>- a\n  [d]: /u\n</code></pre>"
    );
}

// generated row 3/backticks-4/item/abbreviation
#[test]
fn compat01_fence_44() {
    assert_eq!(
        render(
            "- para\n%%%\nx\n%%%\n````\n- a\n  *[A]: x\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>- a\n  *[A]: x\n</code></pre>"
    );
}

// generated row 3/backticks-4/paragraph/indented-footnote
#[test]
fn compat01_fence_45() {
    assert_eq!(
        render(
            "- para\n%%%\nx\n%%%\n````\na\n  [^f]: t\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>a\n  [^f]: t\n</code></pre>"
    );
}

// generated row 3/backticks-4/paragraph/footnote
#[test]
fn compat01_fence_46() {
    assert_eq!(
        render(
            "- para\n%%%\nx\n%%%\n````\na\n[^f]: t\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>a\n[^f]: t\n</code></pre>"
    );
}

// generated row 3/backticks-4/paragraph/link
#[test]
fn compat01_fence_47() {
    assert_eq!(
        render(
            "- para\n%%%\nx\n%%%\n````\na\n  [d]: /u\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>a\n  [d]: /u\n</code></pre>"
    );
}

// generated row 3/backticks-4/paragraph/abbreviation
#[test]
fn compat01_fence_48() {
    assert_eq!(
        render(
            "- para\n%%%\nx\n%%%\n````\na\n  *[A]: x\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>para</li>\n</ul>\n<pre><code>a\n  *[A]: x\n</code></pre>"
    );
}
