//! carve#7873, C2-B-242, C2-B-245, C2-B-248: an open fence or comment body does not take a
//! column-0 plus its host does not own, so the plus takes effect as a blank body line.
use carve::api::{Carve, FormatOptions};
use carve::{RenderOptions, render};

#[test]
fn column_zero_plus_keeps_an_open_body_in_its_host() {
    let carve = Carve::new();
    let opts = FormatOptions::default();
    for (input, plus_free, formatted) in [
        (
            "- ```\n  x\n+\ny\n",
            "- ```\n  x\n\n  y\n",
            "- ```\n  x\n\n  y\n  ```\n",
        ),
        (
            "> ```\n> x\n+\ny\n",
            "> ```\n> x\n>\n> y\n",
            "> ```\n> x\n>\n> y\n> ```\n",
        ),
        (
            "- %%%\n  x\n+\ny\n",
            "- %%%\n  x\n\n  y\n",
            "- %%%\n  x\n\n  y\n  %%%\n",
        ),
        (
            "- a\n  - ```\n    x\n+\ny\n",
            "- a\n  - ```\n    x\n\n    y\n",
            "- a\n  - ```\n    x\n\n    y\n    ```\n",
        ),
    ] {
        let html = render(input, &RenderOptions::default());
        assert_eq!(
            html,
            render(plus_free, &RenderOptions::default()),
            "{input:?}"
        );
        assert_eq!(carve.format(input, &opts).unwrap(), formatted, "{input:?}");
    }
}

#[test]
fn an_open_body_stays_in_the_region() {
    for (input, plus_free) in [
        ("- ::: |\n+\ny\n", "- ::: |\n\n  y\n"),
        (
            "- a\n+\n::: |\nb\n\nc\n:::\n",
            "- a\n\n  ::: |\n  b\n\n  c\n  :::\n",
        ),
        (
            "10. ::: |\n+\t\n> q\n\n```\nz\n",
            "10. ::: |\n\n    > q\n\n    ```\n    z\n",
        ),
    ] {
        let html = render(input, &RenderOptions::default());
        assert_eq!(
            html,
            render(plus_free, &RenderOptions::default()),
            "{input:?}"
        );
    }
}

#[test]
fn an_open_line_block_takes_the_plus_as_a_lazy_line() {
    let html = render("- ::: |\n  a\n+\nb\n", &RenderOptions::default());
    assert!(html.contains("a<br>\n+<br>\nb"), "{html}");
}

#[test]
fn a_skipped_comment_line_before_an_indented_line_refuses_the_plus() {
    // C2-B-243, C2-B-244: the comment-only line does not settle the plus; the indented line refuses it.
    let html = render("- ```\n  x\n+\n%% raw\n  y\n", &RenderOptions::default());
    assert!(html.contains("<p>+\ny</p>"), "{html}");
}
