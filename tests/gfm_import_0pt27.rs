//! 0.1 GFM import behavior carried into the 0.2 hub (carve#7056, carve#7043,
//! carve#7101, carve#7113, carve#7114, carve#7052).

use carve::api::{self, Carve, ImportFormat, ImportOptions, LossOptions, Options};

fn gfm(source: &str) -> String {
    Carve::new()
        .import_from(
            source,
            ImportFormat::Gfm,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap_or_else(|e| panic!("{source:?}: {e}"))
        .source
}

fn html(carve: &str) -> String {
    api::render(carve, &Options::default()).unwrap()
}

/// 0.1 `src/markdown_import/tests.rs::a_typed_opener_is_frontmatter_whatever_its_content`.
#[test]
fn a_typed_frontmatter_opener_is_frontmatter() {
    for (source, expected) in [
        (
            "---toml\ntitle = \"Hi\"\n---\n\nBody.\n",
            "---toml\ntitle = \"Hi\"\n---\n\nBody.\n",
        ),
        (
            "--- toml\ntitle = \"Hi\"\n---\n\nBody.\n",
            "---toml\ntitle = \"Hi\"\n---\n\nBody.\n",
        ),
        (
            "---toml\n[table]\ntitle = \"Hi\"\n---\n\nBody.\n",
            "---toml\n[table]\ntitle = \"Hi\"\n---\n\nBody.\n",
        ),
        (
            "---json\n{\"a\": 1}\n---\n\nBody.\n",
            "---json\n{\"a\": 1}\n---\n\nBody.\n",
        ),
        (
            "---neon\n- one\n---\n\nBody.\n",
            "---neon\n- one\n---\n\nBody.\n",
        ),
        ("---toml\n---\n\nBody.\n", "---toml\n---\n\nBody.\n"),
        ("---yaml\nFoo\n---  \n\nBody.\n", "---\nFoo\n---\n\nBody.\n"),
    ] {
        let imported = gfm(source);
        assert_eq!(imported, expected, "{source:?}");
        assert_eq!(html(&imported), "<p>Body.</p>", "{source:?}");
    }
}
