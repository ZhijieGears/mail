//! From the bytes of a message to what it says.

use std::borrow::Cow;

use crate::address;
use crate::date::date_of;
use crate::error::{Error, Trouble};
use crate::html;
use crate::letters;
use crate::message::{Attachment, Field, Message, Place};
use crate::mime::{self, Encoding, Head, Made, Part, Views, Written};
use crate::name;
use crate::params::Kind;

/// How much of a message is read. What is beyond it is left out, and said in [`Message::problems`]; only for `input`
/// it is an error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Bytes of the message. 50 MiB: mail servers let 25 to 50 through.
    pub input: usize,
    /// Bytes of all parts together once unpacked. A message within a message counts again. 100 MiB.
    pub decoded: usize,
    /// Bytes of the letters among them, as text and as HTML. 8 MiB. One beyond it is not read, but given as a file.
    pub text: usize,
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
            input: 50 << 20,
            decoded: 100 << 20,
            text: 8 << 20,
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
    let mut room = Room::new(limits);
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

/// What may still be read.
#[derive(Debug)]
pub(crate) struct Room {
    pub(crate) limits: Limits,
    /// Bytes to be unpacked.
    left: usize,
    /// Bytes of letters.
    text: usize,
    pub(crate) parts: usize,
    pub(crate) fields: usize,
    /// How many messages are open around the one that is being read.
    pub(crate) deep: usize,
}

impl Room {
    pub(crate) fn new(limits: &Limits) -> Self {
        let limits = Limits {
            // Each goes deeper in the memory of the program.
            depth: limits.depth.clamp(1, 100),
            ..*limits
        };
        Self {
            limits,
            left: limits.decoded,
            text: limits.text,
            parts: limits.parts,
            fields: limits.fields,
            deep: 0,
        }
    }

    pub(crate) fn take(&mut self, bytes: usize) -> bool {
        let left = self.left.checked_sub(bytes);
        self.left = left.unwrap_or(self.left);
        left.is_some()
    }

    /// The same for a letter.
    pub(crate) fn text(&mut self, bytes: usize) -> bool {
        let left = self.text.checked_sub(bytes);
        self.text = left.unwrap_or(self.text);
        left.is_some()
    }
}

/// Reads a message as the Internet writes them.
pub(crate) fn internet(bytes: &[u8], room: &mut Room) -> Result<Message, Error> {
    let bytes = start(bytes);
    // Very old programs end a line with `\r` alone.
    let turned = (memchr::memchr(b'\n', bytes).is_none() && bytes.contains(&b'\r')).then(|| {
        let turn = |byte: &u8| if *byte == b'\r' { b'\n' } else { *byte };
        bytes.iter().map(turn).collect::<Vec<u8>>()
    });
    let head = mime::head(turned.as_deref().unwrap_or(bytes), room);
    if !head.fields.iter().any(|field| mime::known(field.name)) {
        return Err(Error::NotMail);
    }
    let mut message = Reader { room }.message(&head, "", None);
    if turned.is_some() {
        message.tell(Trouble::BadLines, "");
    }
    Ok(message)
}

/// Leaves out what some programs put before a message: a byte order mark, empty lines, the line a mailbox file has.
fn start(mut bytes: &[u8]) -> &[u8] {
    bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    while let Some((b'\r' | b'\n', rest)) = bytes.split_first() {
        bytes = rest;
    }
    if bytes.starts_with(b"From ") || bytes.starts_with(b">From ") {
        let end = memchr::memchr2(b'\r', b'\n', bytes).unwrap_or(bytes.len());
        bytes = bytes.get(end..).unwrap_or_default();
        bytes = bytes.strip_prefix(b"\r").unwrap_or(bytes);
        bytes = bytes.strip_prefix(b"\n").unwrap_or(bytes);
    }
    bytes
}

struct Reader<'r> {
    room: &'r mut Room,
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
    fn message(&mut self, head: &Head<'_>, number: &str, hint: Option<&str>) -> Message {
        let mut message = Message::default();
        let mut root = mime::parts(head, number, self.room);
        // What says no character set will be in the same as what does.
        let mut body = Body {
            hint: root.charset().or(hint).map(str::to_owned),
            ..Body::default()
        };
        for what in &head.told {
            message.tell(what.clone(), &root.number);
        }
        fields(&head.fields, &mut message, number, body.hint.as_deref());
        self.part(&mut root, Around::Nothing, &mut message, &mut body);
        if !body.plain && !body.pages && !body.html.trim().is_empty() {
            // Beside the HTML there is an empty text: the letter is in the HTML only.
            body.text = html::page(&body.html).text;
        }
        message.text = body.text;
        // PGP without MIME: the letter itself is packed text.
        if message.text.contains("-----BEGIN PGP MESSAGE-----") {
            message.tell(Trouble::Encrypted, &root.number);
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
            let shown = page.attached();
            for one in &mut message.attachments {
                let named = one.id.as_deref().is_some_and(|id| shown.contains(id));
                if named && one.place == Place::File {
                    one.place = Place::Within;
                }
            }
            message.html = Some(body.html);
        }
        message
    }

    fn part(
        &mut self,
        part: &mut Part<'_>,
        around: Around,
        message: &mut Message,
        body: &mut Body,
    ) {
        let how = part.about(body.hint.as_deref());
        for what in std::mem::take(&mut part.told) {
            message.tell(what, &part.number);
        }
        if let Made::Parts(parts) = &mut part.made {
            let inside = match part.kind.name.as_str() {
                "multipart/alternative" => Around::Alternative,
                "multipart/signed" => Around::Signed,
                "multipart/report" => Around::Report,
                "multipart/encrypted" => {
                    message.tell(Trouble::Encrypted, &part.number);
                    Around::Nothing
                }
                _ => Around::Nothing,
            };
            for (at, child) in parts.iter_mut().enumerate() {
                let inside = if inside == Around::Signed && at == 0 {
                    Around::Nothing
                } else {
                    inside
                };
                self.part(child, inside, message, body);
            }
            return;
        }
        let (bytes, trouble) = unpack(part.body, &part.encoding);
        if let Some(what) = trouble {
            message.tell(what, &part.number);
        }
        if part.views != Views::default() {
            if self.room.text(bytes.len()) {
                self.letter(part, &bytes, message, body);
                return;
            }
            // It is not lost, but nobody has to read it as a letter.
            message.tell(Trouble::TooMuchText, &part.number);
        }
        self.attachment(part, bytes, how, around, message, body);
    }

    /// A part that is the letter itself, or a piece of it.
    fn letter(&mut self, part: &Part<'_>, bytes: &[u8], message: &mut Message, body: &mut Body) {
        if !self.room.take(bytes.len()) {
            message.tell(Trouble::TooMuchContent, &part.number);
            return;
        }
        let is_html = part.kind.name == "text/html";
        let named = part.kind.get("charset").map(str::to_owned);
        let label = named.or_else(|| {
            if is_html {
                letters::of_html(bytes)
            } else {
                None
            }
        });
        let read = letters::read(bytes, label.as_deref(), body.hint.as_deref());
        if read.other {
            message.tell(Trouble::OtherLetters(read.used), &part.number);
        }
        if read.broken {
            message.tell(Trouble::BrokenLetters, &part.number);
        }
        if is_html {
            if part.views.plain {
                append(&mut body.text, &html::page(&read.text).text);
                body.pages = true;
            }
            append(&mut body.html, &read.text);
        } else {
            let is = |name: &str, value: &str| {
                let said = part.kind.get(name);
                said.is_some_and(|how| how.trim().eq_ignore_ascii_case(value))
            };
            let text = if is("format", "flowed") {
                unflow(&read.text, is("delsp", "yes"))
            } else {
                read.text
            };
            body.plain |= !text.trim().is_empty();
            append(&mut body.text, &text);
        }
    }

    fn attachment(
        &mut self,
        part: &mut Part<'_>,
        bytes: Cow<'_, [u8]>,
        how: Option<Kind>,
        around: Around,
        message: &mut Message,
        body: &Body,
    ) {
        let number = part.number.as_str();
        let kind = std::mem::take(&mut part.kind);
        let written = how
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
        let inline = how.as_ref().is_some_and(|how| how.name == "inline");
        if place == Place::File && inline && kind.name.starts_with("image/") {
            place = Place::Within;
        }
        let mut inner = None;
        if matches!(kind.name.as_str(), "message/rfc822" | "message/global") {
            if self.room.deep + 1 >= self.room.limits.depth {
                message.tell(Trouble::TooDeep, number);
            } else {
                self.room.deep += 1;
                let head = mime::head(start(&bytes), self.room);
                let found = self.message(&head, number, body.hint.as_deref());
                self.room.deep -= 1;
                // Whoever asks whether all of it was read asks for this too.
                for problem in &found.problems {
                    if problem.what.loses() {
                        message.tell(problem.what.clone(), &problem.part);
                    }
                }
                inner = Some(Box::new(found));
            }
        }
        let bytes = if self.room.take(bytes.len()) {
            bytes.into_owned()
        } else {
            message.tell(Trouble::TooMuchContent, number);
            Vec::new()
        };
        match kind.name.as_str() {
            "application/pkcs7-mime" | "application/x-pkcs7-mime" => {
                let is = |what: &str| {
                    let said = kind.get("smime-type");
                    said.is_some_and(|how| how.eq_ignore_ascii_case(what))
                };
                if is("signed-data") {
                    message.tell(Trouble::Sealed, number);
                } else if !is("certs-only") {
                    message.tell(Trouble::Encrypted, number);
                }
            }
            "message/partial" | "message/external-body" => message.tell(Trouble::Elsewhere, number),
            _ => {}
        }
        let attachment = Attachment {
            part: number.to_owned(),
            name: name::safe(&written),
            written,
            kind: kind.name,
            about: kind.about,
            id: part.id.take(),
            place,
            bytes,
            message: inner,
        };
        if attachment.bytes.starts_with(&[0x78, 0x9F, 0x3E, 0x22]) {
            #[cfg(feature = "outlook")]
            {
                crate::outlook::unpack(attachment, message, self.room);
                return;
            }
            #[cfg(not(feature = "outlook"))]
            message.tell(Trouble::Outlook, number);
        }
        message.attachments.push(attachment);
    }
}

/// The bytes of a part as they were before they were packed.
fn unpack<'a>(body: &'a [u8], how: &Encoding) -> (Cow<'a, [u8]>, Option<Trouble>) {
    match how {
        Encoding::Plain => (Cow::Borrowed(body), None),
        Encoding::Base64 => {
            let mut out = Vec::new();
            match encodify::base64::MIME.decode_append(body, &mut out) {
                Ok(_) => (Cow::Owned(out), None),
                Err(_) => (
                    Cow::Owned(letters::sixty_four(body)),
                    Some(Trouble::BadEncoding),
                ),
            }
        }
        Encoding::Quoted => match encodify::qp::BODY.strict().decode(body) {
            Ok(out) => (out, None),
            Err(_) => (
                encodify::qp::BODY
                    .decode(body)
                    .unwrap_or(Cow::Borrowed(body)),
                Some(Trouble::BadEncoding),
            ),
        },
        Encoding::Uu => match uudecode(body) {
            Some(out) => (Cow::Owned(out), None),
            None => (Cow::Borrowed(body), Some(Trouble::BadEncoding)),
        },
        Encoding::Unknown(how) => (
            Cow::Borrowed(body),
            Some(Trouble::UnknownEncoding(how.clone())),
        ),
    }
}

/// The fields a message has once, but for those of its parts.
const ONCE: [&str; 11] = [
    "From",
    "Sender",
    "Reply-To",
    "To",
    "Cc",
    "Bcc",
    "Subject",
    "Date",
    "Message-ID",
    "In-Reply-To",
    "References",
];

/// Reads the header of a message. Of a field that may be there once the first counts; lists of addresses and ids are
/// put together.
fn fields(all: &[Written<'_>], message: &mut Message, number: &str, hint: Option<&str>) {
    let mut other = false;
    let mut seen: Vec<&'static str> = Vec::new();
    for field in all {
        let (clean, told) = letters::clean(&field.value, hint);
        other |= told;
        let value = tidy(&letters::words(&clean));
        let known = ONCE
            .into_iter()
            .find(|name| name.eq_ignore_ascii_case(field.name));
        if let Some(name) = known {
            let first = !seen.contains(&name);
            if first {
                seen.push(name);
            } else {
                message.tell(Trouble::RepeatedField(name), number);
            }
            let list = match name {
                "From" => Some(&mut message.from),
                "Reply-To" => Some(&mut message.reply_to),
                "To" => Some(&mut message.to),
                "Cc" => Some(&mut message.cc),
                "Bcc" => Some(&mut message.bcc),
                _ => None,
            };
            let good = if let Some(list) = list {
                let (found, good) = address::list(&clean);
                list.extend(found);
                good
            } else if name == "Sender" && first {
                let (found, good) = address::list(&clean);
                message.sender = found.into_iter().next();
                good
            } else {
                true
            };
            if !good {
                message.tell(Trouble::BadAddress(name), number);
            }
            match name {
                "Subject" if first => message.subject.clone_from(&value),
                "Date" if first => {
                    message.date = date_of(&value);
                    if message.date.is_none() {
                        message.tell(Trouble::BadDate, number);
                    }
                }
                "Message-ID" if first => message.id = address::ids(&clean).into_iter().next(),
                "In-Reply-To" => message.in_reply_to.extend(address::ids(&clean)),
                "References" => message.references.extend(address::ids(&clean)),
                _ => {}
            }
        }
        message.fields.push(Field {
            name: field.name.to_owned(),
            value,
        });
    }
    if other {
        message.tell(Trouble::OtherLetters("header"), number);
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

/// Text of a header on one line, without letters that steer something.
pub(crate) fn tidy(text: &str) -> String {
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
