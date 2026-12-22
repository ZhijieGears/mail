//! Names of attachments that do no harm.

/// The longest name that all file systems take, in bytes.
const LONGEST: usize = 200;

/// A name for a file from the name a message gives: only what stands behind the last `/` or `\`, without control
/// letters, letters that turn the direction of writing, and those Windows does not allow.
pub(crate) fn safe(written: &str) -> String {
    let last = written.rsplit(['/', '\\']).next().unwrap_or_default();
    let mut name = String::with_capacity(last.len());
    for letter in last.chars() {
        match letter {
            ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\u{FFFD}' => name.push('_'),
            _ if letter.is_control() || unseen(letter) => {}
            // Many blanks push the true ending out of sight: `a.pdf      .exe`.
            _ if letter.is_whitespace() => {
                if !name.ends_with(' ') {
                    name.push(' ');
                }
            }
            _ => name.push(letter),
        }
    }
    // Neither hidden (`.name`) nor changed by Windows, which cuts points and spaces at the end.
    let name = name.trim_matches(|c: char| c == '.' || c.is_whitespace());
    let mut name = shorten(name);
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    if reserved(stem) {
        name.insert(0, '_');
    }
    name
}

/// Letters that are not seen or that change how others are shown: `exe.fdp` for `pdf.exe`.
fn unseen(letter: char) -> bool {
    matches!(letter, '\u{AD}' | '\u{61C}' | '\u{180E}' | '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}'
        | '\u{2060}'..='\u{206F}' | '\u{FEFF}' | '\u{FFF9}'..='\u{FFFB}' | '\u{E0000}'..='\u{E007F}')
}

fn reserved(stem: &str) -> bool {
    let stem = stem.to_ascii_uppercase();
    match stem.as_str() {
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" => true,
        _ => {
            let number = stem
                .strip_prefix("COM")
                .or_else(|| stem.strip_prefix("LPT"));
            number.is_some_and(|number| {
                matches!(
                    number,
                    "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
        }
    }
}

/// Cuts the middle, so that the ending stays.
fn shorten(name: &str) -> String {
    if name.len() <= LONGEST {
        return name.to_owned();
    }
    let ending = name
        .rfind('.')
        .and_then(|at| name.get(at..))
        .filter(|ending| ending.len() <= 20)
        .unwrap_or_default();
    let mut room = LONGEST - ending.len();
    while !name.is_char_boundary(room) {
        room -= 1;
    }
    let head = name.get(..room).unwrap_or_default().trim_end();
    format!("{head}{ending}")
}
