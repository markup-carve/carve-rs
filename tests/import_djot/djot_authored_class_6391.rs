//! carve-rs#6391: an authored class of a task list or of math stays apart from the class that
//! the HTML step adds. The expected sources are those of carve-js.

use carve::api::{Carve, ImportFormat, ImportOptions};

#[test]
fn an_authored_class_stays_apart() {
    for (input, source) in [
        ("{.c}\n- [ ] a\n", "{.c}\n- [ ] a\n"),
        ("{#i .c .d}\n- [x] a\n", "{#i .c .d}\n- [x] a\n"),
        ("{.task-list}\n- [ ] a\n", "- [ ] a\n"),
        (
            "- [ ] a\n\n  {.c}\n  - [ ] b\n",
            "- [ ] a\n\n  {.c}\n  - [ ] b\n",
        ),
        ("$`x`{.c}\n", "$`x`{.c}\n"),
        ("$$`x`{.c}\n", "$$`x`{.c}\n"),
        ("{.c}\n- a\n", "{.c}\n- a\n"),
        ("{.c}\n::: d\na\n:::\n", "{.c}\n::: d\na\n:::\n"),
    ] {
        let imported = Carve::new()
            .import_document(input, &ImportOptions::new(ImportFormat::Djot))
            .unwrap();
        assert_eq!(imported.source, source, "{input}");
    }
}
