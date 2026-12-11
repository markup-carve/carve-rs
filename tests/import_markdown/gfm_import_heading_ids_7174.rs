//! carve#7174: `preserveHeadingIds` compares each published id with the
//! source written with the ids applied so far, as carve-js c65873e5
//! (`import/test/published-heading-ids-7116.test.ts`).

use carve::api::{self, ImportFormat, ImportOptions};

fn gfm(input: &str, ids: &[&str]) -> String {
    let ids: Vec<String> = ids.iter().map(|id| (*id).to_owned()).collect();
    api::Carve::default()
        .import_document(input, &{
            let mut opts = ImportOptions::new(ImportFormat::Gfm);
            opts.preserve_heading_ids = Some(ids);
            opts
        })
        .unwrap()
        .source
}

#[test]
fn compares_each_published_id_with_the_ids_applied_so_far() {
    let out = gfm("# A\n\n# A\n", &["custom", "A-2"]);
    assert_eq!(out, "{#custom}\n= A\n\n{#A-2}\n= A\n");
    assert_eq!(
        api::render(out.as_str(), &api::RenderOptions::default()).unwrap(),
        "<section id=\"custom\">\n  <h1>A</h1>\n</section>\n<section id=\"A-2\">\n  <h1>A</h1>\n</section>"
    );
    assert_eq!(
        gfm("# A\n\n# A\n\n# A\n", &["x", "A", "A-2"]),
        "{#x}\n= A\n\n= A\n\n= A\n"
    );
    assert_eq!(
        gfm("# A\n\n# A-2\n\n# A\n", &["A", "A-2", "A-3"]),
        "= A\n\n= A-2\n\n= A\n"
    );
}
