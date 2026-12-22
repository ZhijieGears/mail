//! What a server says, line by line: RFC 9051, 4 and 7.

use super::{Fault, Limits};

/// Bytes of one line without its literals. The numbers of a million messages fit into it.
const LINE: usize = 16 << 20;
/// Values in one line.
const ITEMS: usize = 20_000;

/// Gathers what comes until a line is whole, with the literals in it.
pub(super) struct Lines {
    limits: Limits,
    came: Vec<u8>,
    /// Where the line begins that is not whole yet.
    from: usize,
    /// Up to where it was looked at.
    at: usize,
    /// Bytes of literals in it.
    literal: usize,
    /// All that came since something was asked.
    total: usize,
}

impl Lines {
    pub(super) fn new(limits: Limits) -> Self {
        Self {
            limits,
            came: Vec::new(),
            from: 0,
            at: 0,
            literal: 0,
            total: 0,
        }
    }

    /// Something new is asked: what came before counts no more.
    pub(super) fn begin(&mut self) {
        self.total = 0;
    }

    pub(super) fn feed(&mut self, came: &[u8]) -> Result<(), Fault> {
        self.total = self.total.saturating_add(came.len());
        if self.total > self.limits.answer {
            return Err(Fault::TooLarge);
        }
        self.came.extend_from_slice(came);
        Ok(())
    }

    /// The next whole line.
    pub(super) fn next(&mut self) -> Result<Option<Line>, Fault> {
        loop {
            // A literal may not have come whole.
            let rest = self.came.get(self.at..).unwrap_or_default();
            let Some(end) = rest.iter().position(|byte| *byte == b'\n') else {
                if self.at <= self.came.len() {
                    self.at = self.came.len();
                }
                let line = self.came.len().saturating_sub(self.from + self.literal);
                if line > LINE {
                    return Err(Fault::TooLarge);
                }
                // What is done with goes, once for all that came together.
                if self.from > 0 {
                    self.came.drain(..self.from);
                    self.at -= self.from;
                    self.from = 0;
                }
                return Ok(None);
            };
            let end = self.at + end + 1;
            let line = self.came.get(self.from..end).unwrap_or_default();
            if let Some(length) = literal(line) {
                if length > self.limits.message {
                    return Err(Fault::TooLarge);
                }
                self.literal += length;
                self.at = end + length;
                continue;
            }
            self.literal = 0;
            let bytes = if self.from == 0 && end > self.came.len() / 2 {
                // A large message is not copied, only the little that is behind it.
                let rest = self.came.split_off(end);
                self.at = 0;
                std::mem::replace(&mut self.came, rest)
            } else {
                let bytes = line.to_vec();
                self.from = end;
                self.at = end;
                bytes
            };
            return Ok(Some(Line(bytes)));
        }
    }
}

/// The length of the literal that a line announces at its end: `{12}`, `{12+}`.
fn literal(line: &[u8]) -> Option<usize> {
    let line = line
        .strip_suffix(b"\r\n")
        .or_else(|| line.strip_suffix(b"\n"))?;
    let line = line.strip_suffix(b"}")?;
    let line = line.strip_suffix(b"+").unwrap_or(line);
    let digits = line
        .iter()
        .rev()
        .take(20)
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    let (head, digits) = line.split_at(line.len() - digits);
    if !head.ends_with(b"{") {
        return None;
    }
    // Where words for people stand, it means nothing.
    let mut words = head.split(|byte| *byte == b' ');
    if words.next() != Some(b"*") {
        return None;
    }
    let second = words.next().unwrap_or_default().to_ascii_uppercase();
    if matches!(
        second.as_slice(),
        b"OK" | b"NO" | b"BAD" | b"BYE" | b"PREAUTH"
    ) {
        return None;
    }
    // One that is too long for a number is too large in any case.
    Some(
        std::str::from_utf8(digits)
            .ok()?
            .parse()
            .unwrap_or(usize::MAX),
    )
}

/// A whole line, with the literals in it and what ends it.
pub(super) struct Line(Vec<u8>);

/// A value in a line.
#[derive(Debug)]
pub(super) enum Item {
    Nil,
    Word(Vec<u8>),
    Text(Vec<u8>),
    List(Vec<Item>),
}

impl Item {
    pub(super) fn text(&self) -> String {
        match self {
            Self::Nil | Self::List(_) => String::new(),
            Self::Word(bytes) | Self::Text(bytes) => String::from_utf8_lossy(bytes).into_owned(),
        }
    }
}

impl Line {
    /// Everything from a place on, without what ends the line.
    pub(super) fn after(&self, at: usize) -> &[u8] {
        self.0.get(at..).unwrap_or_default().trim_ascii_end()
    }

    /// The word at a place, and where the next begins.
    pub(super) fn word_at(&self, at: usize) -> (&[u8], usize) {
        let rest = self.after(at);
        let end = rest
            .iter()
            .position(|byte| *byte == b' ')
            .unwrap_or(rest.len());
        (rest.get(..end).unwrap_or_default(), at + end + 1)
    }

    /// The values from a place on.
    pub(super) fn items(&self, at: usize) -> Result<Vec<Item>, Fault> {
        let mut rest = self.0.get(at..).unwrap_or_default();
        // Lists that are open, the outermost first.
        let mut open: Vec<Vec<Item>> = vec![Vec::new()];
        let mut count = 0;
        loop {
            let Some((first, tail)) = rest.split_first() else {
                break;
            };
            count += 1;
            if count > ITEMS * 2 {
                return Err(Fault::Unreadable);
            }
            let item = match first {
                b' ' | b'\r' | b'\n' => {
                    rest = tail;
                    continue;
                }
                b'(' => {
                    if open.len() > 20 {
                        return Err(Fault::Unreadable);
                    }
                    open.push(Vec::new());
                    rest = tail;
                    continue;
                }
                b')' => {
                    rest = tail;
                    if open.len() < 2 {
                        return Err(Fault::Unreadable);
                    }
                    Item::List(open.pop().unwrap_or_default())
                }
                b'"' => {
                    let mut text = Vec::new();
                    rest = tail;
                    loop {
                        let (byte, tail) = rest.split_first().ok_or(Fault::Unreadable)?;
                        rest = tail;
                        match byte {
                            b'"' => break,
                            b'\\' => {
                                let (byte, tail) = rest.split_first().ok_or(Fault::Unreadable)?;
                                rest = tail;
                                text.push(*byte);
                            }
                            byte => text.push(*byte),
                        }
                    }
                    Item::Text(text)
                }
                b'{' | b'~' => {
                    let end = rest
                        .iter()
                        .position(|byte| *byte == b'\n')
                        .ok_or(Fault::Unreadable)?;
                    let head = rest.get(..end).unwrap_or_default();
                    let digits: Vec<u8> = head.iter().copied().filter(u8::is_ascii_digit).collect();
                    let length: usize = std::str::from_utf8(&digits)
                        .ok()
                        .and_then(|one| one.parse().ok())
                        .ok_or(Fault::Unreadable)?;
                    let tail = rest.get(end + 1..).unwrap_or_default();
                    let (text, tail) = tail.split_at_checked(length).ok_or(Fault::Unreadable)?;
                    rest = tail;
                    Item::Text(text.to_vec())
                }
                _ => {
                    // In `BODY[HEADER.FIELDS (TO)]` anything stands between the brackets.
                    let mut inside = false;
                    let end = rest.iter().position(|byte| {
                        match byte {
                            b'[' => inside = true,
                            b']' => inside = false,
                            _ => {}
                        }
                        !inside && matches!(byte, b' ' | b'(' | b')' | b'"' | b'\r' | b'\n')
                    });
                    let (word, tail) = rest.split_at(end.unwrap_or(rest.len()));
                    rest = tail;
                    if word.eq_ignore_ascii_case(b"NIL") {
                        Item::Nil
                    } else {
                        Item::Word(word.to_vec())
                    }
                }
            };
            if let Some(list) = open.last_mut() {
                list.push(item);
            }
        }
        if open.len() > 1 {
            return Err(Fault::Unreadable);
        }
        Ok(open.pop().unwrap_or_default())
    }
}
