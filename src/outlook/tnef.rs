//! `winmail.dat`: attributes one after the other, most of them lists of properties ([MS-OXTNEF] 2.1).

use jiff::civil;
use jiff::tz::TimeZone;

use super::props::{Props, kind, tag};
use super::{Inner, Mapi, Piece, msg};
use crate::error::Error;
use crate::letters;
use crate::read::Room;

const SIGNATURE: u32 = 0x223E_9F78;

/// A place in bytes.
struct Bytes<'b> {
    rest: &'b [u8],
    /// How long all of it was: values are filled up to four bytes from there.
    all: usize,
}

impl<'b> Bytes<'b> {
    fn new(bytes: &'b [u8]) -> Self {
        Self {
            rest: bytes,
            all: bytes.len(),
        }
    }

    fn take(&mut self, count: usize) -> Option<&'b [u8]> {
        let (taken, rest) = self.rest.split_at_checked(count)?;
        self.rest = rest;
        Some(taken)
    }

    fn short(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(*self.take(2)?.first_chunk()?))
    }

    fn long(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(*self.take(4)?.first_chunk()?))
    }

    /// A length and as many bytes, filled up to four.
    fn sized(&mut self) -> Option<&'b [u8]> {
        let count = usize::try_from(self.long()?).ok()?;
        let taken = self.take(count)?;
        let over = (self.all - self.rest.len()) % 4;
        if over != 0 {
            let fill = (4 - over).min(self.rest.len());
            self.take(fill)?;
        }
        Some(taken)
    }
}

pub(super) fn read(
    bytes: &[u8],
    room: &mut Room,
    depth: usize,
    left: &mut usize,
) -> Result<Mapi, Error> {
    let mut from = Bytes::new(bytes);
    if from.long() != Some(SIGNATURE) || from.short().is_none() {
        return Err(Error::Damaged("winmail.dat"));
    }
    let mut found = Mapi::default();
    // Attributes say the same as properties, but less well: they count only where no property does.
    let mut plain = Props::default();
    let mut page = None;
    let mut open: Option<(Piece, Props, Option<Vec<u8>>)> = None;
    while !from.rest.is_empty() {
        let before = from.rest;
        let Some((level, id, data, sum)) = attribute(&mut from) else {
            // Some programs fill the end.
            if !before
                .iter()
                .all(|byte| matches!(byte, 0 | b' ' | b'\r' | b'\n'))
            {
                found.problems.push("winmail.dat");
            }
            break;
        };
        let true_sum = data
            .iter()
            .fold(0_u16, |sum, byte| sum.wrapping_add(u16::from(*byte)));
        if true_sum != sum {
            found.problems.push("checksum");
        }
        if id == 0x0006_9002 || level == 2 && open.is_none() {
            finish(open.take(), &mut found, room, depth, left);
            open = Some(Default::default());
        }
        if !room.take(data.len()) {
            found.problems.push("too large");
            break;
        }
        if level == 2 {
            let Some((piece, attributes, object)) = &mut open else {
                continue;
            };
            match id {
                0x0006_9005 => {
                    if !list(&mut Bytes::new(data), &mut piece.props, object, room) {
                        found.problems.push("attachment");
                    }
                }
                0x0001_8010 => attributes.put(tag::FILE_NAME, kind::NARROW, data.to_vec()),
                0x0001_9001 => attributes.put(tag::LONG_FILE_NAME, kind::NARROW, data.to_vec()),
                0x0006_800F => attributes.put(tag::DATA, kind::BYTES, data.to_vec()),
                _ => {}
            }
            continue;
        }
        match id {
            0x0006_9007 => page = data.first_chunk().map(|page| u32::from_le_bytes(*page)),
            0x0006_9003 => {
                if !list(&mut Bytes::new(data), &mut found.props, &mut None, room) {
                    found.problems.push("properties");
                }
            }
            0x0006_9004 => {
                let mut from = Bytes::new(data);
                for _ in 0..from.long().unwrap_or(0) {
                    if from.rest.is_empty() || found.recipients.len() >= room.limits.parts {
                        break;
                    }
                    let mut one = Props::default();
                    let good = list(&mut from, &mut one, &mut None, room);
                    found.recipients.push(one);
                    if !good {
                        found.problems.push("recipients");
                        break;
                    }
                }
            }
            0x0007_8008 => plain.put(tag::CLASS, kind::NARROW, data.to_vec()),
            0x0001_8004 => plain.put(tag::SUBJECT, kind::NARROW, data.to_vec()),
            0x0002_800C => plain.put(tag::BODY, kind::NARROW, data.to_vec()),
            0x0003_8005 => {
                if let Some(time) = time(data) {
                    plain.put(tag::SUBMITTED, kind::TIME, time);
                }
            }
            _ => {}
        }
    }
    finish(open.take(), &mut found, room, depth, left);
    found.props.merge(plain);
    found.props.set_letters(page.map(letters::page_label));
    let letters = found.props.letters.clone();
    for one in &mut found.recipients {
        one.letters.clone_from(&letters);
    }
    for one in &mut found.attachments {
        one.props.letters.clone_from(&letters);
    }
    found.problems.dedup();
    Ok(found)
}

/// Level, number, bytes and the sum of them.
fn attribute<'b>(from: &mut Bytes<'b>) -> Option<(u8, u32, &'b [u8], u16)> {
    let level = *from.take(1)?.first()?;
    let id = from.long()?;
    let count = usize::try_from(from.long()?).ok()?;
    let data = from.take(count)?;
    Some((level, id, data, from.short()?))
}

fn finish(
    open: Option<(Piece, Props, Option<Vec<u8>>)>,
    found: &mut Mapi,
    room: &mut Room,
    depth: usize,
    left: &mut usize,
) {
    let Some((mut piece, attributes, object)) = open else {
        return;
    };
    if *left == 0 {
        found.more = true;
        return;
    }
    *left -= 1;
    piece.props.merge(attributes);
    // The number of an interface stands before an object.
    if let Some(object) = object.as_deref().and_then(|object| object.get(16..)) {
        let own_file = object.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]);
        piece.inner = if depth + 1 >= room.limits.depth {
            Inner::TooDeep
        } else if own_file && !msg::is_message(object) {
            piece.props.replace(tag::DATA, kind::BYTES, object.to_vec());
            Inner::None
        } else {
            let inner = if own_file {
                msg::read(object, room, depth + 1, left)
            } else {
                read(object, room, depth + 1, left)
            };
            inner.map_or(Inner::Unread, |inner| Inner::Message(Box::new(inner)))
        };
    }
    found.attachments.push(piece);
}

/// A list of properties: how many, then each with its type, number and value. `false` if it is damaged.
fn list(
    from: &mut Bytes<'_>,
    all: &mut Props,
    object: &mut Option<Vec<u8>>,
    room: &mut Room,
) -> bool {
    let Some(count) = from.long() else {
        return false;
    };
    for _ in 0..count {
        if property(from, all, object, room).is_none() {
            return false;
        }
    }
    true
}

fn property(
    from: &mut Bytes<'_>,
    all: &mut Props,
    object: &mut Option<Vec<u8>>,
    room: &mut Room,
) -> Option<()> {
    let (sort, id) = (from.short()?, from.short()?);
    if id >= 0x8000 {
        // One with a name: not read here, but it must be passed over.
        from.take(16)?;
        if from.long()? == 1 {
            from.sized()?;
        } else {
            from.long()?;
        }
    }
    let varies = kind::varies(sort);
    let many = sort & kind::MANY != 0;
    let count = if many || varies { from.long()? } else { 1 };
    for at in 0..count {
        let value = if varies {
            from.sized()?
        } else {
            let length = kind::length(sort);
            // Each takes at least four bytes: else a count could keep one busy without end.
            let taken = from.take(length.max(4))?;
            taken.get(..length)?
        };
        if at > 0 || many || !tag::wanted(id) {
            continue;
        }
        if !room.take(value.len()) {
            return None;
        }
        if sort == kind::OBJECT {
            if id == tag::DATA {
                *object = Some(value.to_vec());
            }
        } else {
            all.put(id, sort, value.to_vec());
        }
    }
    Some(())
}

/// Year, month, day, hour, minute, second as numbers of two bytes; taken for UTC, for it does not say where.
fn time(data: &[u8]) -> Option<Vec<u8>> {
    let mut from = Bytes::new(data);
    let year = i16::try_from(from.short()?).ok()?;
    let mut next = || i8::try_from(from.short()?).ok();
    let date = civil::Date::new(year, next()?, next()?).ok()?;
    let time = civil::Time::new(next()?, next()?, next()?, 0).ok()?;
    let at = TimeZone::UTC.to_timestamp(date.to_datetime(time)).ok()?;
    let steps = at
        .as_second()
        .checked_add(11_644_473_600)?
        .checked_mul(10_000_000)?;
    Some(u64::try_from(steps).ok()?.to_le_bytes().to_vec())
}
