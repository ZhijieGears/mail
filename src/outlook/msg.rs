//! `.msg`: a compound file with a storage for each recipient and attachment ([MS-OXMSG] 2).

use std::io::{Cursor, Read};

use cfb::CompoundFile;

use super::props::{Props, kind, tag};
use super::{Inner, Mapi, Piece};
use crate::error::Error;
use crate::read::Room;

type File<'b> = CompoundFile<Cursor<&'b [u8]>>;

pub(super) fn read(
    bytes: &[u8],
    room: &mut Room,
    depth: usize,
    left: &mut usize,
) -> Result<Mapi, Error> {
    let mut file =
        CompoundFile::open(Cursor::new(bytes)).map_err(|_| Error::Damaged("compound file"))?;
    // Word and Excel used the same kind of file.
    if !file.is_stream("/__properties_version1.0") {
        return Err(Error::NotMail);
    }
    message(&mut file, "", 32, room, depth, left).ok_or(Error::Damaged("properties"))
}

/// Whether a compound file is a message.
pub(super) fn is_message(bytes: &[u8]) -> bool {
    CompoundFile::open(Cursor::new(bytes))
        .is_ok_and(|file| file.is_stream("/__properties_version1.0"))
}

/// The bytes of a stream, if there is one and room for it.
fn stream(file: &mut File<'_>, path: &str, room: &mut Room) -> Option<Vec<u8>> {
    let stream = file.open_stream(path).ok()?;
    let length = usize::try_from(stream.len()).ok()?;
    if length > room.limits.input || !room.take(length) {
        return None;
    }
    let mut bytes = Vec::new();
    stream.take(length as u64).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// The properties in a storage, whose list begins with `head` bytes of something else. `false` if some are damaged.
fn props(file: &mut File<'_>, storage: &str, head: usize, room: &mut Room) -> (Props, bool) {
    let mut all = Props::default();
    let mut good = true;
    let Some(list) = stream(file, &format!("{storage}/__properties_version1.0"), room) else {
        return (all, false);
    };
    let (entries, _) = list.get(head..).unwrap_or_default().as_chunks::<16>();
    for entry in entries {
        let [k0, k1, i0, i1, _, _, _, _, value @ ..] = entry;
        let (sort, id) = (
            u16::from_le_bytes([*k0, *k1]),
            u16::from_le_bytes([*i0, *i1]),
        );
        if !tag::wanted(id) || sort & kind::MANY != 0 || sort == kind::OBJECT {
            continue;
        }
        if kind::varies(sort) {
            match stream(
                file,
                &format!("{storage}/__substg1.0_{id:04X}{sort:04X}"),
                room,
            ) {
                Some(bytes) => all.put(id, sort, bytes),
                None => good = false,
            }
        } else {
            all.put(id, sort, value.to_vec());
        }
    }
    (all, good)
}

fn message(
    file: &mut File<'_>,
    storage: &str,
    head: usize,
    room: &mut Room,
    depth: usize,
    left: &mut usize,
) -> Option<Mapi> {
    let (mut own, good) = props(file, storage, head, room);
    if own.is_empty() {
        return None;
    }
    own.set_letters(None);
    let mut found = Mapi {
        props: own,
        ..Mapi::default()
    };
    if !good {
        found.problems.push("properties");
    }
    let path = if storage.is_empty() { "/" } else { storage };
    let mut names: Vec<(bool, u32, String)> = Vec::new();
    for entry in file.read_storage(path).ok()? {
        let name = entry.name();
        let recipient = name
            .strip_prefix("__recip_version1.0_#")
            .map(|number| (false, number));
        let attached = name
            .strip_prefix("__attach_version1.0_#")
            .map(|number| (true, number));
        if let Some((attached, number)) = recipient.or(attached)
            && let Ok(number) = u32::from_str_radix(number, 16)
        {
            names.push((attached, number, format!("{storage}/{name}")));
        }
    }
    names.sort_unstable();
    for (attached, _, path) in names {
        if *left == 0 {
            found.more = true;
            break;
        }
        *left -= 1;
        let (mut own, good) = props(file, &path, 8, room);
        own.letters.clone_from(&found.props.letters);
        if !attached {
            found.recipients.push(own);
            continue;
        }
        if !good {
            found.problems.push("attachment");
        }
        // A message within, or an object of another program.
        let within = format!("{path}/__substg1.0_3701000D");
        let inner = if !file.is_storage(&within) {
            Inner::None
        } else if depth + 1 >= room.limits.depth {
            Inner::TooDeep
        } else {
            let inner = message(file, &within, 24, room, depth + 1, left);
            inner.map_or(Inner::Unread, |inner| Inner::Message(Box::new(inner)))
        };
        found.attachments.push(Piece { props: own, inner });
    }
    Some(found)
}
