//! `Content-Type` and `Content-Disposition`: a word and what is said about it (RFC 2045, 2183, 2231).

use crate::letters;

/// What a part says it is, or how it is to be shown.
#[derive(Debug, Default)]
pub(crate) struct Kind {
    /// In small letters, such as `text/plain` or `attachment`.
    pub(crate) name: String,
    /// Names in small letters.
    pub(crate) about: Vec<(String, String)>,
}

/// A value or a piece of one, as it is written.
struct Raw {
    name: String,
    /// The number of the piece, if it is one.
    piece: Option<u32>,
    /// It is written as RFC 2231 says: percents, and the character set before them.
    coded: bool,
    value: Vec<u8>,
}

impl Kind {
    /// Reads a field whose encoded words are clean already. The bool says whether some letters were labelled wrong.
    pub(crate) fn read(clean: &[u8], hint: Option<&str>) -> (Self, bool) {
        let mut parts = split(clean).into_iter();
        let name = parts.next().unwrap_or_default();
        let name: String = String::from_utf8_lossy(&name)
            .chars()
            .filter(|letter| !letter.is_whitespace() && *letter != '"')
            .collect();
        let raw: Vec<Raw> = parts.filter_map(|part| one(&part)).collect();
        let mut about: Vec<(String, String)> = Vec::new();
        let mut told = false;
        for one in &raw {
            if about.iter().any(|known| known.0 == one.name) {
                continue;
            }
            let same = || raw.iter().filter(|other| other.name == one.name);
            // One in the way of RFC 2231 is the better one: the other is for old programs.
            let mut pieces: Vec<&Raw> = same().filter(|other| other.piece.is_some()).collect();
            if pieces.is_empty() {
                pieces.extend(same().find(|other| other.coded).or_else(|| same().next()));
            }
            pieces.sort_by_key(|piece| piece.piece);
            let (value, other) = join(&pieces, hint);
            told |= other;
            about.push((one.name.clone(), value));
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

fn one(part: &[u8]) -> Option<Raw> {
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
    Some(Raw {
        name,
        piece,
        coded,
        value: unquote(value),
    })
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

/// Puts the pieces of a value together and reads its letters.
fn join(pieces: &[&Raw], hint: Option<&str>) -> (String, bool) {
    if !pieces.iter().any(|piece| piece.coded) {
        let all: Vec<u8> = pieces
            .iter()
            .flat_map(|piece| piece.value.iter().copied())
            .collect();
        return (letters::words(&all), false);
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
    (read.text, read.other || read.broken)
}
