//! Names of mailboxes beyond ASCII: the UTF-7 of RFC 3501, 5.1.3.

use base64::Engine;
use base64::alphabet::IMAP_MUTF7;
use base64::engine::DecodePaddingMode;
use base64::engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig};

const LETTERS: GeneralPurpose = GeneralPurpose::new(
    &IMAP_MUTF7,
    GeneralPurposeConfig::new()
        .with_encode_padding(false)
        .with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

/// A name as it goes over the line.
pub(super) fn written(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut units: Vec<u8> = Vec::new();
    let flush = |units: &mut Vec<u8>, out: &mut String| {
        if !units.is_empty() {
            out.push('&');
            out.push_str(&LETTERS.encode(&units));
            out.push('-');
            units.clear();
        }
    };
    for letter in name.chars() {
        if matches!(letter, ' '..='~') {
            flush(&mut units, &mut out);
            out.push(letter);
            if letter == '&' {
                out.push('-');
            }
        } else {
            let mut two = [0; 2];
            units.extend(
                letter
                    .encode_utf16(&mut two)
                    .iter()
                    .flat_map(|unit| unit.to_be_bytes()),
            );
        }
    }
    flush(&mut units, &mut out);
    out
}

/// A name as people read it. One that is not written by the rule stays as it is.
pub(super) fn read(name: &str) -> String {
    let try_it = || -> Option<String> {
        let mut out = String::with_capacity(name.len());
        let mut rest = name;
        while let Some((before, tail)) = rest.split_once('&') {
            out.push_str(before);
            let (inside, tail) = tail.split_once('-')?;
            rest = tail;
            if inside.is_empty() {
                out.push('&');
                continue;
            }
            let bytes = LETTERS.decode(inside).ok()?;
            let (units, over) = bytes.as_chunks::<2>();
            if !over.is_empty() {
                return None;
            }
            let units = units.iter().map(|unit| u16::from_be_bytes(*unit));
            for letter in char::decode_utf16(units) {
                out.push(letter.ok()?);
            }
        }
        out.push_str(rest);
        Some(out)
    };
    // It must give the same again, or it could not be opened by its name.
    try_it()
        .filter(|read| written(read) == name)
        .unwrap_or_else(|| name.to_owned())
}
