//! From the bytes of a message to what it says.

use jiff::civil;
use jiff::tz::{Offset, TimeZone};
use mail_parser::{
    Address as Heard, AddressList, DecodeProblems, HeaderForm, HeaderName, MessageParser,
    MessagePart, MessageRef, PartFlags, PartKind,
};

use crate::checked::uncomment;
use crate::error::{Error, Trouble};
use crate::html::{self, From};
use crate::letters;
use crate::message::{Address, Attachment, Field, Message, Place};
use crate::name;
use crate::params::Kind;

/// How much of a message is read. What is beyond it is left out, and said in [`Message::problems`]; only for `input`
/// it is an error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Bytes of the message. 100 MiB.
    pub input: usize,
    /// Bytes of all parts together once unpacked. A message within a message counts again. 200 MiB.
    pub decoded: usize,
    /// How deep parts and messages stand within others, from 1 to 100. 30.
    pub depth: usize,
    /// How many parts there are, those of messages within it too. 2000.
    pub parts: usize,
    /// How many header fields there are in all parts. 10,000.
    pub fields: usize,
    /// Bytes of the header of one part. 1 MiB.
    pub header: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            input: 100 << 20,
            decoded: 200 << 20,
            depth: 30,
            parts: 2000,
            fields: 10_000,
            header: 1 << 20,
        }
    }
}

/// Reads a message: an `.eml` file, or what a mailbox gives. With the feature `outlook` also a `.msg` file and a
/// `winmail.dat`: it is told by what is in it.
///
/// What is damaged is said in [`Message::problems`], and all else is read.
///
/// # Errors
/// If it is too large, or no message at all.
pub fn read(bytes: &[u8], limits: &Limits) -> Result<Message, Error> {
    if bytes.len() > limits.input {
        return Err(Error::TooLarge);
    }
    let mut room = Room {
        left: limits.decoded,
        limits: *limits,
    };
    if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]) {
        #[cfg(feature = "outlook")]
        return crate::outlook::msg(bytes, &mut room);
        #[cfg(not(feature = "outlook"))]
        return Err(Error::Outlook);
    }
    if bytes.starts_with(&[0x78, 0x9F, 0x3E, 0x22]) {
        #[cfg(feature = "outlook")]
        return crate::outlook::tnef(bytes, &mut room);
        #[cfg(not(feature = "outlook"))]
        return Err(Error::Outlook);
    }
    internet(bytes, &mut room)
}

/// What may still be unpacked.
#[derive(Debug)]
pub(crate) struct Room {
    pub(crate) left: usize,
    pub(crate) limits: Limits,
}

impl Room {
    pub(crate) fn take(&mut self, bytes: usize) -> bool {
        match self.left.checked_sub(bytes) {
            Some(left) => {
                self.left = left;
                true
            }
            None => false,
        }
    }
}

/// Reads a message as the Internet writes them.
pub(crate) fn internet(bytes: &[u8], room: &mut Room) -> Result<Message, Error> {
    let bytes = start(bytes);
    let limits = room.limits;
    let parser = MessageParser::new()
        .unknown_headers(HeaderForm::Raw)
        .max_depth(limits.depth.clamp(1, 100))
        .max_parts(limits.parts)
        .max_headers(limits.fields)
        .max_header_size(limits.header);
    let parsed = parser.parse(bytes).ok_or(Error::NotMail)?;
    let root = parsed.root();
    if !root.headers().iter().any(|header| known(header.raw_name())) {
        return Err(Error::NotMail);
    }
    let full = parsed.parts().len() >= limits.parts;
    let mut reader = Reader { room, full };
    Ok(reader.message(root, "", None))
}

/// Leaves out what some programs put before a message: a byte order mark, empty lines, the line a mailbox file has.
fn start(mut bytes: &[u8]) -> &[u8] {
    bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    while let Some((b'\r' | b'\n', rest)) = bytes.split_first() {
        bytes = rest;
    }
    if bytes.starts_with(b"From ") || bytes.starts_with(b">From ") {
        let end = bytes.iter().position(|byte| *byte == b'\n');
        bytes = bytes
            .get(end.map_or(bytes.len(), |end| end + 1)..)
            .unwrap_or_default();
    }
    bytes
}

/// Whether this is a header field that messages have. One is enough to call it a message.
fn known(name: &str) -> bool {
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
    NAMES
        .iter()
        .any(|one| one.eq_ignore_ascii_case(name.trim()))
}

struct Reader<'r> {
    room: &'r mut Room,
    /// There were as many parts as are allowed.
    full: bool,
}

/// What a message is made of while it is read.
#[derive(Default)]
struct Body {
    text: String,
    html: String,
    /// Whether something was written as plain text that says something.
    plain: bool,
    /// Where in `text` what was made of HTML stands: nothing else is needed if there is no plain text.
    pages: bool,
    hint: Option<String>,
}

/// What stands around a part.
#[derive(Clone, Copy, PartialEq)]
enum Around {
    Nothing,
    Alternative,
    Signed,
    Report,
}

impl Reader<'_> {
    fn message(&mut self, from: MessageRef<'_>, number: &str, hint: Option<&str>) -> Message {
        let mut message = Message::default();
        let mut body = Body {
            hint: charset_of(from).or_else(|| hint.map(str::to_owned)),
            ..Body::default()
        };
        self.head(from, &mut message, number, body.hint.as_deref());
        let root = from.root_part();
        let first = if matches!(root.kind(), PartKind::Multipart) {
            number.to_owned()
        } else {
            join(number, 1)
        };
        self.part(root, &first, Around::Nothing, &mut message, &mut body);
        if !body.plain && !body.pages && !body.html.trim().is_empty() {
            // Beside the HTML there is an empty text: the letter is in the HTML only.
            body.text = html::page(&body.html).text;
        }
        message.text = body.text;
        // PGP without MIME: the letter itself is packed text.
        if message.text.contains("-----BEGIN PGP MESSAGE-----") {
            message.tell(Trouble::Encrypted, &first);
        }
        #[cfg(feature = "outlook")]
        if message.text.trim().is_empty() {
            // Outlook may put the letter itself into the `winmail.dat`.
            let letter = message.attachments.iter().find_map(|one| match one.place {
                Place::Unpacked => one.message.as_deref(),
                _ => None,
            });
            if let Some(letter) = letter {
                let (text, html) = (letter.text.clone(), letter.html.clone());
                message.text = text;
                body.html = html.unwrap_or(body.html);
            }
        }
        if !body.html.is_empty() {
            let page = html::page(&body.html);
            for one in &mut message.attachments {
                let named = one.id.as_deref().is_some_and(|id| {
                    page.pictures
                        .iter()
                        .any(|picture| matches!(&picture.from, From::Attached(cid) if cid == id))
                });
                if named && one.place == Place::File {
                    one.place = Place::Within;
                }
            }
            message.html = Some(body.html);
        }
        message
    }

    fn head(
        &mut self,
        from: MessageRef<'_>,
        message: &mut Message,
        number: &str,
        hint: Option<&str>,
    ) {
        let mut told = false;
        let mut date = 0;
        for header in from.headers().iter() {
            let name = header.raw_name().trim();
            let (clean, other) = letters::clean(header.raw_value(), hint);
            told |= other;
            let list = |all: &mut Vec<Address>, message: &mut Vec<Trouble>, field: &'static str| {
                let parsed = HeaderForm::Addresses.parse(&clean);
                if !all.is_empty() {
                    message.push(Trouble::RepeatedField(field));
                }
                let good = parsed
                    .value()
                    .as_address()
                    .is_none_or(|found| addresses(found, all));
                if !good {
                    message.push(Trouble::BadAddress(field));
                }
            };
            let ids = |all: &mut Vec<String>| {
                let parsed = HeaderForm::MessageIds.parse(&clean);
                if let Some(found) = parsed.value().as_text_list() {
                    all.extend(found.iter().map(tidy).filter(|id| !id.is_empty()));
                }
            };
            let text = || {
                let parsed = HeaderForm::Text.parse(&clean);
                tidy(parsed.value().as_text().unwrap_or_default())
            };
            let mut troubles = Vec::new();
            match name.to_ascii_lowercase().as_str() {
                "from" => list(&mut message.from, &mut troubles, "From"),
                "sender" => {
                    let mut all = Vec::new();
                    list(&mut all, &mut troubles, "Sender");
                    if message.sender.is_none() {
                        message.sender = all.into_iter().next();
                    } else {
                        troubles.push(Trouble::RepeatedField("Sender"));
                    }
                }
                "reply-to" => list(&mut message.reply_to, &mut troubles, "Reply-To"),
                "to" => list(&mut message.to, &mut troubles, "To"),
                "cc" => list(&mut message.cc, &mut troubles, "Cc"),
                "bcc" => list(&mut message.bcc, &mut troubles, "Bcc"),
                "subject" => {
                    if message.subject.is_empty() {
                        message.subject = text();
                    } else {
                        troubles.push(Trouble::RepeatedField("Subject"));
                    }
                }
                "date" => {
                    date += 1;
                    if date == 1 {
                        message.date = date_of(&String::from_utf8_lossy(&clean));
                        if message.date.is_none() {
                            troubles.push(Trouble::BadDate);
                        }
                    } else {
                        troubles.push(Trouble::RepeatedField("Date"));
                    }
                }
                "message-id" => {
                    let mut all = Vec::new();
                    ids(&mut all);
                    if message.id.is_none() {
                        message.id = all.into_iter().next();
                    } else {
                        troubles.push(Trouble::RepeatedField("Message-ID"));
                    }
                }
                "in-reply-to" => ids(&mut message.in_reply_to),
                "references" => ids(&mut message.references),
                _ => {}
            }
            message.fields.push(Field {
                name: name.to_owned(),
                value: text(),
            });
            for what in troubles {
                message.tell(what, number);
            }
        }
        if told {
            message.tell(Trouble::OtherLetters("header"), number);
        }
    }

    fn part(
        &mut self,
        part: MessagePart<'_>,
        number: &str,
        around: Around,
        message: &mut Message,
        body: &mut Body,
    ) {
        let flags = part.flags();
        if flags.contains(PartFlags::UNTERMINATED) {
            message.tell(Trouble::CutShort, number);
        }
        if flags.contains(PartFlags::FALLBACK_DELIMITER) {
            message.tell(Trouble::BadBoundary, number);
        }
        if flags.intersects(PartFlags::NESTING_LIMIT | PartFlags::LIMIT_REACHED) {
            let what = if self.full {
                Trouble::TooManyParts
            } else {
                Trouble::TooDeep
            };
            message.tell(what, number);
        }
        if flags.contains(PartFlags::HEADER_LIMIT) {
            message.tell(Trouble::TooMuchHeader, number);
        }
        let (kind, told) = kind(part, body.hint.as_deref());
        if told {
            message.tell(Trouble::OtherLetters("header"), number);
        }
        if matches!(part.kind(), PartKind::Multipart) {
            let inside = match kind.name.as_str() {
                "multipart/alternative" => Around::Alternative,
                "multipart/signed" => Around::Signed,
                "multipart/report" => Around::Report,
                "multipart/encrypted" => {
                    message.tell(Trouble::Encrypted, number);
                    Around::Nothing
                }
                _ => Around::Nothing,
            };
            let mut at = 0;
            for child in part.children() {
                at += 1;
                let inside = if inside == Around::Signed && at == 1 {
                    Around::Nothing
                } else {
                    inside
                };
                self.part(child, &join(number, at), inside, message, body);
            }
            return;
        }
        let is_letter = part.is_text() && (part.in_text_body() || part.in_html_body());
        if is_letter {
            self.letter(part, number, &kind, message, body);
            return;
        }
        self.attachment(part, number, kind, around, message, body);
    }

    /// The bytes of a part, unpacked; none if there is no more room.
    fn bytes(&mut self, part: MessagePart<'_>, number: &str, message: &mut Message) -> Vec<u8> {
        if !self.room.take(part.decoded_len()) {
            message.tell(Trouble::TooMuchContent, number);
            return Vec::new();
        }
        let (bytes, problems) = part.decoded_checked();
        if problems.contains(DecodeProblems::MALFORMED_TRANSFER_ENCODING) {
            message.tell(Trouble::BadEncoding, number);
        }
        if problems.contains(DecodeProblems::UNKNOWN_TRANSFER_ENCODING) {
            let how = part.content_transfer_encoding().unwrap_or_default().trim();
            let how = how.to_ascii_lowercase();
            if matches!(how.as_str(), "x-uuencode" | "uuencode" | "x-uue" | "uue") {
                if let Some(bytes) = uudecode(&bytes) {
                    return bytes;
                }
                message.tell(Trouble::BadEncoding, number);
            } else {
                message.tell(
                    Trouble::UnknownEncoding(how.chars().take(40).collect()),
                    number,
                );
            }
        }
        bytes.into_owned()
    }

    /// A part that is the letter itself, or a piece of it.
    fn letter(
        &mut self,
        part: MessagePart<'_>,
        number: &str,
        kind: &Kind,
        message: &mut Message,
        body: &mut Body,
    ) {
        let bytes = self.bytes(part, number, message);
        let is_html = matches!(part.kind(), PartKind::Html);
        let named = kind.get("charset").map(str::to_owned);
        let label = named.or_else(|| {
            if is_html {
                letters::of_html(&bytes)
            } else {
                None
            }
        });
        let read = letters::read(&bytes, label.as_deref(), body.hint.as_deref());
        if read.other {
            message.tell(Trouble::OtherLetters(read.used), number);
        }
        if read.broken {
            message.tell(Trouble::BrokenLetters, number);
        }
        if is_html {
            if part.in_text_body() {
                append(&mut body.text, &html::page(&read.text).text);
                body.pages = true;
            }
            append(&mut body.html, &read.text);
        } else {
            let flowed = kind
                .get("format")
                .is_some_and(|how| how.trim().eq_ignore_ascii_case("flowed"));
            let text = if flowed {
                let close = kind
                    .get("delsp")
                    .is_some_and(|how| how.trim().eq_ignore_ascii_case("yes"));
                unflow(&read.text, close)
            } else {
                read.text
            };
            body.plain |= !text.trim().is_empty();
            append(&mut body.text, &text);
        }
    }

    fn attachment(
        &mut self,
        part: MessagePart<'_>,
        number: &str,
        kind: Kind,
        around: Around,
        message: &mut Message,
        body: &Body,
    ) {
        let (disposition, told) = about(part, HeaderName::ContentDisposition, body.hint.as_deref());
        if told {
            message.tell(Trouble::OtherLetters("header"), number);
        }
        let written = disposition
            .as_ref()
            .and_then(|how| how.get("filename").or_else(|| how.get("name")))
            .or_else(|| kind.get("name").or_else(|| kind.get("filename")))
            .unwrap_or_default();
        let written = percent_name(written);
        let mut place = match around {
            Around::Alternative => Place::Alternative,
            Around::Signed => Place::Signature,
            Around::Report if report(&kind.name) => Place::Report,
            Around::Report | Around::Nothing => Place::File,
        };
        let inline = disposition.as_ref().is_some_and(|how| how.name == "inline");
        if place == Place::File && inline && kind.name.starts_with("image/") {
            place = Place::Within;
        }
        let nested = part.nested();
        let (bytes, inner) = match nested {
            Some(nested) => {
                let raw = nested.raw();
                let bytes = if self.room.take(raw.len()) {
                    raw.to_vec()
                } else {
                    message.tell(Trouble::TooMuchContent, number);
                    Vec::new()
                };
                let inner = self.message(nested, number, body.hint.as_deref());
                (bytes, Some(Box::new(inner)))
            }
            None => (self.bytes(part, number, message), None),
        };
        match kind.name.as_str() {
            "application/pkcs7-mime" | "application/x-pkcs7-mime" => {
                let signed = kind
                    .get("smime-type")
                    .is_some_and(|how| how.eq_ignore_ascii_case("signed-data"));
                let certificates = kind
                    .get("smime-type")
                    .is_some_and(|how| how.eq_ignore_ascii_case("certs-only"));
                if !certificates {
                    message.tell(
                        if signed {
                            Trouble::Sealed
                        } else {
                            Trouble::Encrypted
                        },
                        number,
                    );
                }
            }
            "message/partial" | "message/external-body" => message.tell(Trouble::Elsewhere, number),
            _ => {}
        }
        let id = part.content_id().map(tidy).filter(|id| !id.is_empty());
        let attachment = Attachment {
            part: number.to_owned(),
            name: name::safe(&written),
            written,
            kind: kind.name,
            about: kind.about,
            id,
            place,
            bytes,
            message: inner,
        };
        #[cfg(feature = "outlook")]
        if attachment.bytes.starts_with(&[0x78, 0x9F, 0x3E, 0x22]) {
            crate::outlook::unpack(attachment, message, self.room);
            return;
        }
        message.attachments.push(attachment);
    }
}

fn join(above: &str, at: usize) -> String {
    if above.is_empty() {
        at.to_string()
    } else {
        format!("{above}.{at}")
    }
}

fn report(kind: &str) -> bool {
    matches!(
        kind,
        "message/delivery-status"
            | "message/global-delivery-status"
            | "message/disposition-notification"
            | "message/global-disposition-notification"
            | "message/feedback-report"
            | "text/rfc822-headers"
            | "message/global-headers"
    )
}

/// The character set the first text names: what has none will be in the same.
fn charset_of(message: MessageRef<'_>) -> Option<String> {
    message
        .parts()
        .take(50)
        .filter(MessagePart::is_text)
        .find_map(|part| part.content_type()?.attribute("charset").map(str::to_owned))
}

/// What a part says it is.
fn kind(part: MessagePart<'_>, hint: Option<&str>) -> (Kind, bool) {
    let (found, told) = about(part, HeaderName::ContentType, hint);
    match found.filter(|kind| kind.name.contains('/')) {
        Some(kind) => (kind, told),
        None => {
            let name = if part.is_message() {
                "message/rfc822"
            } else {
                "text/plain"
            };
            let kind = Kind {
                name: name.to_owned(),
                ..Kind::default()
            };
            (kind, false)
        }
    }
}

fn about(part: MessagePart<'_>, name: HeaderName<'_>, hint: Option<&str>) -> (Option<Kind>, bool) {
    let Some(header) = part.headers().get(name) else {
        return (None, false);
    };
    let (clean, first) = letters::clean(header.raw_value(), hint);
    let (mut kind, second) = Kind::read(&clean, hint);
    for one in &mut kind.about {
        one.1 = tidy(&one.1);
    }
    (Some(kind), first || second)
}

/// Text of a header on one line, without letters that steer something.
fn tidy(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for letter in text.trim().chars() {
        match letter {
            '\n' | '\t' => out.push(' '),
            '\0' => out.push('\u{FFFD}'),
            _ if letter.is_control() => {}
            _ => out.push(letter),
        }
    }
    out
}

/// Some programs write a name in percents without saying so. It is one only if all of it makes text beyond ASCII.
fn percent_name(name: &str) -> String {
    let made = html::percent(name);
    if name.is_ascii() && !made.is_ascii() {
        made
    } else {
        name.to_owned()
    }
}

fn addresses(found: AddressList<'_>, all: &mut Vec<Address>) -> bool {
    let mut good = true;
    let mut add = |name: Option<&str>, email: Option<&str>, group: Option<&str>| {
        let email = tidy(email.unwrap_or_default());
        let name = tidy(name.unwrap_or_default());
        // One without a domain is one within an office. A space or a second `@` is none.
        let fits = email.starts_with('"')
            || !email.contains([' ', '<', '>', ',']) && email.matches('@').count() < 2;
        good &= fits && !email.is_empty();
        if !email.is_empty() || !name.is_empty() {
            all.push(Address {
                name: if !fits && name.is_empty() {
                    email.clone()
                } else {
                    name
                },
                email: if fits { email } else { String::new() },
                group: group.map(tidy),
            });
        }
    };
    for one in found.iter() {
        match one {
            Heard::Mailbox(one) => add(one.name(), one.address(), None),
            Heard::Group(group) => {
                for one in group.mailboxes() {
                    add(
                        one.name(),
                        one.address(),
                        Some(group.name().unwrap_or_default()),
                    );
                }
            }
        }
    }
    good
}

/// A date as RFC 5322 has it, also in its old ways.
pub(crate) fn date_of(text: &str) -> Option<jiff::ZonedDateTime> {
    // Comments and space may stand anywhere: `09 (morning) : 55`.
    let text = uncomment(text);
    let text: Vec<&str> = text.split(':').map(str::trim).collect();
    let mut text = text.join(":");
    // The seconds may be left out.
    if let Some((_, tail)) = text.split_once(':')
        && !tail.contains(':')
    {
        let digits = tail.bytes().take_while(u8::is_ascii_digit).count();
        text.insert_str(text.len() - tail.len() + digits, ":00");
    }
    let parsed = HeaderForm::Date.parse(text.as_bytes());
    parsed.value().as_datetime().as_ref().and_then(when)
}

fn when(at: &mail_parser::DateTime) -> Option<jiff::ZonedDateTime> {
    let small = |number: u8| i8::try_from(number).ok();
    let date = civil::Date::new(
        i16::try_from(at.year).ok()?,
        small(at.month)?,
        small(at.day)?,
    )
    .ok()?;
    // A leap second is the one before.
    let time = civil::Time::new(
        small(at.hour)?,
        small(at.minute)?,
        small(at.second.min(59))?,
        0,
    )
    .ok()?;
    let offset = i32::from(at.tz_hour) * 3600 + i32::from(at.tz_minute) * 60;
    let offset = Offset::from_seconds(if at.tz_before_gmt { -offset } else { offset }).ok()?;
    TimeZone::fixed(offset)
        .to_zoned_datetime(date.to_datetime(time))
        .ok()
}

/// Puts a piece behind another on a new line.
fn append(all: &mut String, piece: &str) {
    if !all.is_empty() && !all.ends_with('\n') && !piece.is_empty() {
        all.push('\n');
    }
    all.push_str(piece);
}

/// Text whose lines were broken only for the way: RFC 3676. A line that ends with a space goes on in the next.
fn unflow(text: &str, close: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut before: Option<usize> = None;
    let mut lines = text.split('\n').peekable();
    while let Some(line) = lines.next() {
        let depth = line.bytes().take_while(|byte| *byte == b'>').count();
        let rest = line.get(depth..).unwrap_or_default();
        let rest = rest.strip_prefix(' ').unwrap_or(rest);
        let sign = rest == "-- ";
        if before.take() != Some(depth) || sign {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            for _ in 0..depth {
                out.push('>');
            }
            if depth > 0 {
                out.push(' ');
            }
        }
        if rest.ends_with(' ') && !sign {
            out.push_str(if close {
                rest.strip_suffix(' ').unwrap_or(rest)
            } else {
                rest
            });
            // It goes on only in a line quoted as deeply.
            before = Some(depth);
        } else {
            out.push_str(rest);
            if lines.peek().is_some() {
                out.push('\n');
            }
        }
    }
    out
}

/// Uuencoded bytes: from `begin` to `end`.
fn uudecode(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut lines = bytes
        .split(|byte| *byte == b'\n')
        .skip_while(|line| !line.starts_with(b"begin "));
    lines.next()?;
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for line in lines {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line == b"end" {
            return Some(out);
        }
        let Some((first, rest)) = line.split_first() else {
            continue;
        };
        let length = usize::from(first.wrapping_sub(32) & 63);
        let from = out.len();
        for four in rest.chunks(4) {
            let six =
                |at: usize| u32::from(four.get(at).map_or(0, |byte| byte.wrapping_sub(32) & 63));
            let all = six(0) << 18 | six(1) << 12 | six(2) << 6 | six(3);
            let [_, one, two, three] = all.to_be_bytes();
            out.extend([one, two, three]);
        }
        if out.len() < from + length {
            return None;
        }
        out.truncate(from + length);
    }
    None
}
