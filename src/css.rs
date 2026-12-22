//! Styles as they are written: comments, escapes, texts, and what they load.

use std::borrow::Cow;

/// A style without comments and with its escapes read, and what it would load.
///
/// It is read once from its beginning to its end: what is open at the end is closed there, as browsers do.
pub(crate) fn scan<'a>(css: &'a str, loads: &mut dyn FnMut(&str)) -> Cow<'a, str> {
    let special = |byte: u8| matches!(byte, b'\\' | b'/' | b'(' | b'"' | b'\'');
    if !css.bytes().any(special) {
        return Cow::Borrowed(css);
    }
    let mut out = String::with_capacity(css.len());
    // Brackets open since `image-set(`, whose texts are addresses.
    let mut set = 0_usize;
    let mut letters = css.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '/' if letters.as_str().starts_with('*') => {
                let rest = letters.as_str().get(1..).unwrap_or_default();
                let end = rest.find("*/").map_or(rest.len(), |at| at + 2);
                letters = rest.get(end..).unwrap_or_default().chars();
            }
            // A `{` written so is a letter of a name.
            '\\' => out.extend(escaped(&mut letters).map(|letter| {
                let plain = letter.is_alphanumeric() || matches!(letter, '-' | '_');
                if plain { letter } else { '\u{FFFD}' }
            })),
            '"' | '\'' => {
                let text = until(&mut letters, letter);
                if set > 0 || ends(&out, "@import") {
                    loads(text.trim());
                }
                // What stands in it is no style.
                out.push_str("\"\"");
            }
            '(' if ends(&out, "url") => {
                let inside = letters.as_str().trim_start();
                letters = inside.chars();
                let address = match inside.chars().next() {
                    Some(mark @ ('"' | '\'')) => {
                        letters.next();
                        let address = until(&mut letters, mark);
                        until(&mut letters, ')');
                        address
                    }
                    _ => until(&mut letters, ')'),
                };
                if !address.trim().is_empty() {
                    loads(address.trim());
                }
                out.push_str("()");
            }
            '(' => {
                set = if set > 0 || ends(&out, "image-set") {
                    set + 1
                } else {
                    0
                };
                out.push('(');
            }
            ')' => {
                set = set.saturating_sub(1);
                out.push(')');
            }
            _ => out.push(letter),
        }
    }
    Cow::Owned(out)
}

/// Whether what was read ends with this word, whatever space is behind it.
fn ends(out: &str, word: &str) -> bool {
    let bytes = out.trim_end().as_bytes();
    let from = bytes.len().checked_sub(word.len());
    from.and_then(|from| bytes.get(from..))
        .is_some_and(|end| end.eq_ignore_ascii_case(word.as_bytes()))
}

/// What stands before `mark`, and goes behind it. All that is left if it does not come.
fn until(letters: &mut std::str::Chars<'_>, mark: char) -> String {
    let mut text = String::new();
    while let Some(letter) = letters.next() {
        match letter {
            _ if letter == mark => break,
            '\\' => text.extend(escaped(letters)),
            _ => text.push(letter),
        }
    }
    text
}

/// The letter that is written behind a `\`: by its number, or as itself.
fn escaped(letters: &mut std::str::Chars<'_>) -> Option<char> {
    let rest = letters.as_str();
    let digits = rest
        .bytes()
        .take(6)
        .take_while(u8::is_ascii_hexdigit)
        .count();
    if digits == 0 {
        // The end of a line behind it means nothing.
        return letters.next().filter(|letter| *letter != '\n');
    }
    let (number, tail) = rest.split_at_checked(digits)?;
    // One space ends the number.
    let tail = tail.strip_prefix([' ', '\n', '\t']).unwrap_or(tail);
    *letters = tail.chars();
    u32::from_str_radix(number, 16)
        .ok()
        .and_then(char::from_u32)
}
