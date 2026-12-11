//! C2-W-097, CC-2979: continued image alt lines keep list markers as text.

use carve::api::{Carve, ParseOptions, WriteOptions};

#[test]
fn a_reference_image_keeps_its_folded_alt_key() {
    let carve = Carve::default();
    for input in [
        "![a\n- b][]\n\n[a - b]: /o\n",
        "![a\n1. b]\n\n[a 1. b]: /o\n",
    ] {
        let tree = carve.parse(input, &ParseOptions::default()).unwrap();
        assert_eq!(carve.write(&tree, &WriteOptions::default()).unwrap(), input);
    }
}
