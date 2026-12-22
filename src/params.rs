//! `Content-Type` and `Content-Disposition`: a word and what is said about it (RFC 2045, 2183, 2231).

use std::collections::HashMap;

use crate::checked::uncomment;
use crate::letters;

/// What a part says it is, or how it is to be shown.
#[derive(Debug, Default)]
pub(crate) struct Kind {
    /// In small letters, such as `text/plain` or `attachment`.
    pub(crate) name: String,
    /// Names in small letters.
    pub(crate) about: Vec<(String, String)>,
}

/// What was not as it should be.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Told {
    /// Some letters were labelled wrong.
    pub(crate) letters: bool,
    /// A piece of a value is missing: it ends there.
    pub(crate) gap: bool,
}

/// A value or a piece of one, as it is written.
struct Raw {
    /// The number of the piece, if it is one.
    piece: Option<u32>,
    /// It is written as RFC 2231 says: percents, and the character set before them.
    coded: bool,
    value: Vec<u8>,
}

impl Kind {
    /// Reads a field whose encoded words are clean already.
    pub(crate) fn read(clean: &[u8], hint: Option<&str>) -> (Self, Told) {
        let mut parts = split(clean).into_iter();
        let name = parts.next().unwrap_or_default();
        let name: String = uncomment(&String::from_utf8_lossy(&name))
            .chars()
            .filter(|letter| !letter.is_whitespace() && *letter != '"')
            .collect();
        // All that is said under one name, the names in the order they come.
        let mut names: Vec<String> = Vec::new();
        let mut said: HashMap<String, Vec<Raw>> = HashMap::new();
        for (name, raw) in parts.filter_map(|part| one(&part)) {
            match said.get_mut(&name) {
                Some(all) => all.push(raw),
                None => {
                    names.push(name.clone());
                    said.insert(name, vec![raw]);
                }
            }
        }
        let mut told = Told::default();
        let mut about = Vec::with_capacity(names.len());
        for name in names {
            let value = join(said.remove(&name).unwrap_or_default(), hint, &mut told);
            about.push((name, value));
        }
        let kind = Self {
            name: name.to_ascii_lowercase(),
            about,
        };
        (kind, told)
    }

    pub(crate) fn get(&self, name: &str) -> Option<&str> {
        self.about
            .iter()
            .find(|one| one.0 == name)
            .map(|one| one.1.as_str())
    }
}

/// Parts at `;`, not within quotes. Quotes that never end are taken for letters.
fn split(value: &[u8]) -> Vec<Vec<u8>> {
    let mut parts = Vec::new();
    let mut part = Vec::new();
    let mut rest = value;
    let mut quotes = rest.iter().filter(|byte| **byte == b'"').count();
    let mut quoted = false;
    while let Some((first, tail)) = rest.split_first() {
        rest = tail;
        match first {
            b'\\' if quoted => {
                part.push(b'\\');
                if let Some((next, tail)) = rest.split_first() {
                    quotes -= usize::from(*next == b'"');
                    part.push(*next);
                    rest = tail;
                }
                continue;
            }
            b'"' => {
                quotes -= 1;
                quoted = !quoted && quotes > 0;
            }
            b';' if !quoted => {
                parts.push(std::mem::take(&mut part));
                continue;
            }
            _ => {}
        }
        part.push(*first);
    }
    parts.push(part);
    parts
}

/// One `name=value`.
fn one(part: &[u8]) -> Option<(String, Raw)> {
    let part = part.trim_ascii();
    let at = part.iter().position(|byte| *byte == b'=')?;
    let (name, value) = part.split_at(at);
    let name = String::from_utf8_lossy(name.trim_ascii()).to_ascii_lowercase();
    let value = value.get(1..)?.trim_ascii();
    let (name, coded) = match name.strip_suffix('*') {
        Some(name) => (name.to_owned(), true),
        None => (name, false),
    };
    let (name, piece) = match name.split_once('*') {
        Some((name, piece)) => (name.trim().to_owned(), Some(piece.trim().parse().ok()?)),
        None => (name, None),
    };
    if name.is_empty() {
        return None;
    }
    let raw = Raw {
        piece,
        coded,
        value: unquote(value),
    };
    Some((name, raw))
}

/// Takes the quotes off. In a name with a path of Windows, `\` stands for itself: only before a quote or another `\`
/// it is a sign.
fn unquote(value: &[u8]) -> Vec<u8> {
    let Some(inside) = value.strip_prefix(b"\"") else {
        // A comment may stand behind it.
        let end = value.windows(2).position(|two| two == b" (");
        return value
            .get(..end.unwrap_or(value.len()))
            .unwrap_or(value)
            .to_vec();
    };
    let mut out = Vec::with_capacity(inside.len());
    let mut rest = inside;
    while let Some((first, tail)) = rest.split_first() {
        rest = tail;
        match (first, tail.first()) {
            (b'\\', Some(next @ (b'"' | b'\\'))) => {
                out.push(*next);
                rest = tail.get(1..).unwrap_or_default();
            }
            (b'"', _) => break,
            _ => out.push(*first),
        }
    }
    out
}

/// Which of the values under one name count: those in the way of RFC 2231 are the better ones, for the other is there
/// for old programs. Of the same twice, the first.
fn pieces(mut all: Vec<Raw>, told: &mut Told) -> Vec<Raw> {
    if !all.iter().any(|one| one.piece.is_some()) {
        let best = all.iter().position(|one| one.coded).unwrap_or(0);
        all.truncate(best + 1);
        return all.split_off(best);
    }
    all.retain(|one| one.piece.is_some());
    all.sort_by_key(|one| one.piece);
    all.dedup_by_key(|one| one.piece);
    // Some count from 1.
    let first = all.first().and_then(|one| one.piece).unwrap_or(0);
    let whole = (first..)
        .zip(&all)
        .take_while(|(at, one)| one.piece == Some(*at))
        .count();
    told.gap |= whole < all.len() || first > 1;
    all.truncate(whole);
    all
}

/// Puts the pieces of a value together and reads its letters.
fn join(all: Vec<Raw>, hint: Option<&str>, told: &mut Told) -> String {
    let pieces = pieces(all, told);
    if !pieces.iter().any(|piece| piece.coded) {
        let all: Vec<u8> = pieces.into_iter().flat_map(|piece| piece.value).collect();
        return letters::words(&all);
    }
    let mut label = None;
    let mut bytes = Vec::new();
    for (at, piece) in pieces.iter().enumerate() {
        let mut value = piece.value.as_slice();
        if !piece.coded {
            bytes.extend_from_slice(value);
            continue;
        }
        // `utf-8'en'text`, which by the rule only the first piece has.
        if label.is_none() {
            let mut parts = value.splitn(3, |byte| *byte == b'\'');
            if let (Some(set), Some(_), Some(text)) = (parts.next(), parts.next(), parts.next()) {
                let set = String::from_utf8_lossy(set);
                if at == 0 || letters::is_known(&set) {
                    label = Some(set.into_owned());
                    value = text;
                }
            }
        }
        while let Some((first, tail)) = value.split_first() {
            value = tail;
            match tail
                .get(..2)
                .and_then(letters::pair)
                .filter(|_| *first == b'%')
            {
                Some(byte) => {
                    bytes.push(byte);
                    value = tail.get(2..).unwrap_or_default();
                }
                None => bytes.push(*first),
            }
        }
    }
    let label = label.filter(|label| !label.is_empty());
    let read = letters::read(&bytes, label.as_deref(), hint);
    told.letters |= read.other || read.broken;
    read.text
}
