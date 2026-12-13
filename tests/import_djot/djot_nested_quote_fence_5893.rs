use carve::api::{Carve, ImportFormat, ImportOptions};

fn imported(input: &str) -> String {
    Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .expect("Djot import succeeds")
        .source
}

#[test]
fn shifted_nested_quote_fence_ends_before_unquoted_line() {
    assert_eq!(
        imported("> > - ```\n > > j\nend\n"),
        "> > - ```\n> >   j\n> >   ```\n\nend\n"
    );
}

#[test]
fn shifted_nested_quote_fence_recognizes_its_closer() {
    let output = imported("> > - ```\n > > j\n > > ```\n > > after\nend\n");
    assert_eq!(
        output,
        "> > - ```\n> >   j\n> >   ```\n> >\n> >   after\n> >   end\n"
    );
    assert_eq!(
        imported("> > - ```\n > > j\n > > ```\n > > # H\nend\n"),
        "> > - ```\n> >   j\n> >   ```\n> >\n> >   = H\n> >     end\n"
    );
}

#[test]
fn shifted_nested_fence_variants_leave_all_quotes() {
    let mut checked = 0;
    for marker in ["```", "````", "`````", "~~~", "~~~~"] {
        for list in ["-", "*", "+", "1.", "a."] {
            for depth in 2..=5 {
                let quotes = "> ".repeat(depth);
                for body in 0..10 {
                    let input = format!("{quotes}{list} {marker}\n {quotes}j{body}\nend\n");
                    let output = imported(&input);
                    assert!(output.ends_with("\n\nend\n"), "{input:?}: {output:?}");
                    checked += 1;
                }
            }
        }
    }
    assert_eq!(checked, 1_000);
}
