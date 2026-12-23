//! Bytes into text: what character set a message says, and what it really is.

use std::borrow::Cow;

use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
use encoding_rs::{Encoding, GB18030, ISO_2022_JP, UTF_8, UTF_16BE, UTF_16LE, WINDOWS_1252};

use crate::common;
use crate::pages::PAGES;

/// How bytes were read as text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Read {
    pub(crate) text: String,
    /// The character set it was read with.
    pub(crate) used: &'static str,
    /// It is another one than the message says, or it said none and none was plain.
    pub(crate) other: bool,
    /// Some bytes are nothing in it and became U+FFFD.
    pub(crate) broken: bool,
}

/// A character set.
#[derive(Clone, Copy, Debug)]
enum Set {
    Web(&'static Encoding),
    Page(&'static str, &'static str),
    Utf7,
    Utf32(bool),
    Hz,
    Iso2022Kr,
}

/// The set a label means. Beyond those browsers know: what mail and Windows call them besides.
fn find(label: &str) -> Option<Set> {
    // Before anything looks through it: it is asked for at every word of a header.
    if label.len() > 200 {
        return None;
    }
    let label = label.trim_matches(|c: char| c.is_whitespace() || matches!(c, '"' | '\''));
    // RFC 2231 allows a language behind it.
    let label = label.split('*').next().unwrap_or_default();
    if label.is_empty() || label.len() > 40 {
        return None;
    }
    let lower = label.to_ascii_lowercase();
    let set = match lower.as_str() {
        "utf-7" | "utf7" | "unicode-1-1-utf-7" | "x-unicode-2-0-utf-7" => return Some(Set::Utf7),
        "utf-32" | "utf32" | "utf-32le" | "utf-32be" => {
            return Some(Set::Utf32(lower.ends_with("be")));
        }
        "hz-gb-2312" | "hz" => return Some(Set::Hz),
        "iso-2022-kr" | "csiso2022kr" => return Some(Set::Iso2022Kr),
        "utf-8-sig" | "utf_8" | "cp65001" | "utf8mb4" | "utf-8mb4" | "x-utf-8" => UTF_8,
        "x-unknown" | "unknown" | "unknown-8bit" | "default" | "default_charset" => return None,
        "gb18030-2022" | "gb18030-2000" | "gb18030-2005" | "gb-18030" | "gb_18030" | "gb-2312"
        | "euc-cn" | "euccn" | "gb2312-80" | "windows-936-2000" => GB18030,
        "ms932" | "windows-932" | "x-ms-cp932" => encoding_rs::SHIFT_JIS,
        "windows-51932"
        | "x-windows-iso2022jp"
        | "windows-50220"
        | "iso-2022-jp-ms"
        | "iso-2022-jp-1"
        | "iso-2022-jp-2"
        | "iso-2022-jp-3" => {
            if lower.contains("51932") {
                encoding_rs::EUC_JP
            } else {
                ISO_2022_JP
            }
        }
        "big5hkscs" | "windows-950" | "ms950" | "big-5" | "x-big5" => encoding_rs::BIG5,
        "ks_c_5601" | "ksc5601-1987" | "ms949" | "uhc" | "x-windows-949" => encoding_rs::EUC_KR,
        "x-mac-roman" | "macroman" | "x-macroman" => encoding_rs::MACINTOSH,
        _ => {
            if let Some(found) = Encoding::for_label(label.as_bytes()) {
                // Browsers read some sets as nothing, for they are dangerous in pages.
                return (found != encoding_rs::REPLACEMENT).then_some(Set::Web(found));
            }
            let number = lower
                .trim_start_matches("windows-")
                .trim_start_matches("cp")
                .trim_start_matches("ibm")
                .trim_start_matches("ms")
                .trim_start_matches("dos-")
                .trim_start_matches('0');
            if let Some(page) = PAGES.iter().find(|page| page.0 == number) {
                return Some(Set::Page(page.0, page.1));
            }
            if let Ok(number) = number.parse() {
                return by_number(number);
            }
            // Python and Java write them in ways of their own: `big5_tw`, `iso8859_1`, `iso2022_jp`.
            let bare: String = lower.chars().filter(char::is_ascii_alphanumeric).collect();
            let known = [
                ("big5", encoding_rs::BIG5),
                ("eucgb", GB18030),
                ("eucjp", encoding_rs::EUC_JP),
                ("euckr", encoding_rs::EUC_KR),
                ("shiftjis", encoding_rs::SHIFT_JIS),
                ("sjis", encoding_rs::SHIFT_JIS),
                ("iso2022jp", ISO_2022_JP),
                ("gb18030", GB18030),
                ("gb2312", GB18030),
                ("gbk", GB18030),
            ];
            return known
                .iter()
                .find(|one| bare.starts_with(one.0))
                .map(|one| Set::Web(one.1));
        }
    };
    Some(Set::Web(set))
}

/// The set a Windows code page means.
fn by_number(page: u32) -> Option<Set> {
    let set = match page {
        65000 => return Some(Set::Utf7),
        52936 => return Some(Set::Hz),
        50225 => return Some(Set::Iso2022Kr),
        12000 | 12001 => return Some(Set::Utf32(page == 12001)),
        65001 => UTF_8,
        1200 => UTF_16LE,
        1201 => UTF_16BE,
        932 => encoding_rs::SHIFT_JIS,
        936 | 54936 | 51936 | 20936 => GB18030,
        949 | 51949 | 1361 | 20949 => encoding_rs::EUC_KR,
        950 | 20000 | 951 => encoding_rs::BIG5,
        874 | 28601 => encoding_rs::WINDOWS_874,
        866 => encoding_rs::IBM866,
        1250 => encoding_rs::WINDOWS_1250,
        1251 => encoding_rs::WINDOWS_1251,
        1252 | 20127 | 28591 => WINDOWS_1252,
        1253 | 28597 => encoding_rs::WINDOWS_1253,
        1254 | 28599 => encoding_rs::WINDOWS_1254,
        1255 | 28598 | 38598 => encoding_rs::WINDOWS_1255,
        1256 => encoding_rs::WINDOWS_1256,
        1257 => encoding_rs::WINDOWS_1257,
        1258 => encoding_rs::WINDOWS_1258,
        28592 => encoding_rs::ISO_8859_2,
        28593 => encoding_rs::ISO_8859_3,
        28594 => encoding_rs::ISO_8859_4,
        28595 => encoding_rs::ISO_8859_5,
        28596 => encoding_rs::ISO_8859_6,
        28603 => encoding_rs::ISO_8859_13,
        28605 => encoding_rs::ISO_8859_15,
        20866 => encoding_rs::KOI8_R,
        21866 => encoding_rs::KOI8_U,
        20932 | 51932 => encoding_rs::EUC_JP,
        50220..=50222 => ISO_2022_JP,
        10000 => encoding_rs::MACINTOSH,
        10007 => encoding_rs::X_MAC_CYRILLIC,
        _ => {
            let page = page.to_string();
            let found = PAGES.iter().find(|one| one.0 == page)?;
            return Some(Set::Page(found.0, found.1));
        }
    };
    Some(Set::Web(set))
}

/// Whether a label means a set.
pub(crate) fn is_known(label: &str) -> bool {
    find(label).is_some()
}

/// The label of a Windows code page, for [`read`].
#[cfg(feature = "outlook")]
pub(crate) fn page_label(page: u32) -> String {
    format!("cp{page}")
}

impl Set {
    fn name(self) -> &'static str {
        match self {
            Self::Web(set) if set == encoding_rs::GBK || set == GB18030 => "gb18030",
            Self::Web(set) => set.name(),
            Self::Page(number, _) => number,
            Self::Utf7 => "UTF-7",
            Self::Utf32(_) => "UTF-32",
            Self::Hz => "HZ-GB-2312",
            Self::Iso2022Kr => "ISO-2022-KR",
        }
    }

    /// The text, and whether some bytes meant nothing.
    fn decode(self, bytes: &[u8]) -> (String, bool) {
        match self {
            Self::Web(set) => {
                let bytes = if set == ISO_2022_JP {
                    Cow::Owned(joined(bytes))
                } else {
                    Cow::Borrowed(bytes)
                };
                let (text, broken) = set.decode_without_bom_handling(&bytes);
                (text.into_owned(), broken)
            }
            Self::Page(_, upper) => {
                let upper: Vec<char> = upper.chars().collect();
                let mut text = String::with_capacity(bytes.len() * 2);
                for byte in bytes {
                    match byte.checked_sub(128) {
                        None => text.push(char::from(*byte)),
                        Some(at) => {
                            text.push(upper.get(usize::from(at)).copied().unwrap_or('\u{FFFD}'));
                        }
                    }
                }
                let broken = text.contains('\u{FFFD}');
                (text, broken)
            }
            Self::Utf7 => utf7(bytes),
            Self::Utf32(big) => utf32(bytes, big),
            Self::Hz => shifted(bytes, Shift::Hz),
            Self::Iso2022Kr => shifted(bytes, Shift::Korean),
        }
    }

    /// Whether any bytes at all are something in it, so that a clean reading proves nothing.
    fn takes_all(self) -> bool {
        match self {
            Self::Web(set) => set.is_single_byte(),
            Self::Page(..) => true,
            _ => false,
        }
    }
}

/// Japanese of seven bits without the signs that switch to a set and at once to another: programs that put pieces
/// together leave them, and the standard of the web takes them for damage.
fn joined(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut rest = bytes;
    while let Some((first, tail)) = rest.split_first() {
        let switch = |at: usize| {
            matches!(
                rest.get(at..at + 3),
                Some([0x1B, b'(', b'B' | b'J' | b'I'] | [0x1B, b'$', b'@' | b'B'])
            )
        };
        if *first == 0x1B && switch(0) && switch(3) {
            rest = rest.get(3..).unwrap_or_default();
            continue;
        }
        out.push(*first);
        rest = tail;
    }
    out
}

/// UTF-7, RFC 2152.
fn utf7(bytes: &[u8]) -> (String, bool) {
    let mut text = String::with_capacity(bytes.len());
    let mut broken = false;
    let mut rest = bytes;
    while let Some((first, tail)) = rest.split_first() {
        rest = tail;
        if *first != b'+' {
            if first.is_ascii() {
                text.push(char::from(*first));
            } else {
                text.push('\u{FFFD}');
                broken = true;
            }
            continue;
        }
        if let Some(tail) = rest.strip_prefix(b"-") {
            text.push('+');
            rest = tail;
            continue;
        }
        let (mut bits, mut count) = (0_u32, 0_u32);
        let mut units = Vec::new();
        while let Some((byte, tail)) = rest.split_first() {
            let Some(value) = sextet(*byte) else { break };
            rest = tail;
            bits = (bits << 6 | u32::from(value)) & 0x3F_FFFF;
            count += 6;
            if count >= 16 {
                count -= 16;
                units.push(((bits >> count) & 0xFFFF) as u16);
            }
        }
        broken |= units.is_empty();
        for unit in char::decode_utf16(units) {
            broken |= unit.is_err();
            text.push(unit.unwrap_or('\u{FFFD}'));
        }
        rest = rest.strip_prefix(b"-").unwrap_or(rest);
    }
    (text, broken)
}

/// The value of a letter of base64.
fn sextet(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

fn utf32(bytes: &[u8], big: bool) -> (String, bool) {
    let (big, bytes) = if let Some(rest) = bytes.strip_prefix(&[0, 0, 0xFE, 0xFF]) {
        (true, rest)
    } else if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE, 0, 0]) {
        (false, rest)
    } else {
        (big, bytes)
    };
    let (whole, rest) = bytes.as_chunks::<4>();
    let mut broken = !rest.is_empty();
    let mut text = String::with_capacity(whole.len());
    for four in whole {
        let number = if big {
            u32::from_be_bytes(*four)
        } else {
            u32::from_le_bytes(*four)
        };
        let letter = char::from_u32(number);
        broken |= letter.is_none();
        text.push(letter.unwrap_or('\u{FFFD}'));
    }
    (text, broken)
}

#[derive(Clone, Copy, PartialEq)]
enum Shift {
    /// RFC 1843: `~{` and `~}`.
    Hz,
    /// RFC 1557: shift out and shift in.
    Korean,
}

/// Sets of seven bits that switch between ASCII and a set of two bytes: the same as GB 2312 and EUC-KR without
/// their highest bit.
fn shifted(bytes: &[u8], kind: Shift) -> (String, bool) {
    let mut plain = Vec::with_capacity(bytes.len());
    let mut wide = false;
    let mut rest = bytes;
    while let Some((first, tail)) = rest.split_first() {
        match (kind, *first, tail.first()) {
            (Shift::Hz, b'~', Some(b'{')) => wide = true,
            (Shift::Hz, b'~', Some(b'}')) => wide = false,
            (Shift::Hz, b'~', Some(b'~')) if !wide => plain.push(b'~'),
            (Shift::Hz, b'~', Some(b'\n')) if !wide => {}
            (Shift::Korean, 0x0E, _) => {
                wide = true;
                rest = tail;
                continue;
            }
            (Shift::Korean, 0x0F, _) => {
                wide = false;
                rest = tail;
                continue;
            }
            (Shift::Korean, 0x1B, _) if rest.starts_with(b"\x1B$)C") => {
                rest = rest.get(4..).unwrap_or_default();
                continue;
            }
            (_, byte, _) => {
                if byte == b'\n' {
                    wide = false;
                }
                plain.push(if wide && byte > 0x20 {
                    byte | 0x80
                } else {
                    byte
                });
                rest = tail;
                continue;
            }
        }
        rest = tail.get(1..).unwrap_or_default();
    }
    let set = match kind {
        Shift::Hz => GB18030,
        Shift::Korean => encoding_rs::EUC_KR,
    };
    let (text, broken) = set.decode_without_bom_handling(&plain);
    (text.into_owned(), broken)
}

/// Whether bytes that are UTF-8 are so by more than chance. Two letters of Chinese may be one of Greek or Russian in it:
/// about each seventh is, so five in a row are not. Two of three or four bytes never are, and neither are single ones
/// within words of ASCII: `für`, `Größe`.
fn no_chance(text: &str) -> bool {
    let (mut long, mut all, mut alone, mut lone) = (0, 0, 0, true);
    let mut before = ' ';
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        if !letter.is_ascii() {
            let next = letters.peek().copied().unwrap_or(' ');
            long += usize::from(letter >= '\u{800}');
            all += 1;
            lone &= before.is_ascii() && next.is_ascii();
            alone += usize::from(before.is_ascii_alphabetic() || next.is_ascii_alphabetic());
        }
        if long == 2 || all == 5 {
            return true;
        }
        before = letter;
    }
    alone == all && all >= if lone { 2 } else { 3 }
}

/// Whether most bytes above ASCII stand next to each other: words of a script that has no letters in ASCII. In the
/// languages of Western Europe an accent mostly stands alone.
fn dense(bytes: &[u8], least: usize) -> bool {
    let (mut high, mut paired, mut before) = (0_usize, 0_usize, false);
    for byte in bytes.iter().take(1 << 16) {
        let now = *byte >= 0x80;
        high += usize::from(now);
        paired += usize::from(now && before);
        before = now;
    }
    high >= least && paired * 5 >= high * 2
}

/// What is seen of a long text to tell its set: a quarter of a megabyte.
fn head(bytes: &[u8]) -> &[u8] {
    bytes.get(..1 << 18).unwrap_or(bytes)
}

fn guess(bytes: &[u8]) -> Set {
    let mut detector = EncodingDetector::new(Iso2022JpDetection::Allow);
    detector.feed(head(bytes), true);
    let set = detector.guess(None, Utf8Detection::Deny);
    Set::Web(if set == encoding_rs::GBK {
        GB18030
    } else {
        set
    })
}

/// The set of an eastern language in which a text is made of common letters, if there is one. `hint` wins if it is
/// as good.
fn eastern(bytes: &[u8], hint: Option<Set>) -> Option<Set> {
    if !dense(bytes, 2) {
        return None;
    }
    let near = |set: &'static Encoding| {
        let (text, broken) = set.decode_without_bom_handling(bytes.get(..2000).unwrap_or(bytes));
        // A long text may be cut within a letter here.
        if broken && bytes.len() <= 2000 {
            0
        } else {
            common::share(set, &text)
        }
    };
    let sets = [
        GB18030,
        encoding_rs::BIG5,
        encoding_rs::EUC_KR,
        encoding_rs::SHIFT_JIS,
        encoding_rs::EUC_JP,
    ];
    let (share, set) = sets
        .into_iter()
        .map(|set| (near(set), set))
        .max_by_key(|one| one.0)?;
    if share < 40 {
        return None;
    }
    match hint {
        Some(Set::Web(hint)) if sets.contains(&hint) && near(hint) + 10 >= share => {
            Some(Set::Web(hint))
        }
        _ => Some(Set::Web(set)),
    }
}

/// Reads bytes as text: `label` is what the message says, `hint` what another part of it says.
///
/// What it says is believed unless the bytes speak against it: then UTF-8 if all of it is, else the hint, else the
/// likeliest. This is said in `other`.
pub(crate) fn read(bytes: &[u8], label: Option<&str>, hint: Option<&str>) -> Read {
    let said = label.and_then(find);
    let mut found = choose(bytes, said, hint);
    // A label nobody knows is worth telling even if the text is plain.
    if label.is_some_and(|label| !label.trim().is_empty()) && said.is_none() {
        found.other = true;
    }
    if found.text.contains('\0') {
        found.text = found.text.replace('\0', "\u{FFFD}");
        found.broken = true;
    }
    if found.text.contains('\r') {
        found.text = lines(&found.text);
    }
    found
}

fn choose(bytes: &[u8], said: Option<Set>, hint: Option<&str>) -> Read {
    let take = |set: Set, other: bool| {
        let (text, broken) = set.decode(bytes);
        Read {
            text,
            used: set.name(),
            other,
            broken,
        }
    };
    // A byte order mark is what the text says of itself. That of UTF-32 begins as that of UTF-16 does.
    if (bytes.starts_with(&[0xFF, 0xFE, 0, 0]) || bytes.starts_with(&[0, 0, 0xFE, 0xFF]))
        && bytes.len().is_multiple_of(4)
    {
        return take(Set::Utf32(false), false);
    }
    if let Some((set, mark)) = Encoding::for_bom(bytes) {
        let (text, broken) = set.decode_without_bom_handling(bytes.get(mark..).unwrap_or_default());
        return Read {
            text: text.into_owned(),
            used: set.name(),
            other: false,
            broken,
        };
    }
    if let Some(set) = said
        && match set {
            Set::Utf7 | Set::Utf32(_) | Set::Hz | Set::Iso2022Kr => true,
            Set::Web(web) => !web.is_ascii_compatible(),
            Set::Page(..) => false,
        }
    {
        let found = take(set, false);
        // UTF-16 can be told: a text of letters that are all nothing, or all from planes nobody writes, is not one.
        if !found.broken || bytes.contains(&0) {
            return found;
        }
        return match std::str::from_utf8(bytes) {
            Ok(text) if !bytes.contains(&0x1B) => plain(text, "UTF-8", true),
            _ => found,
        };
    }
    if bytes.is_ascii() {
        // Japanese of seven bits often goes under another name.
        if bytes.contains(&0x1B) {
            let found = take(Set::Web(ISO_2022_JP), true);
            if !found.broken && !found.text.is_ascii() {
                return found;
            }
        }
        let text = String::from_utf8_lossy(bytes);
        return plain(&text, said.map_or("US-ASCII", Set::name), false);
    }
    let utf8 = std::str::from_utf8(bytes).ok();
    let is_utf8 = matches!(said, Some(Set::Web(set)) if set == UTF_8);
    if let Some(text) = utf8 {
        let believed = match said {
            None => true,
            Some(_) if is_utf8 => true,
            Some(set) if set.takes_all() => true,
            Some(set) => no_chance(text) || set.decode(bytes).1,
        };
        if believed {
            return plain(text, "UTF-8", !is_utf8 && said.is_some());
        }
    }
    let Some(set) = said else {
        return best(bytes, hint);
    };
    let found = take(set, false);
    if set.takes_all() {
        // Everything is something in it. It is not believed if the text is dense with letters that make no word there.
        if matches!(set, Set::Web(web) if web == WINDOWS_1252) && dense(bytes, 4) {
            let other = best(bytes, hint);
            if !other.broken && other.used != set.name() {
                return other;
            }
        }
        return found;
    }
    if !found.broken {
        return found;
    }
    // One letter cut or spoiled does not make the label wrong.
    let wrong = found.text.chars().filter(|c| *c == '\u{FFFD}').count();
    let strange = found.text.chars().filter(|c| !c.is_ascii()).count();
    if wrong * 10 <= strange {
        return found;
    }
    let other = best(bytes, hint);
    if other.broken { found } else { other }
}

fn plain(text: &str, used: &'static str, other: bool) -> Read {
    Read {
        text: text.to_owned(),
        used,
        other,
        broken: false,
    }
}

/// Without a label that can be true: the set of an eastern language if it is plainly one, else the hint, else the
/// likeliest.
fn best(bytes: &[u8], hint: Option<&str>) -> Read {
    let hint = hint.and_then(find).and_then(|set| match set {
        Set::Web(web) if web == encoding_rs::GBK => Some(Set::Web(GB18030)),
        // One that is not made of ASCII would have been seen.
        Set::Web(web) => web.is_ascii_compatible().then_some(set),
        Set::Page(..) => Some(set),
        _ => None,
    });
    let one_byte = hint.filter(|set| set.takes_all() && !dense(bytes, 4));
    let found = eastern(bytes, hint).or(one_byte);
    for set in [found, Some(guess(bytes)), hint].into_iter().flatten() {
        let (text, broken) = set.decode(bytes);
        if !broken {
            return Read {
                text,
                used: set.name(),
                other: true,
                broken,
            };
        }
    }
    Read {
        text: String::from_utf8_lossy(bytes).into_owned(),
        used: "UTF-8",
        other: true,
        broken: true,
    }
}

/// All line ends as `\n`.
pub(crate) fn lines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// Makes the value of a header field clean: every encoded word (RFC 2047), and every run of bytes above ASCII,
/// becomes one in UTF-8, read as [`read`] does. Words next to each other are joined before, for some programs cut
/// letters in two. What remains is for a parser that knows the grammar.
///
/// The bool says whether some of it was labelled wrong or is broken.
pub(crate) fn clean<'a>(raw: &'a [u8], hint: Option<&str>) -> (Cow<'a, [u8]>, bool) {
    let has_words = find_in(raw, b"=?").is_some();
    if !has_words && raw.is_ascii() && !raw.contains(&0x1B) {
        return (Cow::Borrowed(raw), false);
    }
    let mut told = false;
    let mut out = Vec::with_capacity(raw.len());
    let mut rest = raw;
    // Where no word ends any more none has to be sought.
    let mut ends = has_words;
    // The word before: its label and its bytes, with where it ended in `out`.
    let mut held: Option<(String, Vec<u8>)> = None;
    while !rest.is_empty() {
        let next = if ends { find_in(rest, b"=?") } else { None };
        let (before, tail) = rest.split_at(next.unwrap_or(rest.len()));
        let between = before.iter().all(u8::is_ascii_whitespace);
        if !between || next.is_none() {
            if let Some((label, bytes)) = held.take() {
                told |= flush(&mut out, &label, &bytes, hint);
            }
            told |= eight_bits(&mut out, before, hint);
        } else if held.is_none() {
            out.extend_from_slice(before);
        }
        let Some(_) = next else { break };
        match word(tail) {
            Word::Is { label, bytes, end } => {
                match &mut held {
                    Some((last, all)) if last.eq_ignore_ascii_case(&label) => all.extend(bytes),
                    _ => {
                        if let Some((label, bytes)) = held.take() {
                            told |= flush(&mut out, &label, &bytes, hint);
                            out.push(b' ');
                        }
                        held = Some((label, bytes));
                    }
                }
                rest = tail.get(end..).unwrap_or_default();
            }
            Word::Not | Word::Endless => {
                if let Some((label, bytes)) = held.take() {
                    told |= flush(&mut out, &label, &bytes, hint);
                    out.push(b' ');
                }
                ends = !matches!(word(tail), Word::Endless);
                out.extend_from_slice(b"=?");
                rest = tail.get(2..).unwrap_or_default();
            }
        }
    }
    if let Some((label, bytes)) = held {
        told |= flush(&mut out, &label, &bytes, hint);
    }
    (Cow::Owned(out), told)
}

enum Word {
    Is {
        label: String,
        bytes: Vec<u8>,
        end: usize,
    },
    Not,
    /// It is like one, but nothing behind it ends one.
    Endless,
}

/// The encoded word `raw` begins with.
fn word(raw: &[u8]) -> Word {
    let head = raw.get(2..).unwrap_or_default();
    let near = head.get(..64).unwrap_or(head);
    let Some(mark) = near.iter().position(|byte| *byte == b'?') else {
        return Word::Not;
    };
    let label = String::from_utf8_lossy(head.get(..mark).unwrap_or_default()).into_owned();
    if label.contains(|c: char| c.is_whitespace() || c.is_control() || c == '=') {
        return Word::Not;
    }
    let base64 = match head.get(mark + 1..mark + 3) {
        Some([b'B' | b'b', b'?']) => true,
        Some([b'Q' | b'q', b'?']) => false,
        _ => return Word::Not,
    };
    let from = mark + 3;
    let data = head.get(from..).unwrap_or_default();
    let Some(length) = find_in(data, b"?=") else {
        return Word::Endless;
    };
    let data = data.get(..length).unwrap_or_default();
    let bytes = if base64 {
        sixty_four(data)
    } else {
        quoted(data)
    };
    Word::Is {
        label,
        bytes,
        end: 2 + from + length + 2,
    }
}

/// Puts one clean word at the end of `out`.
fn flush(out: &mut Vec<u8>, label: &str, bytes: &[u8], hint: Option<&str>) -> bool {
    let read = read(bytes, Some(label), hint);
    encode(out, &read.text);
    read.other || read.broken
}

/// `text` as an encoded word in UTF-8. A line break in it becomes a space, so that a word cannot begin a field.
fn encode(out: &mut Vec<u8>, text: &str) {
    if text.is_empty() {
        return;
    }
    out.extend_from_slice(b"=?utf-8?Q?");
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() {
            out.push(byte);
        } else {
            let byte = if byte.is_ascii_control() { b' ' } else { byte };
            let digit = |value: u8| b"0123456789ABCDEF".get(usize::from(value)).copied();
            out.push(b'=');
            out.extend(digit(byte >> 4));
            out.extend(digit(byte & 15));
        }
    }
    out.extend_from_slice(b"?=");
}

/// Copies what is no word. Bytes above ASCII are read by their set.
fn eight_bits(out: &mut Vec<u8>, bytes: &[u8], hint: Option<&str>) -> bool {
    if std::str::from_utf8(bytes).is_ok() && !bytes.contains(&0x1B) {
        out.extend_from_slice(bytes);
        return false;
    }
    let read = read(bytes, None, hint);
    out.extend_from_slice(read.text.as_bytes());
    read.other || read.broken
}

/// The text of a value that [`clean`] has made clean.
pub(crate) fn words(clean: &[u8]) -> String {
    let mut out = Vec::with_capacity(clean.len());
    let mut rest = clean;
    let mut after_word = false;
    while let Some(at) = find_in(rest, b"=?") {
        let (before, tail) = rest.split_at(at);
        let Word::Is { bytes, end, .. } = word(tail) else {
            break;
        };
        if !after_word || !before.iter().all(u8::is_ascii_whitespace) {
            out.extend_from_slice(before);
        }
        out.extend_from_slice(&bytes);
        rest = tail.get(end..).unwrap_or_default();
        after_word = true;
    }
    out.extend_from_slice(rest);
    String::from_utf8_lossy(&out).into_owned()
}

/// Base64 as it is in encoded words: padding may be missing, or stand in the middle.
pub(crate) fn sixty_four(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() / 4 * 3 + 3);
    let (mut bits, mut count) = (0_u32, 0_u32);
    for byte in data {
        match sextet(*byte) {
            Some(value) => {
                bits = (bits << 6 | u32::from(value)) & 0xFF_FFFF;
                count += 6;
                if count >= 8 {
                    count -= 8;
                    out.push(((bits >> count) & 0xFF) as u8);
                }
            }
            None if *byte == b'=' => count = 0,
            None => {}
        }
    }
    out
}

/// The Q encoding.
fn quoted(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut rest = data;
    while let Some((first, tail)) = rest.split_first() {
        rest = tail;
        match first {
            b'_' => out.push(b' '),
            b'=' => match tail.get(..2).and_then(pair) {
                Some(byte) => {
                    out.push(byte);
                    rest = tail.get(2..).unwrap_or_default();
                }
                None => out.push(b'='),
            },
            other => out.push(*other),
        }
    }
    out
}

/// A byte from two hexadecimal digits.
pub(crate) fn pair(two: &[u8]) -> Option<u8> {
    let digit = |byte: &u8| char::from(*byte).to_digit(16);
    let [high, low] = two else { return None };
    u8::try_from(digit(high)? * 16 + digit(low)?).ok()
}

/// Where `what` begins.
pub(crate) fn find_in(bytes: &[u8], what: &[u8; 2]) -> Option<usize> {
    let [first, second] = *what;
    let mut from = 0;
    loop {
        let rest = bytes.get(from..)?;
        let at = rest.iter().position(|byte| *byte == first)?;
        if rest.get(at + 1) == Some(&second) {
            return Some(from + at);
        }
        from += at + 1;
    }
}

/// The character set an HTML text names in its head.
pub(crate) fn of_html(bytes: &[u8]) -> Option<String> {
    let head = bytes.get(..4096).unwrap_or(bytes);
    let lower = head.to_ascii_lowercase();
    let lower = String::from_utf8_lossy(&lower);
    let mut rest = lower.as_ref();
    while let Some(at) = rest.find("<meta") {
        rest = rest.get(at + 5..).unwrap_or_default();
        let tag = rest.split('>').next().unwrap_or_default();
        if let Some(at) = tag.find("charset") {
            let value = tag.get(at + 7..).unwrap_or_default().trim_start();
            let value = value.strip_prefix('=').unwrap_or_default();
            let value = value.trim_start().trim_start_matches(['"', '\'']);
            let end =
                value.find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ';' | '/'));
            let value = value.get(..end.unwrap_or(value.len())).unwrap_or_default();
            if !value.is_empty() {
                return Some(value.to_owned());
            }
        }
    }
    None
}
