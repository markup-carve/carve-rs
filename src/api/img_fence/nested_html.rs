//! The tags of an SVG body: they are well-formed, and nested HTML is left out before the HTML parser reads the body.
//! C2-X-059 removes HTML from the image, and html5ever walks its open elements for each block start tag.

use super::{Tag, tag};
use std::borrow::Cow;
use std::ops::Range;

/// The body for the HTML parser, or `None` when its tags are not well-formed XML: every element closed in order,
/// attribute values quoted, no document type declaration.
pub(super) fn read(body: &str) -> Option<Cow<'_, str>> {
    let mut reader = Reader::default();
    let mut at = body.find('<');
    while let Some(start) = at {
        let end = start + reader.markup(body.get(start..)?, start)?;
        at = body.get(end..)?.find('<').map(|len| end + len);
    }
    if !reader.open.is_empty() {
        return None;
    }
    Some(if reader.hides_markup {
        Cow::Borrowed(body)
    } else {
        without(body, &reader.cuts)
    })
}

fn without<'a>(body: &'a str, cuts: &[Range<usize>]) -> Cow<'a, str> {
    if cuts.is_empty() {
        return Cow::Borrowed(body);
    }
    let mut out = String::new();
    let mut from = 0;
    for cut in cuts {
        out.push_str(body.get(from..cut.start).unwrap_or(""));
        from = cut.end;
    }
    out.push_str(body.get(from..).unwrap_or(""));
    Cow::Owned(out)
}

#[derive(Default)]
struct Reader<'a> {
    open: Vec<Open<'a>>,
    /// The content to leave out, in source order.
    cuts: Vec<Range<usize>>,
    /// How many formatting elements are open.
    formatting: usize,
    headings: usize,
    /// HTML reads `<b/>` as a start tag, so the parser goes on with this formatting.
    formatting_stays: bool,
    /// A `<` stands in a comment, a processing instruction, a CDATA section or a tag. HTML can end these earlier and
    /// read a tag there, which none of the other fields knows of.
    hides_markup: bool,
}

struct Open<'a> {
    name: &'a str,
    kind: Kind,
    content: usize,
    /// The number of cuts in front of the element.
    cuts: usize,
    /// Whether the HTML parser reads the element itself as XML does.
    is_plain: bool,
    /// Whether it reads all elements inside as XML does.
    holds_plain: bool,
}

impl<'a> Reader<'a> {
    /// Reads the markup at the start of `rest` and gives its length.
    fn markup(&mut self, rest: &'a str, at: usize) -> Option<usize> {
        let len = self.read_markup(rest, at)?;
        self.hides_markup |= rest.get(1..len)?.contains('<');
        Some(len)
    }

    fn read_markup(&mut self, rest: &'a str, at: usize) -> Option<usize> {
        let skip = [("<!--", "-->"), ("<?", "?>"), ("<![CDATA[", "]]>")]
            .iter()
            .find(|(start, _)| rest.starts_with(start));
        if let Some((_, end)) = skip {
            self.holds_other();
            return Some(rest.find(end)? + end.len());
        }
        if rest.starts_with("<!") {
            return None;
        }
        let tag = tag(rest)?;
        match tag.kind {
            Tag::Open => self.opens(tag.name, at + tag.len),
            Tag::Close => self.closes(tag.name, at)?,
            Tag::Empty => self.empty(tag.name),
        }
        Some(tag.len)
    }

    fn holds_other(&mut self) {
        if let Some(parent) = self.open.last_mut() {
            parent.holds_plain = false;
        }
    }

    fn opens(&mut self, name: &'a str, content: usize) {
        let parent = self.open.last().map_or("", |parent| parent.name);
        let kind = Kind::of(name);
        let is_plain = match kind {
            Kind::Container | Kind::Block | Kind::Phrasing => true,
            // An `<a>` in an `<a>` closes the outer one, and only three equal elements are kept in mind.
            Kind::Formatting => self.formatting == 0 && !self.formatting_stays,
            // One heading can close another.
            Kind::Heading => self.headings == 0,
            Kind::Item => is_any(parent, &["ul", "ol", "menu"]),
            Kind::Term => is_any(parent, &["dl"]),
            Kind::Void | Kind::Other => false,
        };
        self.formatting += usize::from(kind == Kind::Formatting);
        self.headings += usize::from(kind == Kind::Heading);
        self.open.push(Open {
            name,
            kind,
            content,
            cuts: self.cuts.len(),
            is_plain,
            holds_plain: true,
        });
    }

    fn closes(&mut self, name: &str, at: usize) -> Option<()> {
        let element = self.open.pop().filter(|element| element.name == name)?;
        self.formatting -= usize::from(element.kind == Kind::Formatting);
        self.headings -= usize::from(element.kind == Kind::Heading);
        if element.kind == Kind::Container && element.holds_plain && at > element.content {
            self.cuts.truncate(element.cuts);
            self.cuts.push(element.content..at);
        }
        if !element.is_plain || !element.holds_plain {
            self.holds_other();
        }
        Some(())
    }

    fn empty(&mut self, name: &str) {
        let kind = Kind::of(name);
        self.formatting_stays |= kind == Kind::Formatting;
        // It stays open, so no later heading is plain.
        self.headings += usize::from(kind == Kind::Heading);
        if kind != Kind::Void {
            self.holds_other();
        }
    }
}

fn is_any(name: &str, names: &[&str]) -> bool {
    names.iter().any(|other| name.eq_ignore_ascii_case(other))
}

/// How the HTML parser reads an element.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Its start tag closes an open paragraph and ends SVG content, so what it holds is HTML that cannot reach out of
    /// it. Plain content leaves nothing behind.
    Container,
    Block,
    Phrasing,
    Formatting,
    Heading,
    Item,
    Term,
    Void,
    /// Anything else, among it all that changes how later tags are read: raw text, tables, forms, buttons, SVG.
    Other,
}

impl Kind {
    fn of(name: &str) -> Self {
        const KINDS: &[(Kind, &[&str])] = &[
            (
                Kind::Container,
                &["blockquote", "center", "div", "dl", "menu", "ol", "ul"],
            ),
            (
                Kind::Block,
                &[
                    "address",
                    "article",
                    "aside",
                    "details",
                    "fieldset",
                    "figcaption",
                    "figure",
                    "footer",
                    "header",
                    "hgroup",
                    "main",
                    "nav",
                    "p",
                    "section",
                    "summary",
                ],
            ),
            (
                Kind::Phrasing,
                &[
                    "abbr", "cite", "del", "dfn", "ins", "kbd", "label", "mark", "q", "samp",
                    "span", "sub", "sup", "time", "var",
                ],
            ),
            (
                Kind::Formatting,
                &[
                    "a", "b", "big", "code", "em", "font", "i", "nobr", "s", "small", "strike",
                    "strong", "tt", "u",
                ],
            ),
            (Kind::Heading, &["h1", "h2", "h3", "h4", "h5", "h6"]),
            (Kind::Item, &["li"]),
            (Kind::Term, &["dd", "dt"]),
            (Kind::Void, &["br", "hr", "img", "wbr"]),
        ];
        KINDS
            .iter()
            .find(|(_, names)| is_any(name, names))
            .map_or(Self::Other, |&(kind, _)| kind)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::super::{image_url, image_url_of};
    use super::read;
    use std::fmt::Write as _;

    fn in_svg(html: &str) -> String {
        format!("<svg><foreignObject>{html}</foreignObject><rect x=\"1\"/></svg>")
    }

    #[test]
    fn plain_content_is_left_out() {
        for (html, left) in [
            ("<div><div><p>a</p></div>b</div>", "<div></div>"),
            ("<p><ul><li><b>a</b><br/></li></ul></p>", "<p><ul></ul></p>"),
            (
                "<section><div>a</div><div>b</div></section>",
                "<section><div></div><div></div></section>",
            ),
            (
                "<div><div>a</div><table/><div>b</div></div>",
                "<div><div></div><table/><div></div></div>",
            ),
            (
                "<div><b><i>a</i></b><div><h1>a</h1></div></div>",
                "<div><b><i>a</i></b><div></div></div>",
            ),
        ] {
            assert_eq!(read(&in_svg(html)).as_deref(), Some(&*in_svg(left)));
        }
        // Their content can close or change what is outside.
        for html in [
            "<div><div/></div>",
            "<ul><p><li>a</li></p></ul>",
            "<div><h1><p><h2>a</h2></p></h1></div>",
            "<div><textarea>a</textarea></div>",
            "<div><!-- a --></div>",
            "<section><p>a</p></section>",
        ] {
            assert_eq!(read(&in_svg(html)).as_deref(), Some(&*in_svg(html)));
        }
    }

    #[test]
    fn deep_html_is_read_in_linear_time() {
        // Parsed in full, this takes minutes.
        let nested = |tag: &str, end: &str| format!("{}{}", tag.repeat(50_000), end.repeat(50_000));
        for html in [
            nested("<div>", "</div>"),
            nested("<ul><li><b>a</b>", "</li></ul>"),
            nested("<div><section><p>a</p>", "</section></div>"),
        ] {
            let image = image_url(&in_svg(&html));
            assert_eq!(image, image_url(&in_svg("")));
        }
    }

    /// HTML ends the comment and the instruction early, and `textarea` in front of the quote.
    #[test]
    fn nothing_is_left_out_next_to_hidden_markup() {
        let html = "<div><a>y</a></div>text";
        for hidden in [
            "<?x ><a>?>",
            "<!-- --!><a> -->",
            "<![CDATA[><a>]]>",
            "<textarea><x y=\"</textarea><a>\"/></textarea>",
        ] {
            let body = format!("<svg><title>{hidden}{html}</title><rect/></svg>");
            assert_eq!(read(&body).as_deref(), Some(body.as_str()));
            assert_eq!(image_url(&body), image_url_of(&body));
        }
    }

    /// Well-formed markup from a small generator.
    struct Markup(u64);

    impl Markup {
        fn pick<'a>(&mut self, of: &[&'a str]) -> &'a str {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let at = usize::try_from(self.0 >> 33).unwrap() % of.len();
            of[at]
        }

        fn write(&mut self, out: &mut String, depth: usize) {
            const NAMES: &[&str] = &[
                "div",
                "div",
                "ul",
                "li",
                "li",
                "p",
                "p",
                "b",
                "b",
                "a",
                "i",
                "span",
                "h1",
                "h2",
                "section",
                "dl",
                "dd",
                "table",
                "tr",
                "td",
                "button",
                "form",
                "object",
                "select",
                "option",
                "title",
                "desc",
                "g",
                "svg",
                "math",
                "mi",
                "foreignObject",
                "br",
                "x-y",
                "nobr",
                "textarea",
                "text",
                "template",
            ];
            let name = self.pick(NAMES);
            match self.pick(&[
                "text", "empty", "open", "open", "open", "open", "open", "open",
            ]) {
                "text" => out.push_str("t "),
                "empty" => write!(out, "<{name}/>").unwrap(),
                _ => {
                    write!(out, "<{name}>").unwrap();
                    let more = ["", "a", "a", "a"];
                    while depth < 9 && !self.pick(&more).is_empty() {
                        self.write(out, depth + 1);
                    }
                    write!(out, "</{name}>").unwrap();
                }
            }
        }
    }

    /// Every fourth of 3,000 seeds. One test for all of them kept one core busy for minutes after every other test.
    fn the_image_stays_the_same(first_seed: u64) {
        let mut shorter = 0;
        for seed in (first_seed..3_000).step_by(4) {
            let mut html = String::new();
            let mut markup = Markup(seed);
            for _ in 0..3 {
                markup.write(&mut html, 0);
            }
            let body = format!(
                "<svg><foreignObject>{html}</foreignObject><title>t<div>u</div></title><rect x=\"1\"/></svg>"
            );
            let short = read(&body).unwrap();
            // The `u` of the title is always left out.
            shorter += usize::from(short.len() + 1 < body.len());
            assert_eq!(image_url_of(&short), image_url_of(&body), "{body}");
        }
        assert!(shorter > 250, "{shorter}");
    }

    #[test]
    fn the_image_stays_the_same_1_of_4() {
        the_image_stays_the_same(0);
    }

    #[test]
    fn the_image_stays_the_same_2_of_4() {
        the_image_stays_the_same(1);
    }

    #[test]
    fn the_image_stays_the_same_3_of_4() {
        the_image_stays_the_same(2);
    }

    #[test]
    fn the_image_stays_the_same_4_of_4() {
        the_image_stays_the_same(3);
    }
}
