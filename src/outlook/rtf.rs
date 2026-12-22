//! The text of a message as RTF: packed ([MS-OXRTFCP]), and holding the HTML or the plain text it was made from
//! ([MS-OXRTFEX]).

use crate::error::Trouble;
use crate::letters;
use crate::read::Room;

/// What the dictionary holds at the beginning: [MS-OXRTFCP] 2.1.2.1.
const FIRST: &[u8] = b"{\\rtf1\\ansi\\mac\\deff0\\deftab720{\\fonttbl;}{\\f0\\fnil \\froman \\fswiss \\fmodern \\fscript \\fdecor MS Sans SerifSymbolArialTimes New RomanCourier{\\colortbl\\red0\\green0\\blue0\r\n\\par \\pard\\plain\\f0\\fs20\\b\\i\\u\\tab\\tx";

/// Unpacks it. The bool says whether it is whole.
pub(super) fn unpack(packed: &[u8], room: &mut Room) -> Result<(Vec<u8>, bool), Trouble> {
    let damaged = Trouble::Damaged("rtf");
    let (head, data) = packed.split_at_checked(16).ok_or(damaged.clone())?;
    let (numbers, _) = head.as_chunks::<4>();
    let [_, size, how, sum] = numbers else {
        return Err(damaged);
    };
    let size = usize::try_from(u32::from_le_bytes(*size)).map_err(|_| damaged.clone())?;
    // It cannot grow more than 17 bytes out of 2: a size beyond it is false.
    let size = size.min(data.len().saturating_mul(9));
    if !room.take(size) {
        return Err(Trouble::TooMuchContent);
    }
    match how {
        b"MELA" => {
            let whole = data.len() >= size;
            return Ok((data.get(..size).unwrap_or(data).to_vec(), whole));
        }
        b"LZFu" => {}
        _ => return Err(damaged),
    }
    let mut ring = [0_u8; 4096];
    for (to, from) in ring.iter_mut().zip(FIRST) {
        *to = *from;
    }
    let mut at = FIRST.len();
    let mut out = Vec::with_capacity(size);
    let mut from = data.iter().copied();
    let mut write = |byte: u8, at: &mut usize, ring: &mut [u8; 4096]| {
        out.push(byte);
        if let Some(place) = ring.get_mut(*at) {
            *place = byte;
        }
        *at = (*at + 1) % 4096;
        out.len() >= size
    };
    let mut whole = false;
    'all: while let Some(control) = from.next() {
        for bit in 0..8 {
            if control >> bit & 1 == 0 {
                let Some(byte) = from.next() else { break 'all };
                if write(byte, &mut at, &mut ring) {
                    whole = true;
                    break 'all;
                }
                continue;
            }
            let (Some(high), Some(low)) = (from.next(), from.next()) else {
                break 'all;
            };
            let place = usize::from(high) << 4 | usize::from(low >> 4);
            if place == at {
                whole = true;
                break 'all;
            }
            for step in 0..usize::from(low & 15) + 2 {
                let byte = ring.get((place + step) % 4096).copied().unwrap_or_default();
                if write(byte, &mut at, &mut ring) {
                    whole = true;
                    break 'all;
                }
            }
        }
    }
    // The end is a reference to the place itself; a file may stop right before it.
    let packed = u32::from_le_bytes(*sum);
    whole &= checksum(data) == packed || checksum_until(data, head) == packed;
    Ok((out, whole))
}

/// CRC-32 as usual, but from 0 and not turned round at the end: [MS-OXRTFCP] 2.1.3.2.
fn checksum(data: &[u8]) -> u32 {
    data.iter().fold(0, |sum: u32, byte| {
        let mut one = (sum ^ u32::from(*byte)) & 0xFF;
        for _ in 0..8 {
            one = if one & 1 == 1 {
                one >> 1 ^ 0xEDB8_8320
            } else {
                one >> 1
            };
        }
        sum >> 8 ^ one
    })
}

/// The same over as many bytes as the head says: some programs put something behind.
fn checksum_until(data: &[u8], head: &[u8]) -> u32 {
    let size = head
        .first_chunk()
        .map_or(0, |size| u32::from_le_bytes(*size));
    let size = usize::try_from(size).unwrap_or(0).saturating_sub(12);
    checksum(data.get(..size).unwrap_or(data))
}

pub(super) enum Original {
    Html(String),
    Text(String),
}

#[derive(Clone, Copy, Default)]
struct State {
    /// In a piece that is no text: fonts, colours, pictures.
    skip: bool,
    fonts: bool,
    /// In a piece that is only for RTF and not of the original.
    only_rtf: bool,
    /// In a tag of the original.
    tag: bool,
    font: u32,
    /// How many letters stand for one beyond ASCII, for programs that do not know it.
    spare: usize,
}

#[derive(Default)]
struct Writer {
    out: String,
    /// Bytes that are not letters yet, and their code page.
    bytes: Vec<u8>,
    page: u32,
    /// Halves of letters beyond 16 bits.
    units: Vec<u16>,
}

impl Writer {
    fn flush(&mut self) {
        if !self.bytes.is_empty() {
            let label = letters::page_label(self.page);
            self.out
                .push_str(&letters::read(&self.bytes, Some(&label), None).text);
            self.bytes.clear();
        }
        if !self.units.is_empty() {
            let units = std::mem::take(&mut self.units);
            self.out
                .extend(char::decode_utf16(units).map(|letter| letter.unwrap_or('\u{FFFD}')));
        }
    }

    fn byte(&mut self, byte: u8, page: u32) {
        if self.page != page || !self.units.is_empty() {
            self.flush();
            self.page = page;
        }
        self.bytes.push(byte);
    }

    fn unit(&mut self, unit: u16) {
        if !self.bytes.is_empty() {
            self.flush();
        }
        self.units.push(unit);
    }

    fn letter(&mut self, letter: char) {
        self.flush();
        self.out.push(letter);
    }
}

/// The code page a font is for: the table of `\fcharset`.
fn page_of(charset: u32) -> Option<u32> {
    Some(match charset {
        0 => 1252,
        77 => 10000,
        128 => 932,
        129 => 949,
        134 => 936,
        136 => 950,
        161 => 1253,
        162 => 1254,
        163 => 1258,
        177 => 1255,
        178 => 1256,
        186 => 1257,
        204 => 1251,
        222 => 874,
        238 => 1250,
        _ => return None,
    })
}

/// Takes out what the RTF was made from; if it was made from nothing else, its own text.
pub(super) fn original(rtf: &[u8]) -> Original {
    let head = rtf.get(..1024).unwrap_or(rtf);
    let html = head.windows(10).any(|part| part == b"\\fromhtml1");
    let mut writer = Writer::default();
    let mut state = State {
        spare: 1,
        ..State::default()
    };
    let mut stack: Vec<State> = Vec::new();
    let mut ansi = 1252;
    let mut fonts: Vec<(u32, u32)> = Vec::new();
    let mut font = 0;
    // Letters still to be left out, for the true one was there.
    let mut spare = 0;
    let mut rest = rtf;
    while let Some((first, tail)) = rest.split_first() {
        rest = tail;
        let hidden = state.skip || state.fonts || state.only_rtf && !state.tag;
        match first {
            b'{' => {
                // Deeper than this nothing has a meaning.
                if stack.len() < 10_000 {
                    stack.push(state);
                }
                spare = 0;
                if let Some(name) = rest.strip_prefix(b"\\*") {
                    let name = name.trim_ascii_start();
                    if name.starts_with(b"\\htmltag") {
                        state.tag = true;
                    } else {
                        state.skip = true;
                    }
                }
            }
            b'}' => {
                state = stack.pop().unwrap_or(state);
                spare = 0;
            }
            b'\r' | b'\n' => {}
            b'\\' => {
                let Some((sign, tail)) = rest.split_first() else {
                    break;
                };
                match sign {
                    b'\'' => {
                        let byte = tail.get(..2).and_then(letters::pair);
                        rest = tail.get(2..).unwrap_or_default();
                        if spare > 0 {
                            spare -= 1;
                        } else if let Some(byte) = byte.filter(|_| !hidden) {
                            let own = fonts.iter().find(|one| one.0 == state.font);
                            writer.byte(byte, own.map_or(ansi, |one| one.1));
                        }
                    }
                    b'a'..=b'z' | b'A'..=b'Z' => {
                        let (word, number, tail) = control(rest);
                        rest = tail;
                        match word {
                            b"htmlrtf" => state.only_rtf = number != Some(0),
                            b"par" | b"line" if !hidden => writer.letter('\n'),
                            b"tab" if !hidden => writer.letter('\t'),
                            b"lquote" if !hidden => writer.letter('‘'),
                            b"rquote" if !hidden => writer.letter('’'),
                            b"ldblquote" if !hidden => writer.letter('“'),
                            b"rdblquote" if !hidden => writer.letter('”'),
                            b"bullet" if !hidden => writer.letter('•'),
                            b"endash" if !hidden => writer.letter('–'),
                            b"emdash" if !hidden => writer.letter('—'),
                            b"ansicpg" => {
                                ansi = number.and_then(|n| u32::try_from(n).ok()).unwrap_or(1252)
                            }
                            b"fonttbl" => state.fonts = true,
                            b"f" => {
                                let number =
                                    number.and_then(|n| u32::try_from(n).ok()).unwrap_or(0);
                                if state.fonts {
                                    font = number
                                } else {
                                    state.font = number
                                }
                            }
                            b"fcharset" if state.fonts && fonts.len() < 1000 => {
                                let page =
                                    number.and_then(|n| u32::try_from(n).ok()).and_then(page_of);
                                if let Some(page) = page {
                                    fonts.push((font, page));
                                }
                            }
                            b"uc" => {
                                state.spare = number
                                    .and_then(|n| usize::try_from(n).ok())
                                    .unwrap_or(1)
                                    .min(16)
                            }
                            b"u" => {
                                if !hidden {
                                    // Above 32767 it is written as a negative number.
                                    let unit = number.unwrap_or(0xFFFD).rem_euclid(65536);
                                    writer.unit(u16::try_from(unit).unwrap_or(0xFFFD));
                                }
                                spare = state.spare;
                            }
                            b"colortbl" | b"stylesheet" | b"info" | b"pict" | b"object"
                            | b"header" | b"footer" | b"listtable" | b"listoverridetable"
                            | b"rsidtbl" | b"generator" => state.skip = true,
                            _ => {}
                        }
                    }
                    _ => {
                        rest = tail;
                        if spare > 0 {
                            spare -= 1;
                        } else if !hidden {
                            match sign {
                                b'{' | b'}' | b'\\' => writer.letter(char::from(*sign)),
                                b'~' => writer.letter('\u{A0}'),
                                b'_' => writer.letter('-'),
                                b'\r' | b'\n' => writer.letter('\n'),
                                _ => {}
                            }
                        }
                    }
                }
            }
            byte => {
                if spare > 0 {
                    spare -= 1;
                } else if !hidden {
                    if byte.is_ascii() {
                        writer.letter(char::from(*byte));
                    } else {
                        let own = fonts.iter().find(|one| one.0 == state.font);
                        writer.byte(*byte, own.map_or(ansi, |one| one.1));
                    }
                }
            }
        }
    }
    writer.flush();
    let text = writer.out.replace('\0', "");
    if html {
        Original::Html(text)
    } else {
        Original::Text(text)
    }
}

/// A word of letters with a number behind it, and what follows.
fn control(from: &[u8]) -> (&[u8], Option<i64>, &[u8]) {
    let end = from
        .iter()
        .position(|byte| !byte.is_ascii_alphabetic())
        .unwrap_or(from.len());
    let (word, rest) = from.split_at(end);
    let sign = usize::from(rest.first() == Some(&b'-'));
    let digits = rest
        .iter()
        .skip(sign)
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    let (number, rest) = if digits == 0 {
        (None, rest)
    } else {
        let (number, rest) = rest.split_at(sign + digits);
        (
            std::str::from_utf8(number)
                .ok()
                .and_then(|number| number.parse().ok()),
            rest,
        )
    };
    (word, number, rest.strip_prefix(b" ").unwrap_or(rest))
}
