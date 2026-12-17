use carve::api::{self, Profile, RenderOptions};

#[test]
fn degraded_images_name_their_own_slots() {
    let mut opts = RenderOptions::default();
    opts.profile = Profile::Comment;
    for (input, path) in [
        ("![a](u)\n", "/children/0/children/0"),
        ("before\n\ntext ![a](u)\n", "/children/1/children/1"),
        (
            "- ![a](u)\n",
            "/children/0/children/0/children/0/children/0",
        ),
    ] {
        let tree = api::parse(input, &opts.parse_options()).expect("parse");
        for result in [
            api::render_with_diagnostics(input, &opts).expect("source"),
            api::render_tree_with_diagnostics(&tree, &opts).expect("tree"),
        ] {
            let loss = result
                .diagnostics
                .iter()
                .find(|d| d.code == "profile-construct-degraded")
                .expect("image loss");
            assert_eq!(loss.path.as_deref(), Some(path), "{input}");
            if input.starts_with('!') {
                assert_eq!(result.html.trim_end(), "<p>[img: a]</p>");
                let range = loss.range.as_ref().expect("range");
                assert_eq!((range.start_offset, range.end_offset), (0, 7));
            }
        }
    }
}
