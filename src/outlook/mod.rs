//! Outlook's own forms of a message: `.msg` files ([MS-OXMSG]) and `winmail.dat` ([MS-OXTNEF]). Both hold the same
//! properties ([MS-OXPROPS]), packed in another way.

mod msg;
mod props;
mod rtf;
mod tnef;

use crate::error::{Error, Trouble};
use crate::html;
use crate::letters;
use crate::message::{Address, Attachment, Field, Message, Place};
use crate::name;
use crate::read::{Room, internet};
use crate::sort::CLASS;
use props::{Props, tag};

/// A message with its recipients and attachments, as either form gives it.
#[derive(Default)]
struct Mapi {
    props: Props,
    recipients: Vec<Props>,
    attachments: Vec<Piece>,
    problems: Vec<&'static str>,
    /// There were more attachments than are allowed.
    more: bool,
}

/// An attachment: its properties, and what is in it if it is no plain bytes.
#[derive(Default)]
struct Piece {
    props: Props,
    inner: Inner,
}

#[derive(Default)]
enum Inner {
    #[default]
    None,
    Message(Box<Mapi>),
    /// Deeper than allowed.
    TooDeep,
    /// It should be there, but cannot be read: an object of another program, or damaged.
    Unread,
}

/// Reads a `.msg` file.
pub(crate) fn msg(bytes: &[u8], room: &mut Room) -> Result<Message, Error> {
    let mut left = room.limits.parts;
    Ok(build(msg::read(bytes, room, 0, &mut left)?, room, ""))
}

/// Reads a `winmail.dat`.
pub(crate) fn tnef(bytes: &[u8], room: &mut Room) -> Result<Message, Error> {
    let mut left = room.limits.parts;
    Ok(build(tnef::read(bytes, room, 0, &mut left)?, room, ""))
}

/// Puts what is in a `winmail.dat` behind it, as if each had been attached itself.
pub(crate) fn unpack(mut wrapper: Attachment, message: &mut Message, room: &mut Room) {
    let mut left = room.limits.parts;
    let Ok(found) = tnef::read(&wrapper.bytes, room, 0, &mut left) else {
        message.tell(Trouble::Damaged("winmail.dat"), &wrapper.part);
        message.attachments.push(wrapper);
        return;
    };
    let mut inner = build(found, room, &format!("{}/", wrapper.part));
    let attachments = std::mem::take(&mut inner.attachments);
    for problem in std::mem::take(&mut inner.problems) {
        let part = if problem.part.is_empty() {
            wrapper.part.clone()
        } else {
            problem.part
        };
        message.tell(problem.what, &part);
    }
    wrapper.place = Place::Unpacked;
    wrapper.message = Some(Box::new(inner));
    message.attachments.push(wrapper);
    message.attachments.extend(attachments);
}

fn build(mut from: Mapi, room: &mut Room, number: &str) -> Message {
    let props = &from.props;
    // What came by the Internet has the header it came with.
    let mut message = props
        .text(tag::HEADERS)
        .and_then(|header| internet(header.trim_start().as_bytes(), room).ok())
        .unwrap_or_default();
    message.attachments.clear();
    message.problems.clear();
    message.text.clear();
    message.html = None;
    for what in &from.problems {
        message.tell(Trouble::Damaged(what), "");
    }
    if from.more {
        message.tell(Trouble::TooManyParts, "");
    }
    class(props, &mut message);
    let importance = match props.number(tag::IMPORTANCE) {
        Some(0) => Some("low"),
        Some(2) => Some("high"),
        _ => None,
    };
    if let Some(value) = importance.filter(|_| message.field("Importance").is_none()) {
        message.fields.push(Field {
            name: "Importance".to_owned(),
            value: value.to_owned(),
        });
    }
    if message.from.is_empty() {
        let who = [tag::BEHALF_NAME, tag::BEHALF_ADDRESS, tag::BEHALF_SMTP];
        let by = [tag::SENDER_NAME, tag::SENDER_ADDRESS, tag::SENDER_SMTP];
        let first = address(props, who);
        let sender = address(props, by);
        if message.sender.is_none() && first.is_some() && sender != first {
            message.sender.clone_from(&sender);
        }
        message.from.extend(first.or(sender));
        if message.from.iter().any(|one| one.email.is_empty()) {
            message.tell(Trouble::BadAddress("From"), "");
        }
    }
    if message.to.is_empty() && message.cc.is_empty() {
        for one in &from.recipients {
            let Some(who) = address(one, [tag::NAME, tag::ADDRESS, tag::SMTP]) else {
                continue;
            };
            let (list, field) = match one.number(tag::RECIPIENT_TYPE).unwrap_or(1) & 15 {
                2 => (&mut message.cc, "Cc"),
                3 => (&mut message.bcc, "Bcc"),
                _ => (&mut message.to, "To"),
            };
            let bad = who.email.is_empty();
            list.push(who);
            if bad {
                message.tell(Trouble::BadAddress(field), "");
            }
        }
    }
    if let Some(subject) = props
        .text(tag::SUBJECT)
        .filter(|_| message.subject.is_empty())
    {
        // It may begin with 1 and the length of what stands before the topic.
        let mut letters = subject.chars();
        let subject = if letters.next() == Some('\u{1}') {
            letters.next();
            letters.as_str()
        } else {
            &subject
        };
        message.subject = subject.split_whitespace().collect::<Vec<_>>().join(" ");
    }
    if message.date.is_none() {
        message.date = props
            .time(tag::SUBMITTED)
            .or_else(|| props.time(tag::DELIVERED));
    }
    let ids = |tag: u16| -> Vec<String> {
        let text = props.text(tag).unwrap_or_default();
        text.split(|c: char| c.is_whitespace() || matches!(c, '<' | '>'))
            .filter(|id| !id.is_empty())
            .map(str::to_owned)
            .collect()
    };
    if message.id.is_none() {
        message.id = ids(tag::MESSAGE_ID).into_iter().next();
    }
    if message.in_reply_to.is_empty() {
        message.in_reply_to = ids(tag::IN_REPLY_TO);
    }
    if message.references.is_empty() {
        message.references = ids(tag::REFERENCES);
    }
    body(&mut from.props, &mut message, room);
    let shown = message.html.as_deref().map(html::page);
    let mut at = 0;
    for piece in from.attachments {
        at += 1;
        let part = format!("{number}{at}");
        let one = attachment(piece, part, &mut message, room);
        message.attachments.push(one);
    }
    if let Some(page) = &shown {
        let shown = page.attached();
        for one in &mut message.attachments {
            if one.id.as_deref().is_some_and(|id| shown.contains(id)) {
                one.place = Place::Within;
            }
        }
    }
    message
}

/// Says so if it is something else than a letter: [MS-OXOMSG] 2.2.2.1, [MS-OXCMSG] 2.2.1.3.
fn class(props: &Props, message: &mut Message) {
    let written = props.text(tag::CLASS).unwrap_or_default();
    let class = written.trim().to_ascii_lowercase();
    if class.starts_with("ipm.note.smime.multipartsigned") {
        message.tell(Trouble::Sealed, "");
    } else if class.starts_with("ipm.note.smime") {
        message.tell(Trouble::Encrypted, "");
    }
    // What programs write has a class of its own: reports, and the answers of rules.
    if class.starts_with("report.") || class.starts_with("ipm.note.rules.") {
        message
            .fields
            .retain(|field| !field.name.eq_ignore_ascii_case(CLASS));
        message.fields.push(Field {
            name: CLASS.to_owned(),
            value: written.trim().chars().take(100).collect(),
        });
    }
    let letters = ["ipm.note", "ipm.microsoft mail.note", "ipm.post", "report."];
    if !(class.is_empty() || class == "ipm" || letters.iter().any(|one| class.starts_with(one))) {
        message.tell(
            Trouble::OtherItem(written.trim().chars().take(100).collect()),
            "",
        );
    }
}

/// A message holds its text up to three times: plain, as HTML, and as RTF that may hold either.
fn body(props: &mut Props, message: &mut Message, room: &mut Room) {
    let html = props.bytes(tag::HTML).map(|bytes| {
        let label = letters::of_html(bytes).or_else(|| props.letters.clone());
        letters::read(bytes, label.as_deref(), None)
    });
    let mut html = html.or_else(|| {
        let text = props.text(tag::HTML)?;
        Some(letters::read(text.as_bytes(), Some("utf-8"), None))
    });
    let mut text = props.text(tag::BODY);
    if let Some(packed) = props.bytes(tag::RTF)
        && (html.is_none() || text.is_none())
    {
        match rtf::unpack(packed, room) {
            Ok((rtf, whole)) => {
                if !whole {
                    message.tell(Trouble::Damaged("rtf"), "");
                }
                match rtf::original(&rtf) {
                    rtf::Original::Html(found) => {
                        if html.is_none() {
                            html = Some(letters::read(found.as_bytes(), Some("utf-8"), None));
                        }
                    }
                    rtf::Original::Text(found) => text = text.or(Some(found)),
                }
            }
            Err(what) => message.tell(what, ""),
        }
    }
    let html = html.filter(|html| {
        let fits = room.text(html.text.len());
        if !fits {
            message.tell(Trouble::TooMuchText, "");
        }
        fits
    });
    if let Some(text) = &mut text
        && !room.text(text.len())
    {
        message.tell(Trouble::TooMuchText, "");
        text.clear();
    }
    if let Some(html) = html {
        if html.broken {
            message.tell(Trouble::BrokenLetters, "");
        }
        message.html = Some(html.text).filter(|html| !html.trim().is_empty());
    }
    message.text = letters::lines(&text.unwrap_or_default());
    if message.text.trim().is_empty()
        && let Some(html) = &message.html
    {
        message.text = html::page(html).text;
    }
}

fn address(props: &Props, [name, address, smtp]: [u16; 3]) -> Option<Address> {
    let name = props.text(name).unwrap_or_default().trim().to_owned();
    let mut all = [props.text(smtp), props.text(address)]
        .into_iter()
        .flatten();
    // Within a firm it may be a name of Exchange, which is no address anywhere else.
    let email = all.find(|one| one.contains('@') && !one.contains(char::is_whitespace));
    let email = email.unwrap_or_default().trim().to_owned();
    if name.is_empty() && email.is_empty() {
        return None;
    }
    Some(Address {
        name: if name == email { String::new() } else { name },
        email,
        group: None,
    })
}

fn attachment(piece: Piece, part: String, message: &mut Message, room: &mut Room) -> Attachment {
    let mut props = piece.props;
    let names = [tag::LONG_FILE_NAME, tag::FILE_NAME, tag::NAME];
    let written = names
        .iter()
        .find_map(|name| props.text(*name).filter(|name| !name.trim().is_empty()));
    let written = written.unwrap_or_default();
    let kind = props
        .text(tag::MIME)
        .map(|kind| kind.trim().to_ascii_lowercase());
    let mut kind = kind
        .filter(|kind| !kind.is_empty())
        .unwrap_or_else(|| "application/octet-stream".to_owned());
    let id = props
        .text(tag::CONTENT_ID)
        .map(|id| id.trim().trim_matches(['<', '>']).to_owned());
    let hidden = props.number(tag::HIDDEN).unwrap_or(0) != 0;
    let mut place = if hidden && kind.starts_with("image/") {
        Place::Within
    } else {
        Place::File
    };
    let mut inner = None;
    let mut bytes = Vec::new();
    match piece.inner {
        Inner::Message(found) => {
            inner = Some(Box::new(build(*found, room, &format!("{part}."))));
            kind = "application/vnd.ms-outlook".to_owned();
            place = Place::File;
        }
        Inner::TooDeep => message.tell(Trouble::TooDeep, &part),
        Inner::Unread => message.tell(Trouble::Damaged("attachment"), &part),
        Inner::None => match props.take_bytes(tag::DATA) {
            Some(data) => bytes = data,
            // Only the place where it is stands here.
            None if matches!(props.number(tag::METHOD), Some(2..=4 | 7)) => {
                message.tell(Trouble::Elsewhere, &part)
            }
            None => message.tell(Trouble::Damaged("attachment"), &part),
        },
    }
    Attachment {
        part,
        name: name::safe(&written),
        written,
        kind,
        about: Vec::new(),
        id: id.filter(|id| !id.is_empty()),
        place,
        bytes,
        message: inner,
    }
}
