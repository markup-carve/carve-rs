//! Complete HTML pins for 0.1.14 task leads across states.
use carve::{RenderOptions, render};

// unchecked task with paragraph: checkbox on li opener
#[test]
fn compat01_task_0() {
    assert_eq!(
        render("- [ ] a\n", &RenderOptions::default()),
        "<ul class=\"task-list\">\n  <li class=\"task\" style=\"list-style: none\"><input type=\"checkbox\" disabled aria-label=\"a\"> a</li>\n</ul>"
    );
}

// unchecked task with quote: checkbox on li opener
#[test]
fn compat01_task_1() {
    assert_eq!(
        render("- [ ] > q\n", &RenderOptions::default()),
        "<ul class=\"task-list\">\n  <li class=\"task\" style=\"list-style: none\"><input type=\"checkbox\" disabled aria-label=\"q\"> \n    <blockquote><p>q</p></blockquote>\n  </li>\n</ul>"
    );
}

// unchecked task with heading: checkbox on li opener
#[test]
fn compat01_task_2() {
    assert_eq!(
        render("- [ ] # h\n", &RenderOptions::default()),
        "<ul class=\"task-list\">\n  <li class=\"task\" style=\"list-style: none\"><input type=\"checkbox\" disabled aria-label=\"h\"> \n    <h1 id=\"h\">h</h1>\n  </li>\n</ul>"
    );
}

// unchecked task with thematic break: checkbox on li opener
#[test]
fn compat01_task_3() {
    assert_eq!(
        render("- [ ] ---\n", &RenderOptions::default()),
        "<ul class=\"task-list\">\n  <li class=\"task\" style=\"list-style: none\"><input type=\"checkbox\" disabled aria-label=\"—\"> —</li>\n</ul>"
    );
}

// unchecked task with table row: checkbox on li opener
#[test]
fn compat01_task_4() {
    assert_eq!(
        render("- [ ] | a |\n", &RenderOptions::default()),
        "<ul class=\"task-list\">\n  <li class=\"task\" style=\"list-style: none\"><input type=\"checkbox\" disabled aria-label=\"a\"> \n    <table>\n      <tbody>\n        <tr><td>a</td></tr>\n      </tbody>\n    </table>\n  </li>\n</ul>"
    );
}

// unchecked task with sublist: checkbox on li opener
#[test]
fn compat01_task_5() {
    assert_eq!(
        render("- [ ] - inner\n", &RenderOptions::default()),
        "<ul class=\"task-list\">\n  <li class=\"task\" style=\"list-style: none\"><input type=\"checkbox\" disabled aria-label=\"inner\"> \n    <ul>\n      <li>inner</li>\n    </ul>\n  </li>\n</ul>"
    );
}

// unchecked task with code fence: checkbox on li opener
#[test]
fn compat01_task_6() {
    assert_eq!(
        render("- [ ] ```js\n  x\n  ```\n", &RenderOptions::default()),
        "<ul class=\"task-list\">\n  <li class=\"task\" style=\"list-style: none\"><input type=\"checkbox\" disabled aria-label=\"Task\"> \n    <pre><code class=\"language-js\">x\n</code></pre>\n  </li>\n</ul>"
    );
}

// unchecked task with div: checkbox on li opener
#[test]
fn compat01_task_7() {
    assert_eq!(
        render("- [ ] ::: note\n  b\n  :::\n", &RenderOptions::default()),
        "<ul class=\"task-list\">\n  <li class=\"task\" style=\"list-style: none\"><input type=\"checkbox\" disabled aria-label=\"b\"> \n    <aside class=\"admonition note\" aria-label=\"Note\">\n      <p>b</p>\n    </aside>\n  </li>\n</ul>"
    );
}

// checked task with paragraph: checkbox on li opener
#[test]
fn compat01_task_8() {
    assert_eq!(
        render("- [x] a\n", &RenderOptions::default()),
        "<ul class=\"task-list\">\n  <li data-task-state=\"x\" class=\"task\" style=\"list-style: none\"><input type=\"checkbox\" checked disabled aria-label=\"a\"> a</li>\n</ul>"
    );
}

// checked task with quote: checkbox on li opener
#[test]
fn compat01_task_9() {
    assert_eq!(
        render("- [x] > q\n", &RenderOptions::default()),
        "<ul class=\"task-list\">\n  <li data-task-state=\"x\" class=\"task\" style=\"list-style: none\"><input type=\"checkbox\" checked disabled aria-label=\"q\"> \n    <blockquote><p>q</p></blockquote>\n  </li>\n</ul>"
    );
}

// checked task with heading: checkbox on li opener
#[test]
fn compat01_task_10() {
    assert_eq!(
        render("- [x] # h\n", &RenderOptions::default()),
        "<ul class=\"task-list\">\n  <li data-task-state=\"x\" class=\"task\" style=\"list-style: none\"><input type=\"checkbox\" checked disabled aria-label=\"h\"> \n    <h1 id=\"h\">h</h1>\n  </li>\n</ul>"
    );
}

// checked task with thematic break: checkbox on li opener
#[test]
fn compat01_task_11() {
    assert_eq!(
        render("- [x] ---\n", &RenderOptions::default()),
        "<ul class=\"task-list\">\n  <li data-task-state=\"x\" class=\"task\" style=\"list-style: none\"><input type=\"checkbox\" checked disabled aria-label=\"—\"> —</li>\n</ul>"
    );
}

// checked task with table row: checkbox on li opener
#[test]
fn compat01_task_12() {
    assert_eq!(
        render("- [x] | a |\n", &RenderOptions::default()),
        "<ul class=\"task-list\">\n  <li data-task-state=\"x\" class=\"task\" style=\"list-style: none\"><input type=\"checkbox\" checked disabled aria-label=\"a\"> \n    <table>\n      <tbody>\n        <tr><td>a</td></tr>\n      </tbody>\n    </table>\n  </li>\n</ul>"
    );
}

// checked task with sublist: checkbox on li opener
#[test]
fn compat01_task_13() {
    assert_eq!(
        render("- [x] - inner\n", &RenderOptions::default()),
        "<ul class=\"task-list\">\n  <li data-task-state=\"x\" class=\"task\" style=\"list-style: none\"><input type=\"checkbox\" checked disabled aria-label=\"inner\"> \n    <ul>\n      <li>inner</li>\n    </ul>\n  </li>\n</ul>"
    );
}

// checked task with code fence: checkbox on li opener
#[test]
fn compat01_task_14() {
    assert_eq!(
        render("- [x] ```js\n  x\n  ```\n", &RenderOptions::default()),
        "<ul class=\"task-list\">\n  <li data-task-state=\"x\" class=\"task\" style=\"list-style: none\"><input type=\"checkbox\" checked disabled aria-label=\"Task\"> \n    <pre><code class=\"language-js\">x\n</code></pre>\n  </li>\n</ul>"
    );
}

// checked task with div: checkbox on li opener
#[test]
fn compat01_task_15() {
    assert_eq!(
        render("- [x] ::: note\n  b\n  :::\n", &RenderOptions::default()),
        "<ul class=\"task-list\">\n  <li data-task-state=\"x\" class=\"task\" style=\"list-style: none\"><input type=\"checkbox\" checked disabled aria-label=\"b\"> \n    <aside class=\"admonition note\" aria-label=\"Note\">\n      <p>b</p>\n    </aside>\n  </li>\n</ul>"
    );
}

// unchecked task with comment-only content: complete HTML of a comment-only or plain item.
#[test]
fn compat01_task_16() {
    assert_eq!(
        render("- [ ] %% c\n", &RenderOptions::default()),
        "<ul class=\"task-list\">\n  <li class=\"task\" style=\"list-style: none\"><input type=\"checkbox\" disabled aria-label=\"Task\"> </li>\n</ul>"
    );
}

// checked task with comment-only content: complete HTML of a comment-only or plain item.
#[test]
fn compat01_task_17() {
    assert_eq!(
        render("- [x] %% c\n", &RenderOptions::default()),
        "<ul class=\"task-list\">\n  <li data-task-state=\"x\" class=\"task\" style=\"list-style: none\"><input type=\"checkbox\" checked disabled aria-label=\"Task\"> </li>\n</ul>"
    );
}

// plain quote item: complete HTML of a comment-only or plain item.
#[test]
fn compat01_task_18() {
    assert_eq!(
        render("- > q\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <blockquote><p>q</p></blockquote>\n  </li>\n</ul>"
    );
}

// plain paragraph item: complete HTML of a comment-only or plain item.
#[test]
fn compat01_task_19() {
    assert_eq!(
        render("- a\n", &RenderOptions::default()),
        "<ul>\n  <li>a</li>\n</ul>"
    );
}
