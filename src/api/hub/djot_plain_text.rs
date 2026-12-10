//! Literal text for unresolved Djot references with nested destinations.

pub(super) fn decode(source: &str) -> String {
    PlainReferenceDecoder::new(source).decode()
}

/// Decode ordinary Djot text while retaining verbatim spans and nested link destinations.
struct PlainReferenceDecoder<'a> {
    chars: std::iter::Peekable<std::str::Chars<'a>>,
    text: String,
    code_ticks: usize,
    destination_depth: usize,
    after_label: bool,
}

impl<'a> PlainReferenceDecoder<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            chars: source.chars().peekable(),
            text: String::with_capacity(source.len()),
            code_ticks: 0,
            destination_depth: 0,
            after_label: false,
        }
    }

    fn decode(mut self) -> String {
        while let Some(ch) = self.chars.next() {
            match ch {
                '\\' => self.backslash(),
                '`' if self.destination_depth == 0 => self.backticks(),
                '(' if self.after_label => {
                    self.destination_depth = 1;
                    self.text.push(ch);
                    self.after_label = false;
                }
                _ => self.other(ch),
            }
        }
        self.text
    }

    fn backslash(&mut self) {
        if self.code_ticks > 0 || self.destination_depth > 0 {
            self.text.push('\\');
            if let Some(next) = self.chars.next() {
                self.text.push(next);
            }
        } else if self
            .chars
            .peek()
            .is_some_and(|next| next.is_ascii_punctuation() || *next == ' ')
        {
            if let Some(next) = self.chars.next() {
                self.text.push(next);
            }
        } else {
            self.text.push('\\');
        }
        self.after_label = false;
    }

    fn backticks(&mut self) {
        let mut run = 1;
        while self.chars.peek() == Some(&'`') {
            self.chars.next();
            run += 1;
        }
        if self.code_ticks == 0 {
            self.code_ticks = run;
        } else if self.code_ticks == run {
            self.code_ticks = 0;
        }
        self.text.extend(std::iter::repeat_n('`', run));
        self.after_label = false;
    }

    fn other(&mut self, ch: char) {
        self.text.push(ch);
        if self.destination_depth > 0 {
            if ch == '(' {
                self.destination_depth += 1;
            } else if ch == ')' {
                self.destination_depth -= 1;
            }
        }
        self.after_label = self.destination_depth == 0 && self.code_ticks == 0 && ch == ']';
    }
}
