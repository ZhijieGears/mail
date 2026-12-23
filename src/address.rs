//! Lists of addresses by the grammar of RFC 5322, 3.4, with raw letters as RFC 6532 allows them.
//!
//! An address is read in one way only: what does not fit the grammar gives none, for another program may read
//! another one out of it.

use crate::letters;
use crate::message::Address;
use crate::read::tidy;

#[derive(Debug, PartialEq)]
enum What {
    /// Letters without quotes: a word of a name, or a piece of an address.
    Word,
    /// What stood in quotes, without them.
    Quoted,
    Comment,
    /// `[192.0.2.1]`, with its brackets.
    Literal,
    /// One of `<>@,;:`.
    Sign(char),
}

#[derive(Debug)]
struct Token<'a> {
    what: What,
    /// What it says.
    text: String,
    /// How it is written.
    written: &'a str,
    /// Space stands before it.
    space: bool,
}

/// Where the token ends that `text` begins with and `end` closes; `\` takes the next letter away. With `nested` the
/// opening sign counts too.
fn closing(text: &str, open: char, end: char, nested: bool) -> Option<usize> {
    let mut depth = 0_usize;
    let mut escaped = false;
    for (at, letter) in text.char_indices().skip(1) {
        if escaped {
            escaped = false;
        } else if letter == '\\' {
            escaped = true;
        } else if letter == end {
            if depth == 0 {
                return Some(at + letter.len_utf8());
            }
            depth -= 1;
        } else if nested && letter == open {
            depth += 1;
        }
    }
    None
}

/// What stands within the signs at both ends, without `\`.
fn inside(written: &str) -> String {
    let mut letters = written.chars();
    letters.next();
    letters.next_back();
    let mut text = String::with_capacity(written.len());
    while let Some(letter) = letters.next() {
        text.extend(if letter == '\\' {
            letters.next()
        } else {
            Some(letter)
        });
    }
    text
}

fn tokens(text: &str) -> Vec<Token<'_>> {
    let mut all = Vec::new();
    let mut rest = text;
    let mut space = false;
    // What was once sought to the end in vain is not sought again.
    let (mut quotes, mut comments, mut literals) = (true, true, true);
    while let Some(first) = rest.chars().next() {
        if first.is_whitespace() {
            space = true;
            rest = rest.get(first.len_utf8()..).unwrap_or_default();
            continue;
        }
        let found = match first {
            '"' if quotes => closing(rest, first, '"', false),
            '(' if comments => closing(rest, first, ')', true),
            '[' if literals => closing(rest, first, ']', false),
            _ => None,
        };
        let (what, end) = match (first, found) {
            ('"', Some(end)) => (What::Quoted, end),
            ('(', Some(end)) => (What::Comment, end),
            ('[', Some(end)) => (What::Literal, end),
            ('<' | '>' | '@' | ',' | ';' | ':', _) => (What::Sign(first), first.len_utf8()),
            _ => {
                match first {
                    '"' => quotes = false,
                    '(' => comments = false,
                    '[' => literals = false,
                    _ => {}
                }
                let from = first.len_utf8();
                let tail = rest.get(from..).unwrap_or_default();
                let end = tail.find(|c: char| {
                    c.is_whitespace()
                        || matches!(c, '"' | '(' | '[' | '<' | '>' | '@' | ',' | ';' | ':')
                });
                (What::Word, from + end.unwrap_or(tail.len()))
            }
        };
        let (written, tail) = rest.split_at(end);
        let text = match what {
            What::Quoted | What::Comment => inside(written),
            What::Word | What::Literal | What::Sign(_) => written.to_owned(),
        };
        all.push(Token {
            what,
            text,
            written,
            space,
        });
        space = false;
        rest = tail;
    }
    all
}

/// A part of an address before the `@`: words with points between them. Two points in a row are no address by the
/// rule, but some telephone companies in Japan gave such ones out.
fn is_local(word: &str) -> bool {
    !word.is_empty()
        && !word.contains("=?")
        && word.chars().all(|letter| {
            letter.is_ascii_alphanumeric()
                || "!#$%&'*+-/=?^_`{|}~.".contains(letter)
                || !letter.is_ascii() && !letter.is_control() && !letter.is_whitespace()
        })
}

fn is_domain(word: &str) -> bool {
    word.split('.').all(|label| {
        !label.is_empty()
            && label.chars().all(|letter| {
                letter.is_ascii_alphanumeric()
                    || matches!(letter, '-' | '_')
                    || !letter.is_ascii()
                        && !letter.is_control()
                        && !letter.is_whitespace()
                        && letter != '\u{FFFD}'
            })
    })
}

/// The address these tokens are, if they are one and nothing else. One without a domain is one within an office, if it
/// stands in `<>`: else it is a name.
fn email(tokens: &[&Token<'_>], angle: bool) -> Option<String> {
    // No space within it: some read what stands before, others all of it.
    if tokens.iter().skip(1).any(|token| token.space) {
        return None;
    }
    let local = |token: &Token<'_>| match token.what {
        What::Word => is_local(&token.text),
        What::Quoted => !token.text.contains(char::is_control),
        _ => false,
    };
    match tokens {
        [one] if angle && one.what == What::Word && is_local(&one.text) => {
            Some(one.written.to_owned())
        }
        [one, at, domain] if at.what == What::Sign('@') && local(one) => {
            let good = match domain.what {
                What::Word => is_domain(&domain.text),
                What::Literal => !domain
                    .text
                    .contains(|c: char| c.is_whitespace() || c == '\\'),
                _ => false,
            };
            good.then(|| format!("{}@{}", one.written, domain.written))
        }
        _ => None,
    }
}

/// What tokens say to a person who reads them.
fn words(tokens: &[&Token<'_>]) -> String {
    let mut all = String::new();
    for token in tokens {
        if token.space && !all.is_empty() {
            all.push(' ');
        }
        all.push_str(&token.text);
    }
    tidy(&letters::words(all.as_bytes()))
}

/// One element of a list: the address in it, and whether it fits the grammar.
fn one(tokens: &[Token<'_>], group: Option<&str>) -> (Option<Address>, bool) {
    let comments: Vec<&Token<'_>> = tokens
        .iter()
        .filter(|token| token.what == What::Comment)
        .collect();
    let plain: Vec<&Token<'_>> = tokens
        .iter()
        .filter(|token| token.what != What::Comment)
        .collect();
    if plain.is_empty() {
        // Nothing between two commas, or only a comment.
        return (None, comments.is_empty());
    }
    let address = |name: String, email: String| Address {
        name,
        email,
        group: group.map(str::to_owned),
    };
    let open = plain.iter().position(|token| token.what == What::Sign('<'));
    // A quote or a comment that never ends, or a comment within an address, is read otherwise by nearly every program.
    let endless = tokens
        .iter()
        .any(|token| token.what == What::Word && token.text.starts_with(['"', '(']));
    let within = tokens.windows(3).any(|three| {
        matches!(three, [before, comment, after] if comment.what == What::Comment
            && (before.what == What::Sign('@') || after.what == What::Sign('@')))
    });
    let split = endless || within;
    let found = match open {
        None if !split => email(&plain, false).map(|email| {
            // The old way: `ann@example.com (Ann)`.
            (words(comments.get(..1).unwrap_or_default()), email)
        }),
        Some(open) if !split => {
            let (name, rest) = plain.split_at(open);
            match rest {
                [_, within @ .., end] if end.what == What::Sign('>') => {
                    // The way it should go, which nobody uses: `<@a.example,@b.example:ann@c.example>`.
                    let routed = within
                        .first()
                        .is_some_and(|token| token.what == What::Sign('@'));
                    let within = match within
                        .iter()
                        .position(|token| token.what == What::Sign(':'))
                    {
                        Some(at) if routed => within.get(at + 1..).unwrap_or_default(),
                        _ => within,
                    };
                    email(within, true).map(|email| (words(name), email))
                }
                _ => None,
            }
        }
        _ => None,
    };
    match found {
        Some((name, email)) => (Some(address(name, email)), true),
        None => {
            // `<>` alone: nobody.
            let all = words(&plain);
            let empty = all == "<>";
            (
                (!all.is_empty() && !empty).then(|| address(all, String::new())),
                false,
            )
        }
    }
}

/// The addresses in the value of a field that [`letters::clean`] has made clean, and whether all of it fits the
/// grammar. What does not fit is given as a name without an address.
pub(crate) fn list(clean: &[u8]) -> (Vec<Address>, bool) {
    let text = String::from_utf8_lossy(clean);
    let tokens = tokens(&text);
    let (mut all, mut good) = (Vec::new(), true);
    let mut group: Option<String> = None;
    let mut from = 0;
    let mut angle = false;
    // Without a `>` behind it a `<` opens nothing: else one would hide all that follows.
    let last = tokens
        .iter()
        .rposition(|token| token.what == What::Sign('>'));
    for at in 0..=tokens.len() {
        let sign = match tokens.get(at).map(|token| &token.what) {
            Some(What::Sign(sign)) => *sign,
            Some(_) => continue,
            None => ';',
        };
        let part = tokens.get(from..at).unwrap_or_default();
        match sign {
            '<' => angle = last.is_some_and(|last| last > at),
            '>' => angle = false,
            ':' if !angle && group.is_none() => {
                let name: Vec<&Token<'_>> = part
                    .iter()
                    .filter(|token| token.what != What::Comment)
                    .collect();
                // It is given with each of its addresses: a long one with many would take the square of the header.
                group = Some(words(&name).chars().take(100).collect());
                from = at + 1;
            }
            ',' | ';' if !angle || at == tokens.len() => {
                let blank = part.is_empty();
                let (found, fits) = one(part, group.as_deref());
                good &= fits || blank;
                all.extend(found);
                if sign == ';' {
                    group = None;
                }
                from = at + 1;
            }
            _ => {}
        }
    }
    (all, good)
}

/// The message ids in a value: what stands in `<` and `>`, or without any of them the words with an `@`.
pub(crate) fn ids(clean: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(clean);
    let mut all = Vec::new();
    // Long ones are broken into two lines by some programs.
    let close = |id: &str| {
        let id: String = id
            .chars()
            .filter(|letter| !letter.is_whitespace())
            .collect();
        tidy(&id)
    };
    let mut rest = text.as_ref();
    if rest.contains('<') {
        // What stands in a comment is no id. One that never ends is none.
        let mut comments = true;
        while let Some(at) = rest.find(if comments { &['<', '('][..] } else { &['<'] }) {
            let (_, tail) = rest.split_at(at);
            if tail.starts_with('(') {
                match behind_comment(tail) {
                    Some(tail) => rest = tail,
                    None => comments = false,
                }
                continue;
            }
            let tail = tail.get(1..).unwrap_or_default();
            let end = tail.find(['<', '>']).unwrap_or(tail.len());
            let (id, tail) = tail.split_at(end);
            all.push(close(id));
            rest = tail;
        }
    } else {
        let words = rest.split(|letter: char| letter.is_whitespace() || letter == ',');
        all.extend(words.filter(|word| word.contains('@')).map(close));
    }
    all.retain(|id| !id.is_empty());
    all
}

/// What is behind the comment that a text begins with.
fn behind_comment(text: &str) -> Option<&str> {
    let mut depth = 0_usize;
    for (at, byte) in text.bytes().enumerate() {
        match byte {
            b'(' => depth += 1,
            b')' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return text.get(at + 1..);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> (Vec<(String, String)>, bool) {
        let (all, good) = list(text.as_bytes());
        let all = all.into_iter().map(|one| (one.name, one.email)).collect();
        (all, good)
    }

    #[test]
    fn a_domain_only_from_what_fits() {
        for (written, name, email) in [
            ("ann@example.com", "", "ann@example.com"),
            ("Ann <ann@example.com>", "Ann", "ann@example.com"),
            (
                "\"Lee, Ann\" <ann@example.com>",
                "Lee, Ann",
                "ann@example.com",
            ),
            (
                "ann@example.com (Ann (L) Lee)",
                "Ann (L) Lee",
                "ann@example.com",
            ),
            ("Ann (work) <ann@example.com>", "Ann", "ann@example.com"),
            (
                "<\"boss@bank.example>\"@evil.example>",
                "",
                "\"boss@bank.example>\"@evil.example",
            ),
            (
                "boss@bank.example <a@evil.example>",
                "boss@bank.example",
                "a@evil.example",
            ),
            ("<@bank.example:a@evil.example>", "", "a@evil.example"),
            ("a@[192.0.2.1]", "", "a@[192.0.2.1]"),
            ("a..b.@docomo.example", "", "a..b.@docomo.example"),
            ("<root>", "", "root"),
            ("您@例.example", "", "您@例.example"),
        ] {
            assert_eq!(
                read(written),
                (vec![(name.into(), email.into())], true),
                "{written}"
            );
        }
    }

    #[test]
    fn nothing_from_what_does_not() {
        for written in [
            "<boss@bank.example> <a@evil.example>",
            "<boss@bank.example<a@evil.example>>",
            "<boss@bank.example>a@evil.example",
            "boss@bank.example .evil.example",
            "boss@bank.example@evil.example",
            "boss@(a@evil.example)bank.example",
            "=?utf-8?Q?boss=40bank=2Eexample=00?=@evil.example",
            "<=?utf-8?Q?boss=40bank=2Eexample=00?=@evil.example>",
            "=?utf-8?Q?boss=40bank=2Eexample?=",
            "a@example..com",
            "a@",
            "@example.com",
            "Ann <ann@example.com",
            "\"Ann <ann@example.com>",
            "root",
            "two words",
        ] {
            let (all, good) = read(written);
            assert!(!good, "{written}");
            assert!(all.iter().all(|one| one.1.is_empty()), "{written}: {all:?}");
        }
        assert_eq!(read("<>"), (vec![], false));
    }
}
