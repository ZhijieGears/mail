//! Taking a message apart: header fields, and parts within parts (RFC 5322, 2045, 2046).
//!
//! Where a message does not keep to the rules, other programs read it otherwise than this one: then it is told.

use std::borrow::Cow;

use memchr::memmem;

use crate::checked::uncomment;
use crate::error::Trouble;
use crate::letters;
use crate::params::Kind;
use crate::read::{Room, tidy};

/// A header field as it is written, on one line.
#[derive(Debug)]
pub(crate) struct Written<'a> {
    pub(crate) name: &'a str,
    pub(crate) value: Cow<'a, [u8]>,
}

/// A header and what is behind it.
#[derive(Debug, Default)]
pub(crate) struct Head<'a> {
    pub(crate) fields: Vec<Written<'a>>,
    pub(crate) body: &'a [u8],
    pub(crate) told: Vec<Trouble>,
}

/// The first line without its end, and what is behind it.
fn line(bytes: &[u8]) -> (&[u8], &[u8]) {
    let end = memchr::memchr(b'\n', bytes);
    let (line, rest) = bytes.split_at(end.unwrap_or(bytes.len()));
    let mut line = line;
    // Some programs write `\r\r\n`.
    while let Some(shorter) = line.strip_suffix(b"\r") {
        line = shorter;
    }
    (line, rest.get(1..).unwrap_or_default())
}

/// The name of the field a line begins. Space before the colon is an old way.
fn name(line: &[u8]) -> Option<&str> {
    let end = memchr::memchr(b':', line)?;
    let name = std::str::from_utf8(line.get(..end)?).ok()?.trim_ascii_end();
    let good = !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_graphic());
    good.then_some(name)
}

/// Whether this is a header field that messages have. One is enough to call it a message.
pub(crate) fn known(name: &str) -> bool {
    const NAMES: [&str; 16] = [
        "from",
        "to",
        "cc",
        "subject",
        "date",
        "message-id",
        "received",
        "return-path",
        "sender",
        "reply-to",
        "mime-version",
        "content-type",
        "delivered-to",
        "references",
        "in-reply-to",
        "bcc",
    ];
    NAMES.iter().any(|one| one.eq_ignore_ascii_case(name))
}

/// Whether this is a field that stands only in headers, so that a line of a letter is hardly one.
fn certain(name: &str) -> bool {
    let begins = |head: &str| {
        name.get(..head.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(head))
    };
    known(name)
        || begins("content-")
        || begins("x-")
        || begins("list-")
        || begins("arc-")
        || begins("dkim-")
        || begins("authentication-results")
}

/// Reads a header. It ends at the first empty line, or where a line can be no field.
pub(crate) fn head<'a>(bytes: &'a [u8], room: &mut Room) -> Head<'a> {
    let mut head = Head::default();
    let mut tell = |what: Trouble| {
        if !head.told.contains(&what) {
            head.told.push(what);
        }
    };
    let mut fields: Vec<(&str, &[u8])> = Vec::new();
    let mut rest = bytes;
    // The field that is open: its name and where its value begins.
    let mut open: Option<(&str, &[u8])> = None;
    let mut close =
        |open: &mut Option<(&'a str, &'a [u8])>, rest: &[u8], tell: &mut dyn FnMut(Trouble)| {
            let Some((name, from)) = open.take() else {
                return;
            };
            let used = bytes.len() - rest.len();
            if used > room.limits.header || room.fields == 0 {
                tell(Trouble::TooMuchHeader);
                return;
            }
            room.fields -= 1;
            fields.push((
                name,
                from.get(..from.len() - rest.len()).unwrap_or_default(),
            ));
        };
    while !rest.is_empty() {
        let (one, tail) = line(rest);
        if one.is_empty() {
            break;
        }
        if one.starts_with(b" ") || one.starts_with(b"\t") {
            // It goes on with the field before.
            if open.is_none() {
                tell(Trouble::BadHeader("line"));
            }
        } else if let Some(name) = name(one) {
            close(&mut open, rest, &mut tell);
            let colon = memchr::memchr(b':', rest).unwrap_or(0);
            open = Some((name, rest.get(colon + 1..).unwrap_or_default()));
        } else {
            tell(Trouble::BadHeader("line"));
            close(&mut open, rest, &mut tell);
            // A line that went astray in a header, or the first line of a letter that has none before it?
            if !name(line(tail).0).is_some_and(certain) {
                head.body = rest;
                break;
            }
        }
        rest = tail;
    }
    if head.body.is_empty() {
        close(&mut open, rest, &mut tell);
        head.body = line(rest).1;
    }
    head.fields = fields
        .into_iter()
        .map(|(name, value)| {
            let (value, lone) = unfold(value);
            if lone {
                tell(Trouble::BadLines);
            }
            Written { name, value }
        })
        .collect();
    head
}

/// The value of a field on one line. The bool says whether there is a `\r` in it without `\n`, which some programs take
/// for the end of a line and others do not.
fn unfold(value: &[u8]) -> (Cow<'_, [u8]>, bool) {
    let value = value.trim_ascii();
    if memchr::memchr2(b'\r', b'\n', value).is_none() {
        return (Cow::Borrowed(value), false);
    }
    let mut out = Vec::with_capacity(value.len());
    let mut lone = false;
    for one in value.split(|byte| *byte == b'\n') {
        let end = one
            .iter()
            .rposition(|byte| *byte != b'\r')
            .map_or(0, |at| at + 1);
        for byte in one.get(..end).unwrap_or_default() {
            lone |= *byte == b'\r';
            out.push(if *byte == b'\r' { b' ' } else { *byte });
        }
    }
    (Cow::Owned(out), lone)
}

/// How the bytes of a part are packed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Encoding {
    /// Not at all.
    #[default]
    Plain,
    Base64,
    Quoted,
    Uu,
    Unknown(String),
}

impl Encoding {
    fn read(value: &[u8]) -> Self {
        let value = uncomment(&String::from_utf8_lossy(value)).to_ascii_lowercase();
        let word = value
            .split(|letter: char| letter.is_whitespace() || letter == ';')
            .find(|word| !word.is_empty())
            .unwrap_or_default()
            .trim_matches('"');
        match word {
            "" | "7bit" | "8bit" | "binary" | "7-bit" | "8-bit" => Self::Plain,
            "base64" => Self::Base64,
            "quoted-printable" => Self::Quoted,
            "x-uuencode" | "uuencode" | "x-uue" | "uue" => Self::Uu,
            other => Self::Unknown(other.chars().take(40).collect()),
        }
    }
}

/// What a part is made of.
#[derive(Debug)]
pub(crate) enum Made<'a> {
    Parts(Vec<Part<'a>>),
    One,
}

/// In which view of the letter a part stands: some programs show the plain text, others the HTML.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Views {
    pub(crate) plain: bool,
    pub(crate) html: bool,
}

/// A part of a message.
#[derive(Debug)]
pub(crate) struct Part<'a> {
    /// Its number as in IMAP.
    pub(crate) number: String,
    /// What it says it is, as it is written; none if it does not say it, or nothing that is a kind.
    said: Option<Cow<'a, [u8]>>,
    /// What it is.
    pub(crate) kind: Kind,
    how: Option<Cow<'a, [u8]>>,
    pub(crate) encoding: Encoding,
    pub(crate) id: Option<String>,
    pub(crate) body: &'a [u8],
    pub(crate) made: Made<'a>,
    pub(crate) views: Views,
    pub(crate) told: Vec<Trouble>,
}

impl<'a> Part<'a> {
    /// `standard` is what a part is that does not say it.
    fn new(head: &Head<'a>, number: String, standard: &str) -> Self {
        let mut told = Vec::new();
        let mut first = |name: &'static str| {
            let mut all = head
                .fields
                .iter()
                .filter(|one| one.name.eq_ignore_ascii_case(name));
            let first = all.next()?;
            if all.next().is_some() {
                told.push(Trouble::RepeatedField(name));
            }
            Some(first.value.clone())
        };
        let mut said = first("Content-Type");
        let how = first("Content-Disposition");
        let encoding = first("Content-Transfer-Encoding");
        let id = first("Content-ID");
        let mut kind = said
            .as_deref()
            .map(|value| Kind::read(value, None).0)
            .unwrap_or_default();
        if !kind.name.contains('/') {
            let named = kind.get("name").is_some();
            standard.clone_into(&mut kind.name);
            if named {
                "application/octet-stream".clone_into(&mut kind.name);
            }
            said = None;
        }
        Self {
            number,
            said,
            kind,
            how,
            encoding: encoding.as_deref().map(Encoding::read).unwrap_or_default(),
            id: id
                .map(|id| tidy(&String::from_utf8_lossy(&id)))
                .map(|id| id.trim_matches(['<', '>', ' ']).to_owned())
                .filter(|id| !id.is_empty()),
            body: head.body,
            made: Made::One,
            views: Views::default(),
            told,
        }
    }

    /// What it says it is, its letters read with what the rest of the message says, and what it says of how it is to
    /// be shown.
    pub(crate) fn about(&mut self, hint: Option<&str>) -> Option<Kind> {
        let mut read = |value: &[u8], field: &'static str| {
            let (clean, first) = letters::clean(value, hint);
            let (mut kind, told) = Kind::read(&clean, hint);
            for one in &mut kind.about {
                one.1 = tidy(&one.1);
            }
            if first || told.letters {
                self.told.push(Trouble::OtherLetters("header"));
            }
            if told.gap {
                self.told.push(Trouble::BadHeader(field));
            }
            kind
        };
        if let Some(said) = &self.said {
            self.kind.about = read(said, "Content-Type").about;
        }
        self.how
            .as_deref()
            .map(|how| read(how, "Content-Disposition"))
    }

    /// The character set its first text names.
    pub(crate) fn charset(&self) -> Option<&str> {
        match &self.made {
            Made::Parts(all) => all.iter().find_map(Self::charset),
            Made::One if self.kind.name.starts_with("text/") => self.kind.get("charset"),
            Made::One => None,
        }
    }

    /// Whether it is to be shown at its place, and no file.
    fn shown(&self) -> bool {
        let file = self.how.as_deref().is_some_and(|how| {
            how.get(..10)
                .is_some_and(|start| start.eq_ignore_ascii_case(b"attachment"))
        });
        !file && matches!(self.kind.name.as_str(), "text/plain" | "text/html")
    }

    fn named(&self) -> bool {
        self.kind.get("name").is_some()
            || self.how.as_deref().is_some_and(|how| {
                let how = Kind::read(how, None).0;
                how.get("filename").is_some() || how.get("name").is_some()
            })
    }

    /// Finds which parts are the letter: the way of RFC 8621, 4.1.4. `views` are those that what comes next stands in.
    fn view(&mut self, first: bool, around: &str, choice: bool, views: &mut Views) {
        if let Made::Parts(parts) = &mut self.made {
            let mut views = *views;
            let own = self
                .kind
                .name
                .strip_prefix("multipart/")
                .unwrap_or_default();
            let choice = choice || own == "alternative";
            for (at, part) in parts.iter_mut().enumerate() {
                part.view(at == 0, own, choice, &mut views);
            }
            if own == "alternative"
                && views.plain
                && views.html
                && !parts.iter().any(Self::is_plain)
            {
                // It is there as HTML only.
                parts.iter_mut().for_each(Self::take_html);
            }
            return;
        }
        if !self.shown() || !first && (around == "related" || self.named()) {
            return;
        }
        let html = self.kind.name == "text/html";
        if around == "alternative" {
            self.views = Views { plain: !html, html };
            return;
        }
        if choice {
            // What stands beside it belongs to the same of the ways to choose from.
            if html {
                views.plain = false;
            } else {
                views.html = false;
            }
        }
        self.views = *views;
    }

    fn is_plain(&self) -> bool {
        match &self.made {
            Made::Parts(all) => all.iter().any(Self::is_plain),
            Made::One => self.views.plain,
        }
    }

    fn take_html(&mut self) {
        match &mut self.made {
            Made::Parts(all) => all.iter_mut().for_each(Self::take_html),
            Made::One => self.views.plain |= self.views.html,
        }
    }
}

/// The parts of a message, `number` before their own; `head` is the header of the message.
pub(crate) fn parts<'a>(head: &Head<'a>, number: &str, room: &mut Room) -> Part<'a> {
    let mut root = Part::new(head, number.to_owned(), "text/plain");
    room.parts = room.parts.saturating_sub(1);
    open(&mut root, room, room.deep);
    if matches!(root.made, Made::One) {
        root.number = join(number, 1);
    }
    let mut views = Views {
        plain: true,
        html: true,
    };
    root.view(true, "", false, &mut views);
    root
}

pub(crate) fn join(above: &str, at: usize) -> String {
    if above.is_empty() {
        at.to_string()
    } else {
        format!("{above}.{at}")
    }
}

/// Takes a part with others in it apart.
fn open(part: &mut Part<'_>, room: &mut Room, depth: usize) {
    if !part.kind.name.starts_with("multipart/") {
        return;
    }
    let wide = depth >= room.limits.depth;
    if wide {
        part.told.push(Trouble::TooDeep);
        return;
    }
    let body = part.body;
    let said = part.kind.get("boundary").unwrap_or_default().trim_end();
    let mut found = if said.is_empty() {
        Pieces::default()
    } else {
        pieces(body, said.as_bytes(), room.parts)
    };
    if found.all.is_empty() {
        if body.trim_ascii().is_empty() {
            part.told.push(Trouble::CutShort);
            part.made = Made::Parts(Vec::new());
            return;
        }
        part.told.push(Trouble::BadBoundary);
        match likely(body) {
            Some(boundary) => found = pieces(body, boundary, room.parts),
            None => {
                // Then it is one text.
                "text/plain".clone_into(&mut part.kind.name);
                part.said = None;
                return;
            }
        }
    } else if found.after {
        part.told.push(Trouble::BadBoundary);
    }
    if !found.closed && !found.full {
        part.told.push(Trouble::CutShort);
    }
    if found.full {
        part.told.push(Trouble::TooManyParts);
    }
    let standard = if part.kind.name == "multipart/digest" {
        "message/rfc822"
    } else {
        "text/plain"
    };
    room.parts -= found.all.len().min(room.parts);
    let mut all = Vec::with_capacity(found.all.len());
    for (at, piece) in found.all.into_iter().enumerate() {
        let head = head(piece, room);
        let mut inner = Part::new(&head, join(&part.number, at + 1), standard);
        inner.told.extend(head.told);
        open(&mut inner, room, depth + 1);
        all.push(inner);
    }
    part.made = Made::Parts(all);
}

#[derive(Default)]
struct Pieces<'a> {
    all: Vec<&'a [u8]>,
    /// The last one ends where it says.
    closed: bool,
    /// A part stands behind the end.
    after: bool,
    /// There are more than allowed.
    full: bool,
}

/// Cuts at the lines `--boundary`. A line that only begins with it is none.
fn pieces<'a>(body: &'a [u8], boundary: &[u8], most: usize) -> Pieces<'a> {
    let mut found = Pieces::default();
    // Where the piece begins that is open.
    let mut from: Option<usize> = None;
    let begin = body.starts_with(b"--").then_some(0);
    let others = memmem::find_iter(body, b"\n--").map(|at| at + 1);
    for at in begin.into_iter().chain(others) {
        let rest = body.get(at + 2..).unwrap_or_default();
        let Some(rest) = rest.strip_prefix(boundary) else {
            continue;
        };
        let (tail, after) = line(rest);
        let (end, tail) = match tail.strip_prefix(b"--") {
            Some(tail) => (true, tail),
            None => (false, tail),
        };
        if !tail.trim_ascii().is_empty() {
            continue;
        }
        if let Some(from) = from.take() {
            let piece = body.get(from..at.max(from)).unwrap_or_default();
            let piece = piece.strip_suffix(b"\n").unwrap_or(piece);
            found.all.push(piece.strip_suffix(b"\r").unwrap_or(piece));
        }
        if end {
            found.closed = true;
        } else {
            if found.all.len() >= most {
                found.full = true;
                return found;
            }
            // More parts behind the end are read all the same, and told. Mere text there means nothing: RFC 2046, 5.1.1.
            found.after |= found.closed;
            found.closed = false;
            from = Some(body.len() - after.len());
        }
    }
    if let Some(from) = from {
        found.all.push(body.get(from..).unwrap_or_default());
    }
    found
}

/// What the boundary seems to be if the message names none that is there: the first line that begins with `--`, if it
/// comes again.
fn likely(body: &[u8]) -> Option<&[u8]> {
    let mut rest = body;
    let mut first: Option<&[u8]> = None;
    while !rest.is_empty() {
        let (one, tail) = line(rest);
        rest = tail;
        let Some(one) = one.trim_ascii_end().strip_prefix(b"--") else {
            continue;
        };
        match first {
            None if one.iter().any(|byte| *byte != b'-') && one.len() <= 200 => first = Some(one),
            Some(first)
                if one
                    .strip_prefix(first)
                    .is_some_and(|end| matches!(end, b"" | b"--")) =>
            {
                return Some(first);
            }
            _ => {}
        }
    }
    None
}
