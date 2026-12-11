//! carve#6813, carve#6848: the authored-block fallback of C2-W-088 through the write API with a sidecar, with and
//! with the write-stage sidecar (C2-W-083).

use carve::api::{self, Carve, WriteOptions};
use carve::options::ParseOptions;

fn refused_paragraph() -> String {
    "[a *[a][]*[x]: /u\n".repeat(122)
}

fn write(src: &str) -> String {
    let parsed = api::parse_with_layout(src, &ParseOptions::default()).unwrap();
    let opts = {
        let mut value = WriteOptions::default();
        value.layout = Some(parsed.layout);
        value
    };
    Carve::new().write(&parsed.tree, &opts).unwrap()
}

#[test]
fn writes_the_paragraph_as_authored_from_the_sidecar() {
    let src = refused_paragraph();
    assert_eq!(write(&src), src);
}

#[test]
fn write_keeps_the_sidecar_source() {
    let src = refused_paragraph();
    assert_eq!(write(&src), src);
}

#[test]
fn a_heading_that_reads_back_stays_canonical() {
    let src = format!("# h\n\n{}", refused_paragraph());
    assert_eq!(write(&src), format!("= h\n\n{}", refused_paragraph()));
}

#[test]
fn a_tree_without_a_sidecar_keeps_the_loss() {
    let parsed = api::parse_with_layout(&refused_paragraph(), &ParseOptions::default()).unwrap();
    assert!(
        Carve::new()
            .write(&parsed.tree, &WriteOptions::default())
            .is_err()
    );
}
