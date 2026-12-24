//! `colorSwatch` (carve-js#5070): `:color[value]` with a swatch renderer.

use super::{Bundle, Claim, Engine, Form, Matcher, declaration};
use crate::api::extension::ArenaRenderer;
use crate::api::extension::places::{InPlace, PlaceRenderer, Places, fallback, slot};
use crate::api::{
    Attribute, AttributeValue, Channel, Element, Error, Extension, Output, RenderContext,
};
use crate::ast::owned::Node;
use serde_json::{Value, json};

/// Where the chip stands beside the value.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum SwatchPosition {
    /// Selects the `Before` form.
    #[default]
    Before,
    /// Selects the `After` form.
    After,
    /// The chip alone, the value as its `title`.
    None,
}

/// The shape of the chip.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum SwatchShape {
    /// Selects the `Square` form.
    #[default]
    Square,
    /// Selects the `Round` form.
    Round,
    /// Selects the `Ring` form.
    Ring,
}

/// The options of [`color_swatch`].
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct ColorSwatchOptions {
    /// Where the generated element is placed.
    pub position: SwatchPosition,
    /// The shape of the generated element.
    pub shape: SwatchShape,
    /// A light background of the color behind the swatch.
    pub tint: bool,
    /// The value in its own element, revealed on focus.
    pub reveal: bool,
}

const NAMED_COLORS: &[&str] = &[
    "transparent",
    "currentcolor",
    "aliceblue",
    "antiquewhite",
    "aqua",
    "aquamarine",
    "azure",
    "beige",
    "bisque",
    "black",
    "blanchedalmond",
    "blue",
    "blueviolet",
    "brown",
    "burlywood",
    "cadetblue",
    "chartreuse",
    "chocolate",
    "coral",
    "cornflowerblue",
    "cornsilk",
    "crimson",
    "cyan",
    "darkblue",
    "darkcyan",
    "darkgoldenrod",
    "darkgray",
    "darkgreen",
    "darkgrey",
    "darkkhaki",
    "darkmagenta",
    "darkolivegreen",
    "darkorange",
    "darkorchid",
    "darkred",
    "darksalmon",
    "darkseagreen",
    "darkslateblue",
    "darkslategray",
    "darkslategrey",
    "darkturquoise",
    "darkvioletred",
    "deeppink",
    "deepskyblue",
    "dimgray",
    "dimgrey",
    "dodgerblue",
    "firebrick",
    "floralwhite",
    "forestgreen",
    "fuchsia",
    "gainsboro",
    "ghostwhite",
    "gold",
    "goldenrod",
    "gray",
    "green",
    "greenyellow",
    "grey",
    "honeydew",
    "hotpink",
    "indianred",
    "indigo",
    "ivory",
    "khaki",
    "lavender",
    "lavenderblush",
    "lawngreen",
    "lemonchiffon",
    "lightblue",
    "lightcoral",
    "lightcyan",
    "lightgoldenrodyellow",
    "lightgray",
    "lightgreen",
    "lightgrey",
    "lightpink",
    "lightsalmon",
    "lightseagreen",
    "lightskyblue",
    "lightslategray",
    "lightslategrey",
    "lightsteelblue",
    "lightyellow",
    "lime",
    "limegreen",
    "linen",
    "magenta",
    "maroon",
    "mediumaquamarine",
    "mediumblue",
    "mediumorchid",
    "mediumpurple",
    "mediumseagreen",
    "mediumslateblue",
    "mediumspringgreen",
    "mediumturquoise",
    "mediumvioletred",
    "midnightblue",
    "mintcream",
    "mistyrose",
    "moccasin",
    "navajowhite",
    "navy",
    "oldlace",
    "olive",
    "olivedrab",
    "orange",
    "orangered",
    "orchid",
    "palegoldenrod",
    "palegreen",
    "paleturquoise",
    "palevioletred",
    "papayawhip",
    "peachpuff",
    "peru",
    "pink",
    "plum",
    "powderblue",
    "purple",
    "rebeccapurple",
    "red",
    "rosybrown",
    "royalblue",
    "saddlebrown",
    "salmon",
    "sandybrown",
    "seagreen",
    "seashell",
    "sienna",
    "silver",
    "skyblue",
    "slateblue",
    "slategray",
    "slategrey",
    "snow",
    "springgreen",
    "steelblue",
    "tan",
    "teal",
    "thistle",
    "tomato",
    "turquoise",
    "violet",
    "wheat",
    "white",
    "whitesmoke",
    "yellow",
    "yellowgreen",
];

/// JavaScript's `\s`, which `trim` also strips.
fn js_space(c: char) -> bool {
    c.is_whitespace() || c == '\u{feff}'
}

fn text_of(nodes: &[Value], out: &mut String) {
    for node in nodes {
        match node.get("type").and_then(Value::as_str) {
            Some("text" | "code" | "literal_inline") => {
                out.push_str(node.get("value").and_then(Value::as_str).unwrap_or(""));
            }
            Some("tag") => {
                out.push('#');
                out.push_str(node.get("name").and_then(Value::as_str).unwrap_or(""));
            }
            _ => {
                if let Some(children) = node.get("children").and_then(Value::as_array) {
                    text_of(children, out);
                }
            }
        }
    }
}

fn hex_digits(value: &str) -> Option<&str> {
    let digits = value.strip_prefix('#')?;
    (matches!(digits.len(), 3 | 4 | 6 | 8) && digits.bytes().all(|b| b.is_ascii_hexdigit()))
        .then_some(digits)
}

fn color_function(value: &str) -> bool {
    let Some(open) = value.find('(') else {
        return false;
    };
    if !matches!(&value[..open], "rgb" | "rgba" | "hsl" | "hsla") {
        return false;
    }
    let Some(inner) = value[open + 1..].strip_suffix(')') else {
        return false;
    };
    inner
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '%' | '/') || js_space(c))
        && inner.chars().any(|c| c.is_ascii_digit())
}

fn safe_color(input: &str) -> Option<String> {
    let value = input.trim_matches(js_space);
    if value.encode_utf16().count() > 256 {
        return None;
    }
    let named = !value.is_empty()
        && value.bytes().all(|b| b.is_ascii_alphabetic())
        && NAMED_COLORS.contains(&value.to_ascii_lowercase().as_str());
    (hex_digits(value).is_some() || color_function(value) || named).then(|| value.to_string())
}

/// Splits on runs of whitespace, commas and slashes, as `split(/[\s,/]+/)`.
fn channel_parts(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut in_run = false;
    for (i, c) in text.char_indices() {
        let sep = js_space(c) || c == ',' || c == '/';
        if sep && !in_run {
            parts.push(&text[start..i]);
        }
        if !sep && in_run {
            start = i;
        }
        in_run = sep;
    }
    parts.push(if in_run { "" } else { &text[start..] });
    parts
}

fn channels(value: &str) -> Option<[f64; 3]> {
    if let Some(hex) = hex_digits(value) {
        let pair = |s: &str| f64::from(u8::from_str_radix(s, 16).unwrap_or(0));
        let digit = |i: usize, n: usize| hex.get(i..i + n).unwrap_or("0");
        return Some(if hex.len() < 5 {
            [0, 1, 2].map(|i| pair(&digit(i, 1).repeat(2)))
        } else {
            [0, 2, 4].map(|i| pair(digit(i, 2)))
        });
    }
    let inner = value
        .strip_prefix("rgba(")
        .or_else(|| value.strip_prefix("rgb("))?
        .strip_suffix(')')?;
    let parts = channel_parts(inner.trim_matches(js_space));
    let [r, g, b, ..] = parts.as_slice() else {
        return None;
    };
    let channel = |p: &str| {
        (!p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
            .then(|| p.parse::<f64>().unwrap_or(f64::INFINITY))
    };
    Some([channel(r)?, channel(g)?, channel(b)?])
}

fn contrast_text(value: &str) -> Option<&'static str> {
    if let Some(hex) = hex_digits(value) {
        let alpha = match hex.len() {
            4 => &hex[3..],
            8 => &hex[6..],
            _ => "",
        };
        if !alpha.is_empty() && alpha.bytes().all(|b| b == b'0') {
            return None;
        }
    }
    let [r, g, b] = channels(value)?;
    let brightness = (r * 299.0 + g * 587.0 + b * 114.0) / 1000.0;
    Some(if brightness >= 128.0 { "#000" } else { "#fff" })
}

fn claim(claim: &Claim<'_>) -> Option<Value> {
    if claim.form != Form::Inline {
        return None;
    }
    let children = claim
        .json
        .get("children")
        .cloned()
        .unwrap_or_else(|| json!([]));
    let mut text = String::new();
    text_of(
        children.as_array().map_or(&[][..], Vec::as_slice),
        &mut text,
    );
    // C2-X-074: every `:color[value]` is claimed; a value that is no color writes the fallback.
    let value = safe_color(&text).unwrap_or_else(|| text.trim_matches(js_space).to_string());
    Some(json!({
        "type": "inline_extension",
        "name": "carve.colorSwatch",
        "version": "1",
        "children": [],
        "props": {"value": value},
        "slots": {"value": children},
        "fallback": children,
    }))
}

struct Swatch(ColorSwatchOptions);

impl Swatch {
    fn attributes(
        node: &Node,
        cx: &RenderContext<'_>,
        base: &str,
        extra: &[&str],
    ) -> Vec<Attribute> {
        let mut attrs = super::apparatus::output_attrs(node, cx, &[base], &["contrast"]);
        if let Some(Attribute {
            value: AttributeValue::Text(classes),
            ..
        }) = attrs.iter_mut().find(|attr| attr.name == "class")
        {
            for class in extra {
                if !classes.split_whitespace().any(|name| name == *class) {
                    classes.push(' ');
                    classes.push_str(class);
                }
            }
        }
        attrs
    }

    fn default_attr(node: &Node, attrs: &mut Vec<Attribute>, name: &str, value: String) {
        if node
            .attrs()
            .and_then(|authored| authored.get(name))
            .is_none()
        {
            let before_source = attrs
                .iter()
                .position(|attr| attr.name == "data-source-line")
                .unwrap_or(attrs.len());
            attrs.insert(before_source, Attribute::new(name, value));
        }
    }

    fn swatch(&self, node: &Node, value: &str, cx: &RenderContext<'_>) -> Output {
        let ColorSwatchOptions {
            position,
            shape,
            tint,
            reveal,
        } = self.0.clone();
        let reveal = reveal && position != SwatchPosition::None;
        let (chip_class, style) = match shape {
            SwatchShape::Square => ("swatch-chip", format!("background-color:{value}")),
            SwatchShape::Round => (
                "swatch-chip swatch-chip-round",
                format!("background-color:{value}"),
            ),
            SwatchShape::Ring => (
                "swatch-chip swatch-chip-ring",
                format!("border-color:{value}"),
            ),
        };
        let chip: Output = Element::new("span")
            .with_attribute("class", chip_class)
            .with_attribute("style", style)
            .into();
        let mut extras = Vec::new();
        if tint {
            extras.push("swatch-tint");
        }
        if position == SwatchPosition::None {
            extras.push("swatch-chip-only");
        }
        if reveal {
            extras.push("swatch-reveal");
        }
        let mut attrs = Self::attributes(node, cx, "swatch", &extras);
        if tint {
            Self::default_attr(
                node,
                &mut attrs,
                "style",
                format!("background-color:color-mix(in srgb, {value} 12%, transparent)"),
            );
        }
        if position == SwatchPosition::None {
            Self::default_attr(node, &mut attrs, "title", value.to_string());
        }
        if reveal {
            Self::default_attr(node, &mut attrs, "tabindex", "0".into());
        }
        let visible = if reveal {
            Element::new("span")
                .with_attribute("class", "swatch-val")
                .with_child(Output::text(value))
                .into()
        } else {
            Output::text(value)
        };
        let children = match position {
            SwatchPosition::None => vec![chip],
            SwatchPosition::After => vec![visible, Output::text(" "), chip],
            SwatchPosition::Before => vec![chip, Output::text(" "), visible],
        };
        Element::new("span")
            .with_attributes(attrs)
            .with_children(children)
            .into()
    }
}

impl PlaceRenderer for Swatch {
    fn render<'n, 'a>(
        &self,
        node: &'n crate::ast::Node<'a>,
        origin: &crate::html::NodeOrigin<'_, '_>,
        places: &Places<'n, 'a>,
        cx: &RenderContext<'_>,
    ) -> Result<Output, Error> {
        let shell = &origin.shell(node);
        let Node::InlineExtension(extension) = shell else {
            return Err(Error::option(
                "renderer",
                "swatch needs an inline extension",
            ));
        };
        let value = extension
            .props
            .as_ref()
            .and_then(|props| props.get("value"))
            .and_then(Value::as_str)
            .unwrap_or("");
        if safe_color(value).is_none() {
            let content = slot(node, "value").unwrap_or_else(|| fallback(node));
            let fallback = places.inlines(content);
            // The core wraps by the authored fields too, before it drops a reserved name.
            let bare = extension.attrs.as_ref().is_none_or(|a| a.is_empty())
                && extension.lang.is_none()
                && extension.dir.is_none();
            if bare {
                return Ok(fallback);
            }
            let attributes = RenderContext::fallback_attributes(extension);
            return Ok(Element::new("span")
                .with_attributes(attributes)
                .with_child(fallback)
                .into());
        }
        let node = shell;
        let contrast = node
            .attrs()
            .and_then(|attrs| attrs.get("contrast"))
            .is_some();
        if let Some(color) = contrast.then(|| contrast_text(value)).flatten() {
            let mut attrs = Self::attributes(node, cx, "swatch-label", &[]);
            Self::default_attr(
                node,
                &mut attrs,
                "style",
                format!("background:{value};color:{color}"),
            );
            return Ok(Element::new("span")
                .with_attributes(attrs)
                .with_child(Output::text(value))
                .into());
        }
        Ok(self.swatch(node, value, cx))
    }
}

/// `:color[value]` with its swatch renderer, in both channels. A value that
/// is not a hex color, a color function or a named color writes the fallback.
#[must_use]
pub fn color_swatch(options: ColorSwatchOptions) -> Bundle {
    let swatch = move || Box::new(InPlace(Swatch(options.clone()))) as Box<dyn ArenaRenderer>;
    Bundle {
        extensions: vec![Extension {
            trusted_raw: false,
            declaration: declaration("carve.colorSwatch", &["value"]),
            renderers: vec![
                (Channel::Interactive, swatch()),
                (Channel::BuildTime, swatch()),
            ],
            transform: None,
        }],
        host: super::HostFields::default(),
        matchers: vec![Matcher {
            extension: "carve.colorSwatch".into(),
            form: Form::Inline,
            name: "color".into(),
            claimer: super::ClaimerSlot::Engine(Engine(claim)),
        }],
    }
}
