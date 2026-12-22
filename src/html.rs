//! What a letter written as HTML says: its text, what is hidden in it, what it would load.

use std::collections::HashSet;
use std::convert::Infallible;

use html5gum::emitters::callback::{CallbackEmitter, CallbackEvent};
use html5gum::{Span, Tokenizer};

use crate::css;

/// What is in an HTML text. See [`page`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    /// What a person sees, as lines of plain text. Cells of a table are parted by a tab, quoted parts begin with `>`.
    pub text: String,
    /// What is written but not shown: `display:none`, letters of no size and the like. Often the preview for the list
    /// of messages; sometimes meant for a program that reads the message and not for a person.
    pub hidden: String,
    /// The pictures, in their order.
    pub pictures: Vec<Picture>,
    /// The links, in their order.
    pub links: Vec<Link>,
    /// Other things that showing it would load from outside: style sheets, fonts, frames, sounds.
    pub loads: Vec<String>,
    /// Pieces of `text` that the program which wrote it has marked, by where they begin and end.
    pub(crate) marked: Vec<Marked>,
}

impl Page {
    /// The ids of the attachments it shows.
    pub(crate) fn attached(&self) -> HashSet<&str> {
        let ids = self
            .pictures
            .iter()
            .filter_map(|picture| match &picture.from {
                From::Attached(id) => Some(id.as_str()),
                From::Outside(_) | From::Itself(_) | From::Nowhere(_) => None,
            });
        ids.collect()
    }
}

/// A picture in an HTML text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    /// Where it comes from.
    pub from: From,
    /// The words given for it, empty if there are none.
    pub alt: String,
    /// It is at most 3 dots high or wide: nobody is meant to see it. From outside, it tells the sender that and when the
    /// message was opened.
    pub tiny: bool,
}

/// Where a picture comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum From {
    /// From the net: whoever has it there learns who opens the message, and when.
    Outside(String),
    /// An attachment: its [`Attachment::id`](crate::Attachment::id).
    Attached(String),
    /// It is in the HTML itself, in this kind, such as `image/png`.
    Itself(String),
    /// Something else, as it is written: a file on the sender's computer, or nothing that means anything.
    Nowhere(String),
}

/// A link in an HTML text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    /// The words one sees.
    pub text: String,
    /// Where it leads, as written. It may be anything, also `javascript:`.
    pub to: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum What {
    /// An older message that is answered; with some programs also one that is passed on.
    Quote,
    /// One that is passed on.
    Forward,
    Signature,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Marked {
    pub(crate) what: What,
    /// The pieces in it are marked too: what stands between them is not quoted.
    parted: bool,
    pub(crate) from: usize,
    pub(crate) to: usize,
}

/// What an HTML text says, how a person would see it. Nothing in it is run or loaded.
///
/// Only what stands at the elements themselves is known, not what a style sheet does: text a style sheet hides is taken
/// for shown.
pub fn page(html: &str) -> Page {
    let mut maker = Maker::default();
    let emitter = &mut maker;
    let mut reader = CallbackEmitter::new(
        move |event: CallbackEvent<'_>, _: Span<()>| -> Option<Infallible> {
            emitter.event(&event);
            None
        },
    );
    reader.naively_switch_states(true);
    // It gives no tokens: all is done in the events.
    let Ok(()) = Tokenizer::new_with_emitter(html, reader).finish();
    maker.end()
}

/// The elements that matter here; all others are one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
enum Tag {
    Other,
    /// Any that begins a new line: `div` and its like.
    Block,
    P,
    Heading,
    Quote,
    List,
    Numbers,
    Item,
    Table,
    Row,
    Cell,
    Pre,
    Link,
    /// Its content is a style sheet.
    Style,
    /// Its content is no text of the page.
    Silent,
}

const TAGS: usize = Tag::Silent as usize + 1;

fn tag(name: &[u8]) -> Tag {
    match name {
        b"div" | b"section" | b"article" | b"header" | b"footer" | b"main" | b"nav" | b"aside"
        | b"address" | b"center" | b"form" | b"fieldset" | b"figure" | b"figcaption" | b"dl"
        | b"dt" | b"dd" | b"body" | b"caption" | b"details" | b"summary" | b"option" => Tag::Block,
        b"p" => Tag::P,
        b"h1" | b"h2" | b"h3" | b"h4" | b"h5" | b"h6" => Tag::Heading,
        b"blockquote" => Tag::Quote,
        b"ul" | b"menu" | b"dir" => Tag::List,
        b"ol" => Tag::Numbers,
        b"li" => Tag::Item,
        b"table" => Tag::Table,
        b"tr" => Tag::Row,
        b"td" | b"th" => Tag::Cell,
        b"pre" | b"listing" | b"xmp" => Tag::Pre,
        b"a" => Tag::Link,
        b"style" => Tag::Style,
        b"script" | b"title" | b"template" | b"iframe" | b"noembed" | b"noframes" | b"object" => {
            Tag::Silent
        }
        _ => Tag::Other,
    }
}

#[derive(Clone, Copy, Debug)]
struct Open {
    tag: Tag,
    hidden: bool,
    /// Its letters have no size; an element within may give them one again.
    flat: bool,
    /// The number of the next item in a list with numbers.
    next: u32,
    /// The marked piece that ends with it.
    mark: Option<usize>,
    /// The link that ends with it.
    link: Option<usize>,
}

/// The attributes of the element that is being read.
#[derive(Debug, Default)]
struct Given {
    name: Vec<u8>,
    key: Vec<u8>,
    all: Vec<(&'static str, String)>,
}

const KEPT: [&str; 15] = [
    "style",
    "class",
    "id",
    "href",
    "src",
    "srcset",
    "alt",
    "width",
    "height",
    "hidden",
    "background",
    "type",
    "start",
    "poster",
    "data",
];

impl Given {
    fn get(&self, key: &str) -> Option<&str> {
        self.all
            .iter()
            .find(|one| one.0 == key)
            .map(|one| one.1.as_str())
    }

    /// Only the first of the same name counts.
    fn put(&mut self, value: Option<&[u8]>) {
        let key = std::mem::take(&mut self.key);
        let Some(name) = KEPT.iter().find(|one| one.as_bytes() == key) else {
            return;
        };
        if self.get(name).is_none() {
            let value = String::from_utf8_lossy(value.unwrap_or_default()).into_owned();
            self.all.push((name, value));
        }
    }
}

#[derive(Debug, Default)]
struct Maker {
    page: Page,
    given: Given,
    open: Vec<Open>,
    /// How many of each are open.
    count: [usize; TAGS],
    /// How many of the open ones quote.
    quotes: usize,
    /// Line ends to be written before the next letter.
    ends: usize,
    /// Cells to be parted before the next letter.
    tabs: usize,
    /// Whether a space belongs before the next letter.
    space: bool,
    /// Nothing was written in this cell yet.
    fresh: bool,
    /// The style sheet that is being read.
    sheet: String,
    /// The marked pieces that run to the end.
    to_end: Vec<usize>,
}

/// As deep as quotes are shown.
const DEEPEST: usize = 8;
/// How far back an element is sought that a new one closes.
const BACK: usize = 64;
/// More links or pictures than these are left out.
const MANY: usize = 20_000;

impl Maker {
    fn event(&mut self, event: &CallbackEvent<'_>) {
        match event {
            CallbackEvent::OpenStartTag { name } => {
                self.given = Given {
                    name: name.to_vec(),
                    ..Given::default()
                };
            }
            CallbackEvent::AttributeName { name } => {
                if !self.given.key.is_empty() {
                    self.given.put(None);
                }
                self.given.key = name.to_vec();
            }
            CallbackEvent::AttributeValue { value } => self.given.put(Some(value)),
            CallbackEvent::CloseStartTag { .. } => {
                if !self.given.key.is_empty() {
                    self.given.put(None);
                }
                let given = std::mem::take(&mut self.given);
                self.begin(&given);
            }
            CallbackEvent::EndTag { name } => {
                self.given = Given::default();
                self.finish(name);
            }
            CallbackEvent::String { value } => self.string(&String::from_utf8_lossy(value)),
            CallbackEvent::Comment { .. }
            | CallbackEvent::Doctype { .. }
            | CallbackEvent::ProcessingInstruction { .. }
            | CallbackEvent::Error(_) => {}
        }
    }

    fn opened(&self, tag: Tag) -> usize {
        self.count.get(tag as usize).copied().unwrap_or_default()
    }

    fn hidden(&self) -> bool {
        self.open.last().is_some_and(|one| one.hidden || one.flat)
    }

    fn begin(&mut self, given: &Given) {
        let style = given.get("style").unwrap_or_default().to_ascii_lowercase();
        self.sources(given, &style);
        let name = given.name.as_slice();
        match name {
            b"br" => {
                // The end of a line that has nothing in it is an empty one.
                self.ends = (self.ends + 1).min(8);
                self.space = false;
                return;
            }
            b"hr" => {
                self.line(1);
                return;
            }
            b"img" | b"input" | b"meta" | b"link" | b"area" | b"base" | b"col" | b"embed"
            | b"source" | b"track" | b"wbr" | b"param" | b"keygen" | b"frame" | b"basefont"
            | b"bgsound" => return,
            _ => {}
        }
        let tag = tag(name);
        match tag {
            Tag::P
            | Tag::Block
            | Tag::Heading
            | Tag::List
            | Tag::Numbers
            | Tag::Table
            | Tag::Quote
            | Tag::Pre => {
                self.replace(Tag::P, &[Tag::Cell, Tag::Item, Tag::Quote, Tag::Block]);
            }
            Tag::Item => self.replace(Tag::Item, &[Tag::List, Tag::Numbers]),
            Tag::Cell => self.replace(Tag::Cell, &[Tag::Table]),
            Tag::Row => self.replace(Tag::Row, &[Tag::Table]),
            Tag::Link => self.replace(Tag::Link, &[Tag::Cell]),
            Tag::Other | Tag::Style | Tag::Silent => {}
        }
        let above = self.open.last().copied();
        let size = font_size(&style);
        let one = Open {
            tag,
            hidden: above.is_some_and(|above| above.hidden)
                || given.get("hidden").is_some()
                || conceals(&style),
            flat: size.map_or(above.is_some_and(|above| above.flat), |size| size == 0.0),
            next: given.get("start").and_then(|n| n.parse().ok()).unwrap_or(1),
            mark: None,
            link: None,
        };
        match tag {
            Tag::Block | Tag::Table | Tag::Pre => self.line(1),
            Tag::Row => {
                self.line(1);
                self.tabs = 0;
            }
            Tag::P => self.line(if tight(given, &style) { 1 } else { 2 }),
            Tag::Heading | Tag::Quote => self.line(2),
            Tag::List | Tag::Numbers => self.line(1),
            Tag::Item | Tag::Cell | Tag::Link | Tag::Other | Tag::Style | Tag::Silent => {}
        }
        self.open.push(one);
        if let Some(count) = self.count.get_mut(tag as usize) {
            *count += 1;
        }
        if tag == Tag::Quote {
            self.quotes += 1;
        }
        self.mark(given, &style);
        match tag {
            Tag::Item => self.item(),
            Tag::Cell => {
                // What stood in the cell before ends no line: the row goes on.
                let row = self.open.iter().rev().nth(1).map_or(1, |row| row.next);
                if row > 1 {
                    self.ends = 0;
                    self.tabs += 1;
                    self.space = false;
                }
                if let Some(row) = self.open.iter_mut().rev().nth(1) {
                    row.next = row.next.saturating_add(1);
                }
                self.fresh = true;
            }
            Tag::Link => {
                if let Some(to) = given.get("href")
                    && self.page.links.len() < MANY
                    && !self.hidden()
                {
                    self.page.links.push(Link {
                        text: String::new(),
                        to: to.trim().to_owned(),
                    });
                    let at = self.page.links.len() - 1;
                    if let Some(last) = self.open.last_mut() {
                        last.link = Some(at);
                    }
                }
            }
            _ => {}
        }
    }

    fn item(&mut self) {
        self.line(1);
        let list = self.open.iter_mut().rev().take(BACK).skip(1);
        let list = list
            .into_iter()
            .find(|one| matches!(one.tag, Tag::List | Tag::Numbers));
        let sign = match list {
            Some(list) if list.tag == Tag::Numbers => {
                let number = list.next;
                list.next = list.next.saturating_add(1);
                format!("{number}.")
            }
            _ => "-".to_owned(),
        };
        if !self.hidden() {
            self.word(&sign);
            self.space = true;
            self.fresh = true;
        }
    }

    /// Closes the nearest of a kind that is still open, for a new one takes its place; not beyond one of `within`.
    fn replace(&mut self, tag: Tag, within: &[Tag]) {
        if self.opened(tag) == 0 {
            return;
        }
        let found = self
            .open
            .iter()
            .rev()
            .take(BACK)
            .position(|one| one.tag == tag || within.contains(&one.tag));
        if let Some(back) = found
            && self
                .open
                .iter()
                .rev()
                .nth(back)
                .is_some_and(|one| one.tag == tag)
        {
            for _ in 0..=back {
                self.pop();
            }
        }
    }

    fn finish(&mut self, name: &[u8]) {
        if name == b"br" || name == b"p" && self.opened(Tag::P) == 0 {
            self.line(1);
            return;
        }
        let tag = tag(name);
        if self.opened(tag) == 0 {
            return;
        }
        // Elements of a table are closed only within it.
        while let Some(last) = self.open.last() {
            let found = last.tag == tag;
            let wall = last.tag == Tag::Cell
                && matches!(tag, Tag::Other | Tag::Block | Tag::P | Tag::Link);
            if wall && !found {
                break;
            }
            self.pop();
            if found {
                break;
            }
        }
    }

    fn pop(&mut self) {
        let Some(one) = self.open.pop() else { return };
        if let Some(count) = self.count.get_mut(one.tag as usize) {
            *count = count.saturating_sub(1);
        }
        let end = self.page.text.len();
        if let Some(mark) = one.mark.and_then(|at| self.page.marked.get_mut(at)) {
            mark.to = end;
        }
        match one.tag {
            Tag::Quote => {
                self.quotes = self.quotes.saturating_sub(1);
                self.line(2);
            }
            Tag::P => self.line(1),
            Tag::Heading => self.line(2),
            Tag::Block | Tag::List | Tag::Numbers | Tag::Item | Tag::Pre | Tag::Table => {
                self.line(1)
            }
            Tag::Row => {
                self.fresh = false;
                self.line(1);
                self.tabs = 0;
            }
            Tag::Cell => self.fresh = false,
            Tag::Style => {
                let sheet = std::mem::take(&mut self.sheet);
                css::scan(&sheet, &mut |address| self.load(address));
            }
            Tag::Link | Tag::Other | Tag::Silent => {}
        }
    }

    /// The next letter begins a new line, with an empty one before if `ends` is 2.
    fn line(&mut self, ends: usize) {
        self.space = false;
        // The first paragraph in a cell or an item stands on its line.
        if !self.fresh {
            self.ends = self.ends.max(ends);
        }
    }

    fn string(&mut self, text: &str) {
        if self.opened(Tag::Style) > 0 {
            self.sheet.push_str(text);
            return;
        }
        if self.opened(Tag::Silent) > 0 {
            return;
        }
        if self.hidden() {
            let hidden = &mut self.page.hidden;
            for word in text.split_ascii_whitespace() {
                if !hidden.is_empty() {
                    hidden.push(' ');
                }
                hidden.push_str(word);
            }
            return;
        }
        if self.opened(Tag::Pre) > 0 {
            let mut first = true;
            for line in text.split('\n') {
                if !first {
                    self.ends += 1;
                }
                first = false;
                let line = line.trim_end_matches('\r');
                if !line.is_empty() {
                    self.word(line);
                }
            }
            return;
        }
        let mut rest = text;
        while !rest.is_empty() {
            let end = rest
                .find(|c: char| c.is_ascii_whitespace())
                .unwrap_or(rest.len());
            let (word, tail) = rest.split_at(end);
            if !word.is_empty() {
                self.word(word);
            }
            let after = tail.trim_start_matches(|c: char| c.is_ascii_whitespace());
            if after.len() < tail.len() {
                self.space = true;
            }
            rest = after;
        }
    }

    /// Writes a word, and before it what has gathered.
    fn word(&mut self, word: &str) {
        let text = &mut self.page.text;
        if text.is_empty() {
            self.ends = 0;
            quote(text, self.quotes);
        } else if self.ends > 0 {
            trim(text);
            for at in 0..self.ends {
                text.push('\n');
                if at + 1 < self.ends && self.quotes > 0 {
                    quote(text, self.quotes);
                    trim(text);
                }
            }
            quote(text, self.quotes);
        }
        if self.tabs > 0 {
            trim(text);
            for _ in 0..self.tabs {
                text.push('\t');
            }
        } else if self.space
            && self.ends == 0
            && !text.is_empty()
            && !text.ends_with([' ', '\t', '\n'])
        {
            text.push(' ');
        }
        let blank = word.contains('\u{A0}');
        if blank {
            text.extend(word.chars().map(|c| if c == '\u{A0}' { ' ' } else { c }));
        } else {
            text.push_str(word);
        }
        if let Some(link) = self.open.iter().rev().take(8).find_map(|one| one.link)
            && let Some(link) = self.page.links.get_mut(link)
            && link.text.len() < 2000
        {
            if (self.space || self.ends > 0) && !link.text.is_empty() {
                link.text.push(' ');
            }
            link.text.push_str(word);
        }
        self.ends = 0;
        self.tabs = 0;
        self.space = false;
        self.fresh = false;
    }

    /// Marks that mail programs put at what they quote and at signatures.
    fn mark(&mut self, given: &Given, style: &str) {
        let class = given.get("class").unwrap_or_default().to_ascii_lowercase();
        let id = given.get("id").unwrap_or_default().to_ascii_lowercase();
        if class.is_empty() && id.is_empty() && style.is_empty() && given.name != b"blockquote" {
            return;
        }
        let has = |name: &str| class.split_ascii_whitespace().any(|one| one == name);
        let begins = |name: &str| {
            class
                .split_ascii_whitespace()
                .any(|one| one.starts_with(name))
        };
        // These are followed by what is quoted, in elements beside them.
        let attribution = has("gmail_attr");
        let rest = matches!(id.as_str(), "divrplyfwdmsg" | "x_divrplyfwdmsg" | "appendonsend" | "stopspelling")
            || has("moz-cite-prefix")
            || attribution && !self.within(What::Quote)
            || has("outlookmessageheader")
            // Outlook draws this line above the header of the message it answers.
            || given.name == b"div"
                && (style.contains("border-top:solid #e1e1e1 1.0pt")
                    || style.contains("border-top:solid #b5c4df 1.0pt"));
        let forward = has("moz-forward-container") || id == "isforwardcontent";
        let quote = has("gmail_quote")
            || attribution
            || has("gmail_extra")
            || has("yahoo_quoted")
            || has("protonmail_quote")
            || has("zmail_extra")
            || has("tutanota_quote")
            || has("alimail-quote")
            || begins("ntes-mailmaster-quote")
            || matches!(
                id.as_str(),
                "isreplycontent" | "reply-intro" | "replybody1" | "ntes-pcmail-quote"
            )
            || given.name == b"blockquote"
                && given
                    .get("type")
                    .is_some_and(|kind| kind.eq_ignore_ascii_case("cite"));
        let signature = has("gmail_signature")
            || has("moz-signature")
            || begins("protonmail_signature_block")
            || matches!(
                id.as_str(),
                "signature"
                    | "x_signature"
                    | "ms-outlook-mobile-signature"
                    | "applemailsignature"
                    | "applelinksignature"
                    | "ntes-pcmail-signature"
            )
            || begins("ntes-mailmaster-sign");
        let what = if forward {
            What::Forward
        } else if rest || quote {
            What::Quote
        } else if signature {
            What::Signature
        } else {
            return;
        };
        if self.page.marked.len() >= MANY || self.hidden() {
            return;
        }
        // Gmail puts the line "On … wrote:" and the quote into one box; whoever answers between the lines writes there too.
        let around = self.open.iter().rev().nth(1).and_then(|one| one.mark);
        let within_box = attribution || given.name == b"blockquote" && has("gmail_quote");
        let parts = around
            .filter(|_| within_box)
            .and_then(|at| self.page.marked.get_mut(at))
            .filter(|mark| mark.what == What::Quote);
        if let Some(around) = parts {
            around.parted |= given.name == b"blockquote";
        } else if self.within(what) {
            return;
        }
        let from = self.page.text.len();
        self.page.marked.push(Marked {
            what,
            parted: false,
            from,
            to: from,
        });
        let at = self.page.marked.len() - 1;
        if rest {
            self.to_end.push(at);
        } else if let Some(last) = self.open.last_mut() {
            last.mark = Some(at);
        }
    }

    /// Whether an open piece of this sort is marked already. Quotes to the end cover all that follows.
    fn within(&self, what: What) -> bool {
        !self.to_end.is_empty()
            || self
                .open
                .iter()
                .rev()
                .take(BACK)
                .filter_map(|one| self.page.marked.get(one.mark?))
                .any(|mark| mark.what == what || mark.what != What::Signature)
    }

    /// What this element would load.
    fn sources(&mut self, given: &Given, style: &str) {
        let name = given.name.as_slice();
        let small = |key: &str| {
            let said = given
                .get(key)
                .and_then(|n| n.trim().trim_end_matches("px").parse::<f64>().ok());
            let said = said.or_else(|| length(style, key));
            said.is_some_and(|size| size <= 3.0)
        };
        let tiny = small("width") || small("height");
        let mut found: Vec<(String, bool)> = Vec::new();
        // `image` is the picture of SVG, and an old name of `img`.
        if matches!(name, b"img" | b"input" | b"image") {
            if let Some(source) = given.get("src").or_else(|| given.get("href")) {
                found.push((source.to_owned(), tiny));
            }
            if let Some(set) = given.get("srcset") {
                let all = set
                    .split(", ")
                    .filter_map(|one| one.split_ascii_whitespace().next());
                found.extend(all.map(|one| (one.to_owned(), tiny)));
            }
        } else if let Some(source) = given.get("background") {
            found.push((source.to_owned(), false));
        }
        // As it is written: small letters would change an address.
        css::scan(given.get("style").unwrap_or_default(), &mut |address| {
            found.push((address.to_owned(), tiny));
        });
        let alt = given.get("alt").unwrap_or_default();
        for (source, tiny) in found {
            let source = source.trim();
            if source.is_empty() || self.page.pictures.len() >= MANY {
                continue;
            }
            self.page.pictures.push(Picture {
                from: origin(source),
                alt: alt.trim().to_owned(),
                tiny,
            });
        }
        let other = match name {
            b"iframe" | b"frame" | b"script" | b"embed" | b"audio" | b"video" | b"source"
            | b"track" => [given.get("src"), given.get("poster")],
            b"link" => [given.get("href"), None],
            b"object" => [given.get("data"), None],
            _ => [None, None],
        };
        for address in other.into_iter().flatten() {
            self.load(address);
        }
    }

    fn load(&mut self, address: &str) {
        if matches!(origin(address), From::Outside(_)) && self.page.loads.len() < MANY {
            self.page.loads.push(address.to_owned());
        }
    }

    fn end(mut self) -> Page {
        while !self.open.is_empty() {
            self.pop();
        }
        let end = self.page.text.len();
        for at in std::mem::take(&mut self.to_end) {
            if let Some(mark) = self.page.marked.get_mut(at) {
                mark.to = end;
            }
        }
        trim(&mut self.page.text);
        if !self.page.text.is_empty() {
            self.page.text.push('\n');
        }
        let end = self.page.text.len();
        for mark in &mut self.page.marked {
            mark.to = if mark.to + 1 >= end { end } else { mark.to };
        }
        self.page
            .marked
            .retain(|mark| mark.from < mark.to && !mark.parted);
        self.page
    }
}

/// Takes spaces and tabs from the end.
fn trim(text: &mut String) {
    let end = text.trim_end_matches([' ', '\t']).len();
    text.truncate(end);
}

fn quote(text: &mut String, depth: usize) {
    for _ in 0..depth.min(DEEPEST) {
        text.push('>');
    }
    if depth > 0 {
        text.push(' ');
    }
}

fn origin(source: &str) -> From {
    let start = |head: &str| {
        source
            .get(..head.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(head))
    };
    if start("http:") || start("https:") || start("//") || start("ftp:") {
        return From::Outside(source.to_owned());
    }
    if start("cid:") {
        let id = source.get(4..).unwrap_or_default();
        return From::Attached(percent(id));
    }
    if start("data:") {
        let kind = source.get(5..).unwrap_or_default();
        let kind = kind.split([';', ',']).next().unwrap_or_default();
        return From::Itself(kind.to_ascii_lowercase());
    }
    From::Nowhere(source.chars().take(1000).collect())
}

/// `%41` as `A`. What makes no text is left as it is.
pub(crate) fn percent(text: &str) -> String {
    if !text.contains('%') {
        return text.to_owned();
    }
    let mut out = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((first, tail)) = rest.split_first() {
        rest = tail;
        if *first == b'%'
            && let Some(byte) = tail.get(..2).and_then(crate::letters::pair)
        {
            out.push(byte);
            rest = tail.get(2..).unwrap_or_default();
        } else {
            out.push(*first);
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_owned())
}

/// The value of a property in a style of small letters.
fn property<'a>(style: &'a str, name: &str) -> Option<&'a str> {
    style.split(';').rev().find_map(|one| {
        let (key, value) = one.split_once(':')?;
        (key.trim() == name).then(|| value.trim().trim_end_matches("!important").trim())
    })
}

fn length(style: &str, name: &str) -> Option<f64> {
    let value = property(style, name)?;
    let end = value
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(value.len());
    // `1%` is not one dot, and `1em` not either.
    let unit = value.get(end..)?.trim();
    let number: f64 = value.get(..end)?.parse().ok()?;
    (matches!(unit, "" | "px" | "pt") || number == 0.0).then_some(number)
}

fn font_size(style: &str) -> Option<f64> {
    let value = property(style, "font-size")?;
    // A size in words, or in a unit that is no length here, is one that can be seen.
    Some(length(style, "font-size").unwrap_or(if value.is_empty() { return None } else { 12.0 }))
}

/// Whether a style hides its element.
fn conceals(style: &str) -> bool {
    !style.is_empty()
        && (property(style, "display") == Some("none")
            || property(style, "visibility")
                .is_some_and(|value| matches!(value, "hidden" | "collapse"))
            || length(style, "opacity") == Some(0.0)
            || length(style, "max-height") == Some(0.0)
            || length(style, "max-width") == Some(0.0))
}

/// Whether a paragraph has no empty line before it: those of Outlook, and those that say so.
fn tight(given: &Given, style: &str) -> bool {
    given
        .get("class")
        .is_some_and(|class| class.starts_with("Mso"))
        || length(style, "margin") == Some(0.0)
        || length(style, "margin-top") == Some(0.0)
}
