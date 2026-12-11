//! renderDiff cases for list items and descriptions holding blocks (carve#7966, #7954, #7965).

use carve::api::{self, RenderOptions};

fn diff(before: &str, after: &str) -> String {
    let opts = RenderOptions::default();
    let old = api::parse(before, &opts.parse_options()).unwrap();
    let next = api::parse(after, &opts.parse_options()).unwrap();
    api::render_diff(&old, &next, &opts).unwrap()
}

#[test]
fn items_and_descriptions_holding_blocks_keep_render_layout() {
    let rows = [
        (
            "DR-017",
            "- old\n\n  ```\n  x\n    y\n  ```\n",
            "- new\n\n  ```\n  x\n    y\n  ```\n",
            "<ul>\n  <li><del class=\"carve-diff\">old</del><ins class=\"carve-diff\">new</ins>\n    <pre><code>x\n  y\n</code></pre>\n  </li>\n</ul>",
        ),
        (
            "DR-019",
            ":: t\n: d\n\n  ```\n  x\n    y\n  ```\n",
            ":: t\n: d\n\n  ```\n  x\n    y\n  z\n  ```\n",
            "<dl>\n  <dt>t</dt>\n  <dd>\n    <p>d</p>\n    <del class=\"carve-diff\">\n      <pre><code>x\n  y\n</code></pre>\n    </del>\n    <ins class=\"carve-diff\">\n      <pre><code>x\n  y\nz\n</code></pre>\n    </ins>\n  </dd>\n</dl>",
        ),
        (
            "DR-026",
            "- ```\n  x\n  ```\n",
            "- new\n\n  ```\n  x\n  ```\n",
            "<ul>\n  <li><ins class=\"carve-diff\">new</ins>\n    <pre><code>x\n</code></pre>\n  </li>\n</ul>",
        ),
        (
            "DR-027",
            "- ```\n  old\n  ```\n\n  tail\n",
            "- new\n\n  tail\n",
            "<ul>\n  <li><ins class=\"carve-diff\">new</ins>\n    <del class=\"carve-diff\">\n      <pre><code>old\n</code></pre>\n    </del>\n    <p>tail</p>\n  </li>\n</ul>",
        ),
        (
            "DR-028",
            "- [ ] ```\n      old\n      ```\n\n      - a\n",
            "- [ ] ```\n      old\n      ```\n",
            "<ul class=\"task-list\">\n  <li class=\"task\" style=\"list-style: none\"><input type=\"checkbox\" disabled aria-label=\"Task\"> \n    <pre><code>old\n</code></pre>\n    <del class=\"carve-diff\">\n      <ul>\n        <li>a</li>\n      </ul>\n    </del>\n  </li>\n</ul>",
        ),
        (
            "DR-029",
            "- a\n",
            "- a\n\n  # h\n",
            "<ul>\n  <li>a\n    <ins class=\"carve-diff\">\n      <h1 id=\"h\">h</h1>\n    </ins>\n  </li>\n</ul>",
        ),
        (
            "DR-030",
            "- [ ] old\n",
            "- [ ] {.c}\n      new\n",
            "<ul class=\"task-list\">\n  <li class=\"task\" style=\"list-style: none\"><input type=\"checkbox\" disabled aria-label=\"new\"> <p class=\"c\"><del class=\"carve-diff\">old</del><ins class=\"carve-diff\">new</ins></p></li>\n</ul>",
        ),
        (
            "DR-031",
            "- a\n",
            "- a\n- [ ] new\n\n  ```\n  x\n  ```\n",
            "<ul class=\"task-list\">\n  <li>a</li>\n  <li class=\"task\" style=\"list-style: none\"><ins class=\"carve-diff\"><input type=\"checkbox\" disabled aria-label=\"new\"> new</ins>\n    <ins class=\"carve-diff\">\n      <pre><code>x\n</code></pre>\n    </ins>\n  </li>\n</ul>",
        ),
        (
            "DR-032",
            "- a\n- old\n\n  - b\n",
            "- a\n",
            "<ul>\n  <li>a</li>\n  <li><del class=\"carve-diff\">old</del>\n    <del class=\"carve-diff\">\n      <ul>\n        <li>b</li>\n      </ul>\n    </del>\n  </li>\n</ul>",
        ),
        (
            "DR-033",
            "- a\n- ```\n  x\n  ```\n",
            "- a\n",
            "<ul>\n  <li>a</li>\n  <li>\n    <del class=\"carve-diff\">\n      <pre><code>x\n</code></pre>\n    </del>\n  </li>\n</ul>",
        ),
        (
            "DR-034",
            "- a\n",
            "- a\n- [ ] ```\n      x\n      ```\n",
            "<ul class=\"task-list\">\n  <li>a</li>\n  <li class=\"task\" style=\"list-style: none\"><ins class=\"carve-diff\"><input type=\"checkbox\" disabled aria-label=\"Task\"> </ins>\n    <ins class=\"carve-diff\">\n      <pre><code>x\n</code></pre>\n    </ins>\n  </li>\n</ul>",
        ),
        (
            "DR-035",
            ":: t\n: d\n",
            ":: t\n: d\n: e\n\n  ```\n  x\n  ```\n",
            "<dl>\n  <dt>t</dt>\n  <dd>d</dd>\n  <dd>\n    <ins class=\"carve-diff\">\n      <p>e</p>\n    </ins>\n    <ins class=\"carve-diff\">\n      <pre><code>x\n</code></pre>\n    </ins>\n  </dd>\n</dl>",
        ),
    ];
    for (id, before, after, expected) in rows {
        assert_eq!(diff(before, after), expected, "{id}");
    }
}

#[test]
fn paired_and_quoted_items_holding_blocks_keep_render_layout() {
    // Expected output from carve-js main (markup-carve/carve-js#6466).
    let rows = [
        (
            "a paired item whose only block is code",
            "- ```\n  x\n  ```\n",
            "- ```\n  y\n  ```\n",
            "<ul>\n  <li>\n    <del class=\"carve-diff\">\n      <pre><code>x\n</code></pre>\n    </del>\n    <ins class=\"carve-diff\">\n      <pre><code>y\n</code></pre>\n    </ins>\n  </li>\n</ul>",
        ),
        (
            "a whole deleted code item inside a quote",
            "> - a\n> - ```\n>   x\n>   ```\n",
            "> - a\n",
            "<blockquote>\n  <ul>\n    <li>a</li>\n    <li>\n      <del class=\"carve-diff\">\n        <pre><code>x\n</code></pre>\n      </del>\n    </li>\n  </ul>\n</blockquote>",
        ),
        (
            "a whole inserted description inside a quote",
            "> :: t\n> : d\n",
            "> :: t\n> : d\n> : e\n>\n>   ```\n>   x\n>   ```\n",
            "<blockquote>\n  <dl>\n    <dt>t</dt>\n    <dd>d</dd>\n    <dd>\n      <ins class=\"carve-diff\">\n        <p>e</p>\n      </ins>\n      <ins class=\"carve-diff\">\n        <pre><code>x\n</code></pre>\n      </ins>\n    </dd>\n  </dl>\n</blockquote>",
        ),
    ];
    for (name, before, after, expected) in rows {
        assert_eq!(diff(before, after), expected, "{name}");
    }
}
