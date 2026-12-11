use carve::api::{Carve, FormatOptions, ParseOptions, WriteOptions};

#[test]
fn quoted_footnote_fences_keep_their_container_prefix() {
    let cases = [
        "[^n]: > ```\n  > y\n  > ```\n",
        "[^n]: > ```js\n  > a\n  >\n  > b\n  > ```\n",
        "[^n]: > > ```\n  > > y\n  > > ```\n",
        "[^n]: - > ```\n        > y\n        > ```\n",
        "[^n]: > ````\n  > ```\n  > ````\n",
        "[^n]: > ```=html\n  > <b>\n  > ```\n",
        "[^n]: - ```\n        y\n        ```\n",
        "[^n]: ```\n  y\n  ```\n",
    ];
    let carve = Carve::new();
    for input in cases {
        for normalize in [false, true] {
            let options = {
                let mut value = FormatOptions::default();
                value.normalize = normalize;
                value
            };
            assert_eq!(carve.format(input, &options).unwrap(), input);
            let tree = carve.parse(input, &ParseOptions::default()).unwrap();
            assert_eq!(carve.write(&tree, &WriteOptions::default()).unwrap(), input);
        }
    }
}
