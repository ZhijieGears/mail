//! Properties of MAPI: a number for what it is, one for its type, and a value ([MS-OXCDATA] 2.11, [MS-OXPROPS] 2).

use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};

use crate::letters;

/// The properties that are read here.
pub(super) mod tag {
    pub(crate) const IMPORTANCE: u16 = 0x0017;
    pub(crate) const CLASS: u16 = 0x001A;
    pub(crate) const SUBJECT: u16 = 0x0037;
    pub(crate) const SUBMITTED: u16 = 0x0039;
    pub(crate) const BEHALF_NAME: u16 = 0x0042;
    pub(crate) const BEHALF_ADDRESS: u16 = 0x0065;
    pub(crate) const HEADERS: u16 = 0x007D;
    pub(crate) const RECIPIENT_TYPE: u16 = 0x0C15;
    pub(crate) const SENDER_NAME: u16 = 0x0C1A;
    pub(crate) const SENDER_ADDRESS: u16 = 0x0C1F;
    pub(crate) const DELIVERED: u16 = 0x0E06;
    pub(crate) const BODY: u16 = 0x1000;
    pub(crate) const RTF: u16 = 0x1009;
    pub(crate) const HTML: u16 = 0x1013;
    pub(crate) const MESSAGE_ID: u16 = 0x1035;
    pub(crate) const REFERENCES: u16 = 0x1039;
    pub(crate) const IN_REPLY_TO: u16 = 0x1042;
    pub(crate) const NAME: u16 = 0x3001;
    pub(crate) const ADDRESS: u16 = 0x3003;
    pub(crate) const DATA: u16 = 0x3701;
    pub(crate) const FILE_NAME: u16 = 0x3704;
    pub(crate) const METHOD: u16 = 0x3705;
    pub(crate) const LONG_FILE_NAME: u16 = 0x3707;
    pub(crate) const MIME: u16 = 0x370E;
    pub(crate) const CONTENT_ID: u16 = 0x3712;
    pub(crate) const SMTP: u16 = 0x39FE;
    pub(crate) const INTERNET_PAGE: u16 = 0x3FDE;
    pub(crate) const MESSAGE_PAGE: u16 = 0x3FFD;
    pub(crate) const SENDER_SMTP: u16 = 0x5D01;
    pub(crate) const BEHALF_SMTP: u16 = 0x5D02;
    pub(crate) const HIDDEN: u16 = 0x7FFE;

    /// Whether anything here reads it: all others are not even unpacked.
    pub(crate) fn wanted(id: u16) -> bool {
        matches!(
            id,
            IMPORTANCE
                | CLASS
                | SUBJECT
                | SUBMITTED
                | BEHALF_NAME
                | BEHALF_ADDRESS
                | HEADERS
                | RECIPIENT_TYPE
                | SENDER_NAME
                | SENDER_ADDRESS
                | DELIVERED
                | BODY
                | RTF
                | HTML
                | MESSAGE_ID
                | REFERENCES
                | IN_REPLY_TO
                | NAME
                | ADDRESS
                | DATA
                | FILE_NAME
                | METHOD
                | LONG_FILE_NAME
                | MIME
                | CONTENT_ID
                | SMTP
                | INTERNET_PAGE
                | MESSAGE_PAGE
                | SENDER_SMTP
                | BEHALF_SMTP
                | HIDDEN
        )
    }
}

/// The types that matter.
pub(super) mod kind {
    pub(crate) const SHORT: u16 = 0x0002;
    pub(crate) const LONG: u16 = 0x0003;
    pub(crate) const BOOL: u16 = 0x000B;
    pub(crate) const OBJECT: u16 = 0x000D;
    pub(crate) const NARROW: u16 = 0x001E;
    pub(crate) const WIDE: u16 = 0x001F;
    pub(crate) const TIME: u16 = 0x0040;
    pub(crate) const BYTES: u16 = 0x0102;
    /// Several values.
    pub(crate) const MANY: u16 = 0x1000;

    /// Whether a value has a length of its own.
    pub(crate) fn varies(kind: u16) -> bool {
        matches!(
            kind & !MANY,
            NARROW | WIDE | BYTES | OBJECT | 0x00FB | 0x00FD | 0x00FE
        )
    }

    /// The length of a value that has none of its own.
    pub(crate) fn length(kind: u16) -> usize {
        match kind & !MANY {
            SHORT | BOOL => 2,
            LONG | 0x0004 | 0x000A => 4,
            0x0005 | 0x0006 | 0x0007 | 0x0014 | TIME => 8,
            0x0048 => 16,
            _ => 0,
        }
    }
}

struct Prop {
    id: u16,
    kind: u16,
    value: Vec<u8>,
}

#[derive(Default)]
pub(super) struct Props {
    all: Vec<Prop>,
    /// The character set of narrow text.
    pub(super) letters: Option<String>,
}

impl Props {
    /// The first of the same number counts.
    pub(super) fn put(&mut self, id: u16, kind: u16, value: Vec<u8>) {
        if self.get(id).is_none() {
            self.all.push(Prop { id, kind, value });
        }
    }

    pub(super) fn replace(&mut self, id: u16, kind: u16, value: Vec<u8>) {
        self.all.retain(|one| one.id != id);
        self.all.push(Prop { id, kind, value });
    }

    /// Takes over what is not there yet.
    pub(super) fn merge(&mut self, other: Self) {
        for one in other.all {
            self.put(one.id, one.kind, one.value);
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    fn get(&self, id: u16) -> Option<&Prop> {
        self.all.iter().find(|one| one.id == id)
    }

    pub(super) fn text(&self, id: u16) -> Option<String> {
        let one = self.get(id)?;
        let text = match one.kind {
            kind::WIDE => {
                let (units, _) = one.value.as_chunks::<2>();
                let units = units.iter().map(|two| u16::from_le_bytes(*two));
                char::decode_utf16(units)
                    .map(|letter| letter.unwrap_or('\u{FFFD}'))
                    .collect()
            }
            kind::NARROW => {
                let end = one
                    .value
                    .iter()
                    .rposition(|byte| *byte != 0)
                    .map_or(0, |at| at + 1);
                letters::read(one.value.get(..end)?, self.letters.as_deref(), None).text
            }
            _ => return None,
        };
        let text: &str = text.as_ref();
        Some(text.trim_end_matches('\0').replace('\0', "\u{FFFD}"))
    }

    pub(super) fn bytes(&self, id: u16) -> Option<&[u8]> {
        let one = self.get(id)?;
        (one.kind == kind::BYTES).then_some(one.value.as_slice())
    }

    /// The bytes themselves, without copying them.
    pub(super) fn take_bytes(&mut self, id: u16) -> Option<Vec<u8>> {
        let one = self
            .all
            .iter_mut()
            .find(|one| one.id == id && one.kind == kind::BYTES)?;
        Some(std::mem::take(&mut one.value))
    }

    pub(super) fn number(&self, id: u16) -> Option<i64> {
        let one = self.get(id)?;
        match one.kind {
            kind::SHORT => Some(i64::from(i16::from_le_bytes(*one.value.first_chunk()?))),
            kind::LONG => Some(i64::from(i32::from_le_bytes(*one.value.first_chunk()?))),
            kind::BOOL => Some(i64::from(one.value.first() != Some(&0))),
            _ => None,
        }
    }

    /// Steps of 100 nanoseconds since 1601.
    pub(super) fn time(&self, id: u16) -> Option<ZonedDateTime> {
        let one = self.get(id).filter(|one| one.kind == kind::TIME)?;
        let steps = u64::from_le_bytes(*one.value.first_chunk()?);
        if steps == 0 {
            return None;
        }
        let since = i64::try_from(steps)
            .ok()?
            .checked_sub(116_444_736_000_000_000)?;
        let at = Timestamp::new(
            since.div_euclid(10_000_000),
            i32::try_from(since.rem_euclid(10_000_000)).ok()? * 100,
        );
        Some(at.ok()?.to_zoned_datetime(TimeZone::UTC))
    }

    /// Takes over the character set that the message names, else the one given.
    pub(super) fn set_letters(&mut self, other: Option<String>) {
        let named = [tag::INTERNET_PAGE, tag::MESSAGE_PAGE]
            .iter()
            .find_map(|id| {
                let page = u32::try_from(self.number(*id)?).ok()?;
                (page != 0).then(|| letters::page_label(page))
            });
        self.letters = named.or(other);
    }
}
