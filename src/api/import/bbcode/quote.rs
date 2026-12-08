//! The quote attribution reading of the 0.1 BBCode importer (carve#3341): a
//! `name (date) #id` caption, and the fields it leaves out (carve-js
//! `bbcode-quote.ts`).

/// One part of an attribution: a `key=value` field or a text.
enum Part<'a> {
    Field {
        key: &'a str,
        value: &'a str,
        index: usize,
    },
    Text {
        text: &'a str,
        quoted: bool,
        index: usize,
    },
}

#[derive(Clone, Copy)]
struct Field<'a> {
    key: &'a str,
    value: &'a str,
    index: usize,
}

#[derive(Clone, Copy)]
struct Text<'a> {
    text: &'a str,
    quoted: bool,
    index: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Known {
    Name,
    PostId,
    Id,
    Date,
    Time,
}

/// The caption a quote attribution reads as, and the fields it drops in source order.
pub(super) struct Attribution {
    pub(super) caption: String,
    pub(super) dropped: Vec<String>,
}

#[derive(Default)]
struct Reading<'a> {
    name: Option<Field<'a>>,
    post_id: Option<Field<'a>>,
    id: Option<Field<'a>>,
    date: Option<Field<'a>>,
    time: Option<Field<'a>>,
    texts: Vec<Text<'a>>,
    drops: Vec<(usize, String)>,
}

impl<'a> Reading<'a> {
    fn slot(&mut self, kind: Known) -> &mut Option<Field<'a>> {
        match kind {
            Known::Name => &mut self.name,
            Known::PostId => &mut self.post_id,
            Known::Id => &mut self.id,
            Known::Date => &mut self.date,
            Known::Time => &mut self.time,
        }
    }

    fn drop_field(&mut self, field: Field<'_>) {
        self.drops.push((field.index, field.key.to_owned()));
    }
}

/// ASCII whitespace only, so every engine splits an attribution at the same places.
fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | b'\x0c')
}

fn is_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

fn run_end(text: &str, from: usize) -> usize {
    text.as_bytes()
        .get(from..)
        .and_then(|tail| tail.iter().position(|&b| is_space(b)))
        .map_or(text.len(), |n| from + n)
}

fn quoted_end(text: &str, from: usize) -> Option<usize> {
    let quote = *text.as_bytes().get(from)?;
    if quote != b'"' && quote != b'\'' {
        return None;
    }
    let tail = text.get(from + 1..)?;
    tail.find(char::from(quote)).map(|n| from + 1 + n)
}

/// The length of a `key=` prefix at the start of `text`.
fn key_len(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let first = *bytes.first()?;
    if !(first.is_ascii_alphabetic() || first == b'_') {
        return None;
    }
    let rest = bytes
        .iter()
        .skip(1)
        .take_while(|&&b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        .count();
    (bytes.get(1 + rest) == Some(&b'=')).then_some(rest + 2)
}

/// One part at `at`, and where the next one starts.
fn part_at(text: &str, at: usize, index: usize) -> (Part<'_>, usize) {
    let tail = text.get(at..).unwrap_or_default();
    if let Some(len) = key_len(tail) {
        let key = tail.get(..len - 1).unwrap_or_default();
        let from = at + len;
        return match quoted_end(text, from) {
            Some(close) => (
                Part::Field {
                    key,
                    value: text.get(from + 1..close).unwrap_or_default(),
                    index,
                },
                close + 1,
            ),
            None => {
                let to = run_end(text, from);
                let value = text.get(from..to).unwrap_or_default();
                (Part::Field { key, value, index }, to)
            }
        };
    }
    if let Some(close) = quoted_end(text, at) {
        let text = text.get(at + 1..close).unwrap_or_default();
        let part = Part::Text {
            text,
            quoted: true,
            index,
        };
        return (part, close + 1);
    }
    let to = run_end(text, at);
    let part = Part::Text {
        text: text.get(at..to).unwrap_or_default(),
        quoted: false,
        index,
    };
    (part, to)
}

fn parts_of(text: &str) -> Vec<Part<'_>> {
    let mut parts = Vec::new();
    let mut at = 0;
    while at < text.len() {
        if text.as_bytes().get(at).is_some_and(|&b| is_space(b)) {
            at += 1;
            continue;
        }
        let (part, next) = part_at(text, at, parts.len());
        parts.push(part);
        at = next;
    }
    parts
}

fn known_key(key: &str) -> Option<Known> {
    match key.to_ascii_lowercase().as_str() {
        "name" | "author" => Some(Known::Name),
        "post_id" => Some(Known::PostId),
        "id" => Some(Known::Id),
        "date" => Some(Known::Date),
        "time" => Some(Known::Time),
        _ => None,
    }
}

fn collect(parts: Vec<Part<'_>>) -> Reading<'_> {
    let mut reading = Reading::default();
    for part in parts {
        let (key, value, index) = match part {
            Part::Text {
                text,
                quoted,
                index,
            } => {
                if !text.is_empty() {
                    reading.texts.push(Text {
                        text,
                        quoted,
                        index,
                    });
                }
                continue;
            }
            Part::Field { key, value, index } => (key, value, index),
        };
        let field = Field { key, value, index };
        let kind = known_key(key);
        let numeric = matches!(kind, Some(Known::PostId | Known::Id));
        let usable = !value.is_empty() && (!numeric || is_digits(value));
        match kind {
            Some(kind) if usable && reading.slot(kind).is_none() => {
                *reading.slot(kind) = Some(field);
            }
            _ => reading.drop_field(field),
        }
    }
    reading
}

/// `post_id` outranks `id`, which outranks a leading quoted number; a leading
/// number a field outranks is dropped as `id`.
fn id_of(reading: &mut Reading<'_>) -> Option<String> {
    let leading = reading
        .texts
        .first()
        .is_some_and(|lead| lead.quoted && lead.index == 0 && is_digits(lead.text));
    let leading_id = leading.then(|| reading.texts.remove(0));
    if let Some(lead) = leading_id
        && (reading.post_id.is_some() || reading.id.is_some())
    {
        reading.drops.push((lead.index, "id".to_owned()));
    }
    if let Some(post_id) = reading.post_id {
        if let Some(id) = reading.id {
            reading.drop_field(id);
        }
        return Some(post_id.value.to_owned());
    }
    reading
        .id
        .map(|id| id.value)
        .or(leading_id.map(|lead| lead.text))
        .map(str::to_owned)
}

/// With a `name=` field, the other texts are dropped; adjacent bare words count as one.
fn drop_unnamed(reading: &mut Reading<'_>, vbulletin_id: Option<&str>) {
    let mut drops: Vec<(usize, String)> = Vec::new();
    let mut previous: Option<Text<'_>> = None;
    for part in &reading.texts {
        let joins = !part.quoted
            && previous.is_some_and(|p| !p.quoted && p.index + 1 == part.index)
            && !drops.is_empty();
        match drops.last_mut() {
            Some((_, field)) if joins => {
                field.push(' ');
                field.push_str(part.text);
            }
            _ => drops.push((part.index, part.text.to_owned())),
        }
        previous = Some(*part);
    }
    if let (Some(id), Some((_, field))) = (vbulletin_id, drops.last_mut()) {
        let keep = field.len().saturating_sub(id.len() + 1);
        if field.is_char_boundary(keep) {
            field.truncate(keep);
        }
    }
    reading
        .drops
        .extend(drops.into_iter().filter(|(_, field)| !field.is_empty()));
}

/// A Unix `time` gives the date and outranks `date`; any other `time` follows the date.
fn date_of(reading: &mut Reading<'_>) -> Option<String> {
    let Some(time) = reading.time else {
        return reading.date.map(|date| date.value.to_owned());
    };
    let unix = (9..=11).contains(&time.value.len()) && is_digits(time.value);
    if !unix {
        return Some(match reading.date {
            Some(date) => format!("{} {}", date.value, time.value),
            None => time.value.to_owned(),
        });
    }
    if let Some(date) = reading.date {
        reading.drop_field(date);
    }
    time.value.parse::<i64>().ok().map(utc_date)
}

/// The `YYYY-MM-DD` UTC date of a Unix time (days-from-civil, inverted).
fn utc_date(seconds: i64) -> String {
    let days = seconds.div_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// A vBulletin `name;123` attribution: the name and the post id.
fn vbulletin(text: &str) -> Option<(&str, &str)> {
    let (name, id) = text.rsplit_once(';')?;
    (!name.is_empty() && is_digits(id)).then_some((name, id))
}

/// Reads a quote attribution into its `name (date) #id` caption and the fields it drops.
pub(super) fn read_attribution(attribution: &str) -> Attribution {
    let mut reading = collect(parts_of(attribution));
    let mut id = id_of(&mut reading);
    let joined = reading
        .texts
        .iter()
        .map(|part| part.text)
        .collect::<Vec<_>>()
        .join(" ");
    let mut text = joined.as_str();
    let vb = id.is_none().then(|| vbulletin(&joined)).flatten();
    if let Some((name, post)) = vb {
        text = name;
        id = Some(post.to_owned());
    }
    let name = reading.name.map_or(text, |field| field.value).to_owned();
    if reading.name.is_some() {
        drop_unnamed(&mut reading, vb.map(|(_, post)| post));
    }
    let date = date_of(&mut reading);
    let mut caption = name;
    for part in [date.map(|d| format!("({d})")), id.map(|i| format!("#{i}"))]
        .into_iter()
        .flatten()
    {
        if !caption.is_empty() {
            caption.push(' ');
        }
        caption.push_str(&part);
    }
    reading.drops.sort_by_key(|(index, _)| *index);
    Attribution {
        caption,
        dropped: reading.drops.into_iter().map(|(_, field)| field).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::read_attribution;

    #[test]
    fn reads_the_caption_and_the_dropped_fields() {
        let cases = [
            ("Bob;12", "Bob #12", vec![]),
            (
                "\"alice\" post_id=12 time=1700000000 user_id=3",
                "alice (2023-11-14) #12",
                vec!["user_id"],
            ),
            ("name=Alice extra=lost", "Alice", vec!["extra"]),
            (
                "author=Z time=1600000000 post_id=9",
                "Z (2020-09-13) #9",
                vec![],
            ),
        ];
        for (input, caption, dropped) in cases {
            let read = read_attribution(input);
            assert_eq!(read.caption, caption, "{input}");
            assert_eq!(read.dropped, dropped, "{input}");
        }
    }
}
