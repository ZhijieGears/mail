//! Whether a person sees what stands in an element: the part of styles that can hide something.
//!
//! What is not sure is taken for shown: words of a person that are taken for hidden would be missed, and a sender who
//! wants to hide something always finds a way that is not known here.

use std::borrow::Cow;
use std::collections::HashMap;

use crate::css;

/// The properties that can hide something.
#[derive(Clone, Copy)]
#[repr(usize)]
enum Property {
    Display,
    Hidden,
    Faint,
    Size,
    Color,
    Fill,
    Ground,
    Width,
    Height,
    MaxWidth,
    MaxHeight,
    Cut,
    Out,
    Left,
    Right,
    Top,
    Bottom,
    MarginLeft,
    MarginTop,
    Indent,
    Clip,
    Scale,
}

const PROPERTIES: usize = Property::Scale as usize + 1;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Value {
    Flag(bool),
    Length(Length),
    Paint(Paint),
    Display(Display),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Display {
    None,
    /// Height and width mean nothing to it.
    Inline,
    Box,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Length {
    /// In dots.
    Dots(f32),
    /// A part of the size of the letters around.
    Part(f32),
    Unknown,
}

impl Length {
    fn dots(self) -> Option<f32> {
        match self {
            Self::Dots(dots) => Some(dots),
            Self::Part(part) => Some(part * 16.0),
            Self::Unknown => None,
        }
    }
}

/// A colour.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Paint {
    Unknown,
    /// Nothing is painted.
    Clear,
    Of([u8; 3]),
}

/// What styles say about an element, each with the weight that decides between two.
#[derive(Clone, Copy, Debug, Default)]
struct Look([Option<(u32, Value)>; PROPERTIES]);

const IMPORTANT: u32 = 1 << 31;
/// More than any selector.
const INLINE: u32 = 1 << 30;

impl Look {
    fn put(&mut self, property: Property, weight: u32, value: Value) {
        if let Some(slot) = self.0.get_mut(property as usize)
            && slot.is_none_or(|slot| slot.0 <= weight)
        {
            *slot = Some((weight, value));
        }
    }

    fn add(&mut self, other: &Self) {
        for (slot, new) in self.0.iter_mut().zip(&other.0) {
            if let Some(new) = new
                && slot.is_none_or(|slot| slot.0 <= new.0)
            {
                *slot = Some(*new);
            }
        }
    }

    fn get(&self, property: Property) -> Option<Value> {
        self.0
            .get(property as usize)
            .copied()
            .flatten()
            .map(|one| one.1)
    }

    fn flag(&self, property: Property) -> bool {
        self.get(property) == Some(Value::Flag(true))
    }

    fn dots(&self, property: Property) -> Option<f32> {
        match self.get(property) {
            Some(Value::Length(length)) => length.dots(),
            _ => None,
        }
    }

    fn paint(&self, property: Property) -> Option<Paint> {
        match self.get(property) {
            Some(Value::Paint(paint)) => Some(paint),
            _ => None,
        }
    }

    /// Reads declarations in small letters, without comments and texts.
    fn read(&mut self, style: &str, weight: u32) {
        for one in style.split(';') {
            let Some((name, value)) = one.split_once(':') else {
                continue;
            };
            let (value, more) = value.split_once('!').unwrap_or((value, ""));
            let weight = if more.trim() == "important" {
                weight | IMPORTANT
            } else {
                weight
            };
            self.declare(name.trim(), value.trim(), weight);
        }
    }

    fn declare(&mut self, name: &str, value: &str, weight: u32) {
        use Property as P;
        if value.is_empty() || value.len() > 1000 {
            return;
        }
        let mut side = |property: P| self.put(property, weight, Value::Length(length(value)));
        match name {
            "width" => side(P::Width),
            "height" => side(P::Height),
            "max-width" => side(P::MaxWidth),
            "max-height" => side(P::MaxHeight),
            "left" => side(P::Left),
            "right" => side(P::Right),
            "top" => side(P::Top),
            "bottom" => side(P::Bottom),
            "margin-left" => side(P::MarginLeft),
            "margin-top" => side(P::MarginTop),
            "text-indent" => side(P::Indent),
            "font-size" => {
                if let Some(size) = letters(value) {
                    self.put(P::Size, weight, Value::Length(size));
                }
            }
            "font" => {
                let size = value.split([' ', '/']).find_map(letters);
                let size = size.unwrap_or(Length::Unknown);
                self.put(P::Size, weight, Value::Length(size));
            }
            "display" => {
                let display = match value {
                    "none" => Display::None,
                    "inline" | "contents" => Display::Inline,
                    _ => Display::Box,
                };
                self.put(P::Display, weight, Value::Display(display));
            }
            "visibility" if value != "inherit" => {
                let hidden = matches!(value, "hidden" | "collapse");
                self.put(P::Hidden, weight, Value::Flag(hidden));
            }
            "content-visibility" if value == "hidden" => {
                self.put(P::Display, weight, Value::Display(Display::None));
            }
            "opacity" => {
                let part = number(value)
                    .is_some_and(|(part, unit)| part <= if unit == "%" { 5.0 } else { 0.05 });
                self.put(P::Faint, weight, Value::Flag(part));
            }
            "color" | "-webkit-text-fill-color" => {
                if !matches!(value, "inherit" | "currentcolor" | "unset" | "initial") {
                    let property = if name == "color" { P::Color } else { P::Fill };
                    self.put(property, weight, Value::Paint(paint(value)));
                }
            }
            "background-color" => self.put(P::Ground, weight, Value::Paint(paint(value))),
            "background" | "background-image" => {
                if let Some(ground) = ground(value) {
                    self.put(P::Ground, weight, Value::Paint(ground));
                }
            }
            "overflow" | "overflow-x" | "overflow-y" => {
                let cut = value
                    .split_ascii_whitespace()
                    .any(|one| matches!(one, "hidden" | "clip"));
                self.put(P::Cut, weight, Value::Flag(cut));
            }
            "position" => self.put(P::Out, weight, Value::Flag(value != "static")),
            "float" if value != "none" => {
                self.put(P::Display, weight, Value::Display(Display::Box));
            }
            "clip" | "clip-path" => self.put(P::Clip, weight, Value::Flag(nothing_left(value))),
            "filter" if value.starts_with("opacity(") => {
                let inside = value.trim_start_matches("opacity(");
                self.declare("opacity", inside.trim_end_matches(')'), weight);
            }
            "transform" | "scale" => {
                let moved = value.split_once("translate").is_some_and(|(_, to)| {
                    let inside = to.split_once('(').map_or("", |two| two.1);
                    inside.split(',').any(|one| {
                        length(one.trim())
                            .dots()
                            .is_some_and(|dots| dots.abs() >= 5000.0)
                    })
                });
                let zero = match value.split_once("scale") {
                    Some((_, scale)) => {
                        let inside = scale.split_once('(').map_or("", |two| two.1);
                        number(inside.trim()).is_some_and(|(scale, _)| scale.abs() <= 0.05)
                    }
                    None => name == "scale" && number(value).is_some_and(|two| two.0 <= 0.05),
                };
                self.put(P::Scale, weight, Value::Flag(zero || moved));
            }
            _ => {}
        }
    }

    /// Leaves only what shows something: for a rule of which it is not sure that it is meant.
    fn shown_only(&mut self) {
        for slot in &mut self.0 {
            let Some((_, value)) = slot else { continue };
            match value {
                Value::Flag(true) | Value::Display(Display::None) => *slot = None,
                Value::Flag(false) | Value::Display(_) => {}
                Value::Length(length) => *length = Length::Unknown,
                Value::Paint(paint) => *paint = Paint::Unknown,
            }
        }
    }
}

/// `rect(0 0 0 0)`, `inset(50%)`, `circle(0)`: nothing is left of the element.
fn nothing_left(value: &str) -> bool {
    let Some((shape, inside)) = value.split_once('(') else {
        return false;
    };
    let mut numbers = inside
        .trim_end_matches(')')
        .split([' ', ','])
        .filter(|one| !one.is_empty())
        .map(|one| number(one).map_or(f32::MAX, |two| two.0));
    match shape.trim() {
        "rect" => numbers.all(|one| one.abs() <= 1.0),
        "inset" => numbers
            .next()
            .is_some_and(|one| (50.0..=100.0).contains(&one)),
        "circle" | "ellipse" => numbers.next() == Some(0.0),
        _ => false,
    }
}

/// A number and its unit.
fn number(value: &str) -> Option<(f32, &str)> {
    let end = value
        .find(|c: char| !c.is_ascii_digit() && !matches!(c, '.' | '+' | '-'))
        .unwrap_or(value.len());
    let (number, unit) = value.split_at_checked(end)?;
    let number: f32 = number.parse().ok()?;
    let unit = unit.split([' ', ')', ',']).next().unwrap_or_default();
    Some((number, unit))
}

fn length(value: &str) -> Length {
    let Some((number, unit)) = number(value) else {
        return Length::Unknown;
    };
    let dots = match unit {
        // Without a unit it is nothing at all, or dots in old programs.
        "px" | "" => 1.0,
        "pt" => 4.0 / 3.0,
        "pc" | "rem" => 16.0,
        "in" => 96.0,
        "cm" => 37.8,
        "mm" => 3.78,
        "vw" => 12.0,
        "vh" => 8.0,
        "em" => return Length::Part(number),
        "ex" | "ch" => return Length::Part(number / 2.0),
        "%" if number == 0.0 => 1.0,
        _ => return Length::Unknown,
    };
    Length::Dots(number * dots)
}

/// A size of letters. None if this is none.
fn letters(value: &str) -> Option<Length> {
    if let Some((part, "%")) = number(value) {
        return Some(Length::Part(part / 100.0));
    }
    Some(match value {
        "xx-small" => Length::Dots(9.0),
        "x-small" => Length::Dots(10.0),
        "small" => Length::Dots(13.0),
        "medium" | "initial" => Length::Dots(16.0),
        "large" | "x-large" | "xx-large" => Length::Dots(20.0),
        "smaller" => Length::Part(0.83),
        "larger" => Length::Part(1.2),
        // `font: 700 14px Arial`: the weight is no size.
        _ => match number(value) {
            Some((number, unit)) if !unit.is_empty() || number == 0.0 => length(value),
            _ => return None,
        },
    })
}

/// The colour in `background`. None if it says nothing of one.
fn ground(value: &str) -> Option<Paint> {
    if value.contains("url(") || value.contains("gradient") || value.contains("image") {
        return Some(Paint::Unknown);
    }
    if value.contains('(') {
        return Some(paint(value));
    }
    value
        .split_ascii_whitespace()
        .map(paint)
        .find(|one| *one != Paint::Unknown)
}

fn paint(value: &str) -> Paint {
    let value = value.trim();
    if let Some(hex) = value.strip_prefix('#') {
        return from_hex(hex);
    }
    if let Some((name, inside)) = value.split_once('(') {
        let numbers: Vec<(f32, &str)> = inside
            .split([' ', ',', '/', ')'])
            .filter(|one| !one.is_empty())
            .take(4)
            .map_while(number)
            .collect();
        let [first, second, third, rest @ ..] = numbers.as_slice() else {
            return Paint::Unknown;
        };
        let alpha = rest.first().map_or(
            1.0,
            |(part, unit)| if *unit == "%" { part / 100.0 } else { *part },
        );
        if alpha <= 0.05 {
            return Paint::Clear;
        }
        if alpha < 0.95 {
            return Paint::Unknown;
        }
        let of = |(part, unit): &(f32, &str)| {
            let part = if *unit == "%" { part * 2.55 } else { *part };
            part.round().clamp(0.0, 255.0) as u8
        };
        return match name.trim() {
            "rgb" | "rgba" => Paint::Of([of(first), of(second), of(third)]),
            // White, black and grey: there the colour itself means nothing.
            "hsl" | "hsla" if second.0 == 0.0 || third.0 <= 1.0 || third.0 >= 99.0 => {
                Paint::Of([of(&(third.0, "%")); 3])
            }
            _ => Paint::Unknown,
        };
    }
    let known = match value {
        "transparent" => return Paint::Clear,
        "white" => 0xFF_FFFF,
        "black" => 0,
        "red" => 0xFF_0000,
        "lime" => 0x00_FF00,
        "blue" => 0x00_00FF,
        "yellow" => 0xFF_FF00,
        "aqua" | "cyan" => 0x00_FFFF,
        "fuchsia" | "magenta" => 0xFF_00FF,
        "green" => 0x00_8000,
        "navy" => 0x00_0080,
        "maroon" => 0x80_0000,
        "olive" => 0x80_8000,
        "purple" => 0x80_0080,
        "teal" => 0x00_8080,
        "gray" | "grey" => 0x80_8080,
        "silver" => 0xC0_C0C0,
        "orange" => 0xFF_A500,
        "lightgray" | "lightgrey" => 0xD3_D3D3,
        "darkgray" | "darkgrey" => 0xA9_A9A9,
        "gainsboro" => 0xDC_DCDC,
        "whitesmoke" => 0xF5_F5F5,
        "snow" => 0xFF_FAFA,
        "ghostwhite" => 0xF8_F8FF,
        "floralwhite" => 0xFF_FAF0,
        "ivory" => 0xFF_FFF0,
        "azure" => 0xF0_FFFF,
        "mintcream" => 0xF5_FFFA,
        "aliceblue" => 0xF0_F8FF,
        "honeydew" => 0xF0_FFF0,
        "seashell" => 0xFF_F5EE,
        "lightyellow" => 0xFF_FFE0,
        // Old pages leave the `#` out.
        _ if value.len() == 6 => return from_hex(value),
        _ => return Paint::Unknown,
    };
    let [_, red, green, blue] = u32::to_be_bytes(known);
    Paint::Of([red, green, blue])
}

fn from_hex(hex: &str) -> Paint {
    let digits: Option<Vec<u8>> = hex
        .chars()
        .take(9)
        .map(|digit| {
            digit
                .to_digit(16)
                .and_then(|digit| u8::try_from(digit).ok())
        })
        .collect();
    let of = |rgb: [u8; 3], alpha: u8| match alpha {
        0..=12 => Paint::Clear,
        243..=255 => Paint::Of(rgb),
        _ => Paint::Unknown,
    };
    match digits.unwrap_or_default().as_slice() {
        [r, g, b] => of([r * 17, g * 17, b * 17], 255),
        [r, g, b, a] => of([r * 17, g * 17, b * 17], a * 17),
        [r, s, g, h, b, c] => of([r * 16 + s, g * 16 + h, b * 16 + c], 255),
        [r, s, g, h, b, c, a, d] => of([r * 16 + s, g * 16 + h, b * 16 + c], a * 16 + d),
        _ => Paint::Unknown,
    }
}

/// How letters in an element look, with what is above it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Seen {
    /// It and all that is in it are gone.
    gone: bool,
    /// `visibility:hidden`: what is in it may be shown again.
    unseen: bool,
    /// The size of the letters, in dots.
    size: f32,
    color: Paint,
    ground: Paint,
}

impl Default for Seen {
    fn default() -> Self {
        Self {
            gone: false,
            unseen: false,
            size: 16.0,
            // Nobody has said it: whatever it is, it can be seen.
            color: Paint::Unknown,
            ground: Paint::Of([255; 3]),
        }
    }
}

impl Seen {
    /// Whether nobody sees the letters.
    pub(crate) fn hidden(&self) -> bool {
        let same = match (self.color, self.ground) {
            (Paint::Clear, _) => true,
            (Paint::Of(color), Paint::Of(ground)) => {
                let apart = color.iter().zip(ground).map(|(a, b)| a.abs_diff(b));
                apart.map(u32::from).sum::<u32>() <= 30
            }
            _ => false,
        };
        self.gone || self.unseen || self.size <= 2.0 || same
    }

    /// The same for an element in this one.
    fn within(&self, look: &Look, what: Shape) -> Self {
        use Property as P;
        let mut seen = *self;
        let display = match look.get(P::Display) {
            Some(Value::Display(display)) => display,
            _ if what == Shape::Inline => Display::Inline,
            _ => Display::Box,
        };
        // A height of nothing cuts only with this, and not in a cell, which grows with what is in it.
        let cuts = look.flag(P::Cut)
            && what != Shape::Table
            && (display == Display::Box || look.flag(P::Out));
        let small = |property: P| look.dots(property).is_some_and(|dots| dots <= 1.0);
        let far = |property: P| look.dots(property).is_some_and(|dots| dots <= -500.0);
        seen.gone |= display == Display::None
            || look.flag(P::Faint)
            || look.flag(P::Clip)
            || look.flag(P::Scale)
            || cuts
                && [P::Width, P::Height, P::MaxWidth, P::MaxHeight]
                    .into_iter()
                    .any(small)
            || look.flag(P::Out)
                && ([P::Left, P::Right, P::Top, P::Bottom].into_iter().any(far)
                    || look.dots(P::Left).is_some_and(|dots| dots >= 5000.0))
            || [P::MarginLeft, P::MarginTop, P::Indent]
                .into_iter()
                .any(far);
        if let Some(Value::Flag(hidden)) = look.get(P::Hidden) {
            seen.unseen = hidden;
        }
        match look.get(P::Size) {
            Some(Value::Length(Length::Dots(dots))) => seen.size = dots,
            Some(Value::Length(Length::Part(part))) => seen.size *= part,
            Some(_) => seen.size = 16.0,
            None => {}
        }
        // Programs give links a colour of their own, and some begin anew in tables.
        if matches!(what, Shape::Link | Shape::NewTable) {
            seen.color = Paint::Unknown;
        }
        if let Some(color) = look.paint(P::Fill).or_else(|| look.paint(P::Color)) {
            seen.color = color;
        }
        match look.paint(P::Ground) {
            Some(Paint::Clear) | None => {}
            Some(ground) => seen.ground = ground,
        }
        if look.flag(P::Out) {
            // It may lie on something else.
            seen.ground = look.paint(P::Ground).unwrap_or(Paint::Unknown);
        }
        seen
    }
}

/// What an element is before any style.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shape {
    Inline,
    Link,
    Block,
    /// A row or a cell.
    Table,
    NewTable,
}

/// A selector of one element, without its first part: `div.a#b`.
#[derive(Debug, Default)]
struct More {
    name: String,
    id: String,
    classes: Vec<String>,
}

/// The rules of the style sheets in a page that can hide something.
#[derive(Debug, Default)]
pub(crate) struct Sheet {
    ids: HashMap<String, Look>,
    classes: HashMap<String, Look>,
    names: HashMap<String, Look>,
    all: Option<Look>,
    /// Those that ask for several things at once.
    others: Vec<(More, Look)>,
    /// How many rules there were.
    order: u32,
}

/// More such rules are not looked at, for each is asked at each element.
const OTHERS: usize = 200;
/// More rules than these that can hide something are not looked at.
const RULES: u32 = 5000;
/// More classes of one element, or of one selector, are not looked at.
const CLASSES: usize = 50;

/// What an element says of itself.
pub(crate) struct About<'a> {
    pub(crate) name: &'a str,
    pub(crate) id: &'a str,
    pub(crate) class: &'a str,
    /// Its own style, in small letters, as [`css::scan`] gives it.
    pub(crate) style: &'a str,
    pub(crate) shape: Shape,
    pub(crate) hidden: bool,
    pub(crate) color: Option<&'a str>,
    pub(crate) ground: Option<&'a str>,
    /// It has a size for its letters without a style.
    pub(crate) sized: bool,
    /// It has a picture behind it.
    pub(crate) picture: bool,
}

impl Sheet {
    /// How an element looks in one that looks like `above`.
    pub(crate) fn seen(&self, above: Seen, one: &About<'_>) -> Seen {
        use Property as P;
        let mut look = Look::default();
        if one.hidden {
            look.put(P::Display, 0, Value::Display(Display::None));
        }
        if let Some(color) = one.color {
            let color = paint(&color.to_ascii_lowercase());
            look.put(P::Color, 0, Value::Paint(color));
        }
        if let Some(ground) = one.ground {
            let ground = paint(&ground.to_ascii_lowercase());
            look.put(P::Ground, 0, Value::Paint(ground));
        }
        if one.sized {
            look.put(P::Size, 0, Value::Length(Length::Dots(16.0)));
        }
        if self.order > 0 {
            self.rules(&mut look, one);
        }
        if !one.style.is_empty() {
            look.read(one.style, INLINE);
        }
        if one.picture {
            look.put(P::Ground, u32::MAX, Value::Paint(Paint::Unknown));
        }
        above.within(&look, one.shape)
    }

    fn rules(&self, look: &mut Look, one: &About<'_>) {
        let classes = || one.class.split_ascii_whitespace().take(CLASSES);
        let found = self
            .all
            .iter()
            .chain(self.names.get(one.name))
            .chain(self.ids.get(one.id));
        found.for_each(|found| look.add(found));
        if !self.classes.is_empty() {
            for class in classes() {
                if let Some(found) = self.classes.get(class) {
                    look.add(found);
                }
            }
        }
        for (more, found) in &self.others {
            let fits = (more.name.is_empty() || more.name == one.name)
                && (more.id.is_empty() || more.id == one.id)
                && more
                    .classes
                    .iter()
                    .all(|class| classes().any(|one| one == class));
            if fits {
                look.add(found);
            }
        }
    }

    /// Reads a style sheet, in its order behind those before.
    pub(crate) fn read(&mut self, sheet: &str) {
        let clean = css::scan(sheet, &mut |_| {});
        let mut rest = clean.as_ref();
        while let Some(at) = rest.find(['{', '}', ';']) {
            let (head, tail) = rest.split_at(at);
            let mark = tail.as_bytes().first().copied();
            let tail = tail.get(1..).unwrap_or_default();
            // Old pages hide the sheet in a comment of HTML.
            let head = head
                .trim()
                .trim_start_matches("<!--")
                .trim_start_matches("-->")
                .trim();
            if mark != Some(b'{') {
                // The end of a block that is read as if it was not there, or a rule such as `@import`.
                rest = tail;
                continue;
            }
            if head.starts_with('@') {
                rest = if holds(&head.to_ascii_lowercase()) {
                    tail
                } else {
                    behind_block(tail)
                };
                continue;
            }
            let end = tail.find('}').unwrap_or(tail.len());
            let body = tail.get(..end).unwrap_or_default();
            rest = tail.get(end + 1..).unwrap_or_default();
            self.rule(head, body);
        }
    }

    fn rule(&mut self, selectors: &str, body: &str) {
        let mut plain = Look::default();
        plain.read(&body.to_ascii_lowercase(), 0);
        if plain.0.iter().all(Option::is_none) {
            return;
        }
        for selector in selectors.split(',') {
            if self.order >= RULES {
                return;
            }
            self.order += 1;
            let (more, sure) = selector_of(selector.trim());
            if more.classes.len() > CLASSES {
                continue;
            }
            // How exactly it names something, then the order.
            let parts = |count: usize| u32::try_from(count.min(9)).unwrap_or(9);
            let exact = 100 * u32::from(!more.id.is_empty())
                + 10 * parts(more.classes.len())
                + u32::from(!more.name.is_empty());
            let weight = exact << 16 | self.order;
            let mut look = plain;
            for slot in look.0.iter_mut().flatten() {
                slot.0 |= weight;
            }
            if !sure {
                look.shown_only();
            }
            let single = usize::from(!more.id.is_empty())
                + more.classes.len()
                + usize::from(!more.name.is_empty());
            let slot = match more {
                _ if single > 1 => {
                    if self.others.len() < OTHERS {
                        self.others.push((more, look));
                    }
                    continue;
                }
                More { name, .. } if !name.is_empty() => self.names.entry(name).or_default(),
                More { id, .. } if !id.is_empty() => self.ids.entry(id).or_default(),
                More { classes, .. } => match classes.into_iter().next() {
                    Some(class) => self.classes.entry(class).or_default(),
                    None => self.all.get_or_insert_default(),
                },
            };
            slot.add(&look);
        }
    }
}

/// The last element a selector names, and whether that is all it asks for.
fn selector_of(selector: &str) -> (More, bool) {
    let last = selector
        .rsplit(|c: char| c.is_whitespace() || matches!(c, '>' | '+' | '~'))
        .next()
        .unwrap_or_default();
    let mut sure = last.len() == selector.len();
    let mut more = More::default();
    let mut rest = last;
    let mut sign = ' ';
    while !rest.is_empty() || sign != ' ' {
        let end = rest.find(['.', '#', ':', '[']).unwrap_or(rest.len());
        let (word, tail) = rest.split_at(end);
        match sign {
            ' ' => more.name = word.trim_matches('*').to_ascii_lowercase(),
            '.' => more.classes.push(word.to_owned()),
            '#' => more.id = word.to_owned(),
            // `:hover` and `[title]` cannot be told here.
            _ => {
                sure = false;
                break;
            }
        }
        let mut letters = tail.chars();
        sign = letters.next().unwrap_or(' ');
        rest = letters.as_str();
    }
    (more, sure)
}

/// Whether what is in the block of such a rule counts: on a screen 1200 dots wide, with light colours.
fn holds(head: &str) -> bool {
    if head.starts_with("@supports") || head.starts_with("@layer") {
        return true;
    }
    head.strip_prefix("@media").is_some_and(on_screen)
}

/// Whether a list such as `screen and (min-width: 600px), print` means a wide screen.
pub(crate) fn on_screen(media: &str) -> bool {
    media.split(',').any(|one| {
        let words = one.split("and").map(str::trim);
        words.into_iter().all(|word| {
            let word = word.trim_start_matches("only ").trim();
            if matches!(word, "" | "all" | "screen" | "not print") {
                return true;
            }
            let inside = word.trim_matches(['(', ')', ' ']);
            let Some((name, value)) = inside.split_once(':') else {
                return false;
            };
            let dots = length(value.trim()).dots();
            match name.trim() {
                "min-width" | "min-device-width" => dots.is_some_and(|dots| dots <= 1200.0),
                "max-width" | "max-device-width" => dots.is_some_and(|dots| dots >= 1200.0),
                _ => false,
            }
        })
    })
}

/// What is behind the block that is open.
fn behind_block(rest: &str) -> &str {
    let mut depth = 1_usize;
    for (at, byte) in rest.bytes().enumerate() {
        match byte {
            b'{' => depth += 1,
            b'}' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return rest.get(at + 1..).unwrap_or_default();
        }
    }
    ""
}

/// Letters that nobody sees, out of a text: what is left, and what the letters of the "tags" block say, by which a
/// text can be written into another.
pub(crate) fn letters_seen(text: &str) -> (Cow<'_, str>, String) {
    let no_width = |letter: char| {
        matches!(
            letter,
            '\u{AD}' | '\u{200B}' | '\u{2060}'..='\u{2064}' | '\u{FEFF}'
        )
    };
    let tagged = |letter: char| matches!(letter, '\u{E0000}'..='\u{E007F}');
    if text.is_ascii() || !text.contains(|letter| no_width(letter) || tagged(letter)) {
        return (Cow::Borrowed(text), String::new());
    }
    let mut seen = String::with_capacity(text.len());
    let mut hidden = String::new();
    // The flags of Scotland and others are written so.
    let mut flag = false;
    for letter in text.chars() {
        if tagged(letter) {
            if flag {
                seen.push(letter);
            } else if let Some(letter) = u32::from(letter)
                .checked_sub(0xE0000)
                .and_then(char::from_u32)
                .filter(|letter| matches!(letter, ' '..='~'))
            {
                hidden.push(letter);
            }
            continue;
        }
        flag = letter == '\u{1F3F4}';
        if !no_width(letter) {
            seen.push(letter);
        }
    }
    (Cow::Owned(seen), hidden)
}
