//! What is new in a message, apart from what it quotes and from the signature.

use crate::html::{Marked, Page, What};
use crate::message::{Address, Message};
use crate::words::{
    BEGINS, CLOSING, DEVICE, DEVICE_END, LABELS, LEADS, Label, NOTICE, PARTED, WROTE,
};

/// The text of a message in pieces. All pieces together are the text again, letter by letter.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Answer {
    /// The pieces in their order. None is empty.
    pub pieces: Vec<Piece>,
    /// How sure the whole is.
    pub sure: Sure,
}

/// A piece of the text of a message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    /// What it is.
    pub is: Is,
    /// By what it was told.
    pub by: By,
    /// What it says.
    pub text: String,
}

/// What a piece of text is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Is {
    /// Written for this message.
    New,
    /// An older message, with the lines above it that say whose it is.
    Quoted,
    /// The signature: the greeting at the end, name, telephone, "Sent from my …", a notice of the firm's lawyers.
    Signature,
}

/// By what a piece was told from the others. [`By::code`] is what programs go by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum By {
    /// Nothing says that it is anything but new.
    Rest,
    /// The mail program marked it in the HTML.
    Html,
    /// `>` at the beginning of each line.
    Marks,
    /// A line such as "On 5 March 2026 Ann wrote:".
    Wrote,
    /// A line such as "-----Original Message-----".
    Line,
    /// A header copied into the text: From, Sent, To, Subject.
    Header,
    /// The line `-- ` that begins a signature.
    Dashes,
    /// "Sent from my …".
    Device,
    /// "Best regards" and a few short lines.
    Closing,
    /// "This e-mail is confidential …": the words of a firm's lawyers.
    Notice,
}

impl By {
    /// What it is called: never changes once published.
    pub fn code(self) -> &'static str {
        match self {
            Self::Rest => "rest",
            Self::Html => "html",
            Self::Marks => "marks",
            Self::Wrote => "wrote",
            Self::Line => "line",
            Self::Header => "header",
            Self::Dashes => "dashes",
            Self::Device => "device",
            Self::Closing => "closing",
            Self::Notice => "notice",
        }
    }
}

/// How sure something is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Sure {
    /// A guess: it answers another message, but nothing shows where that begins, if it is there.
    #[default]
    Low,
    /// Told by the look of the text only.
    Medium,
    /// Told by marks that programs make.
    High,
}

impl Answer {
    fn of(&self, is: Is) -> String {
        let pieces = self.pieces.iter().filter(|piece| piece.is == is);
        let mut out = String::new();
        for piece in pieces {
            let text = piece.text.trim_matches('\n');
            if text.trim().is_empty() {
                continue;
            }
            if !out.is_empty() {
                out.push_str("\n\n");
            }
            out.push_str(text.trim_end());
        }
        out
    }

    /// What is new. Several pieces, as where somebody answers between the lines, are parted by an empty line.
    pub fn new_text(&self) -> String {
        self.of(Is::New)
    }

    /// What is quoted.
    pub fn quoted(&self) -> String {
        self.of(Is::Quoted)
    }

    /// The signature.
    pub fn signature(&self) -> String {
        self.of(Is::Signature)
    }
}

impl Message {
    /// Parts what is new from what is quoted and from the signature. Nothing is thrown away, and it may be wrong:
    /// always let people see the whole text too.
    pub fn answer(&self) -> Answer {
        let page = self.page().filter(|page| !page.marked.is_empty());
        let answers = !self.in_reply_to.is_empty() || !self.references.is_empty() || {
            let topic = self.topic();
            topic.answer || topic.forward
        };
        let mut found = split(&self.text, page.as_ref(), answers);
        // Somebody who answers says something: if nothing is new, it was probably not found.
        if !self.topic().forward
            && found.quoted().len() + found.signature().len() > 0
            && found.new_text().is_empty()
        {
            found.sure = Sure::Low;
        }
        found
    }
}

/// An older message, as far as a message that quotes or forwards it says whose it was.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Older {
    /// Who wrote it. The name or the address may be empty; anybody can write anything here.
    pub from: Address,
    /// When, in the words of the mail program: every program writes it in its own way. Empty if it stands in a line with
    /// the name.
    pub sent: String,
    /// To whom, as it is written.
    pub to: String,
    /// Its subject.
    pub subject: String,
    /// All of what stands above it: the header, or the line "On … Ann wrote:".
    pub above: String,
}

impl Message {
    /// Whose messages this one quotes or forwards, from top to bottom. When a colleague forwards what a customer wrote,
    /// the customer is found here, and not in `from`. A message that was forwarded as an attachment is in
    /// [`Attachment::message`](crate::Attachment::message).
    pub fn older(&self) -> Vec<Older> {
        let mut lines = Vec::new();
        for line in self.text.lines() {
            let text = line.trim_start_matches(['>', ' ', '\t', '|']).trim_end();
            lines.push(Line {
                from: 0,
                to: 0,
                text,
            });
        }
        let mut found: Vec<Older> = Vec::new();
        let mut at = 0;
        while at < lines.len() && found.len() < 100 {
            if header(&lines, at) {
                let (one, count) = copied(&lines, at);
                found.push(one);
                at += count;
            } else if let Some(count) = wrote(&lines, at) {
                let above: Vec<&str> = lines
                    .iter()
                    .skip(at)
                    .take(count)
                    .map(|line| line.text)
                    .collect();
                let above = above.join(" ");
                found.push(Older {
                    from: Address {
                        email: address_in(&above).unwrap_or_default().to_owned(),
                        ..Address::default()
                    },
                    above,
                    ..Older::default()
                });
                at += count;
            } else {
                at += 1;
            }
        }
        found
    }
}

/// The first word that is an address.
fn address_in(text: &str) -> Option<&str> {
    let words = text.split(|c: char| {
        c.is_whitespace()
            || matches!(
                c,
                '<' | '>' | '(' | ')' | '[' | ']' | '"' | ',' | ';' | ':' | '：' | '，' | '；'
            )
    });
    let mut all = words.filter(|word| {
        let two = word.split_once('@');
        two.is_some_and(|(user, domain)| {
            !user.is_empty() && domain.contains('.') && !domain.contains('@')
        })
    });
    all.next()
}

/// Reads a header that is copied into the text. How many lines it is.
fn copied(lines: &[Line<'_>], at: usize) -> (Older, usize) {
    let mut one = Older::default();
    let mut seen: Vec<Label> = Vec::new();
    let mut count = 0;
    let mut empty = 0;
    for line in lines.iter().skip(at).take(40) {
        if line.text.is_empty() {
            // Between its lines may stand one empty line each, where HTML was made to text.
            empty += 1;
            if empty > 1 {
                break;
            }
            continue;
        }
        let value = match label(line.text) {
            Some(label) if !seen.contains(&label) => {
                seen.push(label);
                let value = line
                    .text
                    .split_once([':', '：', '|'])
                    .map_or("", |two| two.1);
                value.trim_matches(|c: char| c.is_whitespace() || c == '*')
            }
            // A name again belongs to the letter below, or to the next header.
            Some(_) => break,
            // A long list goes on in the next line, but nothing behind an empty one.
            None if empty == 0 => line.text,
            None => break,
        };
        count += 1 + empty;
        empty = 0;
        let into = match seen.last() {
            Some(Label::From) => {
                if one.from == Address::default() {
                    one.from = person(value);
                } else if one.from.email.is_empty() {
                    one.from.email = address_in(value).unwrap_or_default().to_owned();
                }
                None
            }
            Some(Label::Sent) => Some(&mut one.sent),
            Some(Label::To) => Some(&mut one.to),
            Some(Label::Subject) => Some(&mut one.subject),
            Some(Label::Copy) | None => None,
        };
        if let Some(into) = into {
            if !into.is_empty() {
                into.push(' ');
            }
            into.push_str(value);
        }
    }
    let above: Vec<&str> = lines
        .iter()
        .skip(at)
        .take(count)
        .map(|line| line.text)
        .collect();
    one.above = above.join("\n");
    (one, count.max(1))
}

/// `Ann Lee <ann@example.com>`, `Ann Lee [mailto:ann@example.com]`, or only one of both.
fn person(text: &str) -> Address {
    let email = address_in(text).unwrap_or_default();
    let head = text.find(['<', '[', '(']).unwrap_or(text.len());
    let name = text.get(..head).unwrap_or_default();
    let name =
        name.trim_matches(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ';' | ',' | '*'));
    Address {
        name: if name == email {
            String::new()
        } else {
            name.to_owned()
        },
        email: email.to_owned(),
        group: None,
    }
}

/// A line of a text.
#[derive(Clone, Copy, Debug)]
struct Line<'t> {
    from: usize,
    to: usize,
    /// Without space around it.
    text: &'t str,
}

fn split(text: &str, page: Option<&Page>, answers: bool) -> Answer {
    let mut lines = Vec::new();
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        lines.push(Line {
            from: at,
            to: at + line.len(),
            text: line.trim(),
        });
        at += line.len();
    }
    let mut kinds = vec![(Is::New, By::Rest); lines.len()];
    let mut sure = Sure::High;
    let by_html = page.is_some_and(|page| html_marks(text, &lines, page, &mut kinds));
    let quoted = quotes(&lines, &mut kinds, &mut sure, by_html) || by_html;
    if !quoted && answers {
        sure = Sure::Low;
    }
    signatures(&lines, &mut kinds, &mut sure);
    // Lines with nothing in them belong to what is before them.
    let mut before = None;
    for (line, kind) in lines.iter().zip(&mut kinds) {
        match before {
            Some(before) if line.text.is_empty() => *kind = before,
            _ => before = Some(*kind),
        }
    }
    let mut pieces: Vec<Piece> = Vec::new();
    for (line, (is, by)) in lines.iter().zip(kinds) {
        let words = text.get(line.from..line.to).unwrap_or_default();
        match pieces.last_mut() {
            Some(last) if last.is == is => last.text.push_str(words),
            _ => pieces.push(Piece {
                is,
                by,
                text: words.to_owned(),
            }),
        }
    }
    Answer { pieces, sure }
}

/// Only letters and digits, to find a place of one text in another that was made from the same.
fn bare(text: &str) -> impl DoubleEndedIterator<Item = (usize, char)> {
    text.char_indices()
        .filter(|(_, letter)| letter.is_alphanumeric())
}

/// Takes over the marks of the HTML. Whether some piece of the text is quoted by them.
fn html_marks(text: &str, lines: &[Line<'_>], page: &Page, kinds: &mut [(Is, By)]) -> bool {
    let same = page.text == text;
    let mut found = false;
    for mark in page.marked.iter().take(20) {
        let place = if same {
            Some((mark.from, mark.to))
        } else {
            place(text, page, mark)
        };
        let Some((from, to)) = place else { continue };
        let is = match mark.what {
            What::Quote => Is::Quoted,
            What::Signature => Is::Signature,
        };
        let first = lines.partition_point(|line| line.to <= from);
        for (line, kind) in lines.iter().zip(kinds.iter_mut()).skip(first) {
            if line.from >= to {
                break;
            }
            // A line that begins before the mark is still new, unless there is nothing in it.
            let begins = line.from >= from
                || text
                    .get(line.from..from)
                    .is_some_and(|head| head.trim().is_empty());
            if begins && kind.0 == Is::New {
                *kind = (is, By::Html);
                found |= is == Is::Quoted && !line.text.is_empty();
            }
        }
    }
    found
}

/// Where a marked piece of the page stands in the plain text: only for one that runs to the end, or nearly, if what
/// is before it is the same in both.
fn place(text: &str, page: &Page, mark: &Marked) -> Option<(usize, usize)> {
    let before = page.text.get(..mark.from)?;
    let after = page.text.get(mark.to..)?;
    if mark.what == What::Signature {
        // It is short: all of it must be there.
        let inside = page.text.get(mark.from..mark.to)?;
        let from = walk(text, before)?;
        let length = walk(text.get(from..)?, inside)?;
        return (length > 0).then_some((from, from + length));
    }
    let from = walk(text, before)?;
    let mut rest = bare(text).rev();
    let mut to = text.len();
    for (_, letter) in bare(after).rev() {
        let (at, same) = rest.next()?;
        if same != letter {
            return None;
        }
        to = at;
    }
    (from < to).then_some((from, to))
}

/// How far `text` says the same as `head`: the end of the line where it ends.
fn walk(text: &str, head: &str) -> Option<usize> {
    let mut rest = bare(text);
    let mut end = 0;
    for (_, letter) in bare(head) {
        let (at, same) = rest.next()?;
        if same != letter {
            return None;
        }
        end = at + letter.len_utf8();
    }
    // Points and signs behind the last letter belong to it, up to the next letter or the end of the line.
    let tail = text.get(end..)?;
    let stop = tail
        .find(|c: char| c == '\n' || c.is_alphanumeric())
        .unwrap_or(tail.len());
    let stop = tail.get(..stop).unwrap_or_default().trim_end().len();
    Some(if end == 0 { 0 } else { end + stop })
}

/// Marks what the look of the text says is quoted. Whether there is some.
fn quotes(lines: &[Line<'_>], kinds: &mut [(Is, By)], sure: &mut Sure, by_html: bool) -> bool {
    let mut found = false;
    let mut to_end: Option<By> = None;
    let mut at = 0;
    while let Some(line) = lines.get(at) {
        let here = at;
        at += 1;
        if let Some(by) = to_end {
            put(kinds, here, by);
            continue;
        }
        if line.text.is_empty()
            || by_html && kinds.get(here).is_some_and(|kind| kind.0 == Is::Quoted)
        {
            continue;
        }
        if line.text.starts_with('>') {
            put(kinds, here, By::Marks);
            found = true;
            continue;
        }
        // Signs of the text add nothing where the HTML has said where the quote is.
        if by_html {
            continue;
        }
        let (by, count) = if let Some(count) = parted(lines, here) {
            (By::Line, count)
        } else if header(lines, here) {
            (By::Header, 1)
        } else if let Some(count) = wrote(lines, here) {
            (By::Wrote, count)
        } else {
            continue;
        };
        found = true;
        for one in here..here + count {
            put(kinds, one, by);
        }
        at = here + count;
        let next = lines.iter().skip(at).find(|line| !line.text.is_empty());
        if !next.is_some_and(|next| next.text.starts_with('>')) {
            // No line is marked: all that follows is the older message.
            to_end = Some(by);
            if by == By::Wrote {
                *sure = Sure::Medium;
            }
        }
    }
    if let Some(by) = to_end
        && by == By::Header
    {
        // The line that Outlook draws above.
        let first = kinds
            .iter()
            .position(|kind| kind.1 == By::Header)
            .unwrap_or(0);
        for back in (first.saturating_sub(2)..first).rev() {
            let drawn = lines.get(back).is_some_and(|line| {
                line.text.len() >= 5
                    && line
                        .text
                        .chars()
                        .all(|letter| matches!(letter, '_' | '-' | '='))
            });
            if drawn {
                for one in back..first {
                    put(kinds, one, By::Header);
                }
            }
        }
    }
    found
}

fn put(kinds: &mut [(Is, By)], at: usize, by: By) {
    if let Some(kind) = kinds.get_mut(at) {
        *kind = (Is::Quoted, by);
    }
}

/// Small letters without the stars and lines of text that was thick or slanted.
fn plain(line: &str) -> String {
    line.trim_matches(|c: char| c.is_whitespace() || matches!(c, '*' | '_' | '|'))
        .to_lowercase()
}

/// "-----Original Message-----", also broken into two lines. How many lines it is.
fn parted(lines: &[Line<'_>], at: usize) -> Option<usize> {
    let first = lines.get(at)?.text;
    if first.len() > 300 {
        return None;
    }
    if first.starts_with("--") {
        for count in 1..=2 {
            let whole: Vec<&str> = lines
                .get(at..at + count)?
                .iter()
                .map(|line| line.text)
                .collect();
            let whole = whole.join(" ");
            let inside = whole
                .trim_matches(|c: char| c == '-' || c.is_whitespace())
                .to_lowercase();
            // Android writes "---- Ann wrote ----".
            let wrote = || WROTE.iter().any(|verb| inside.ends_with(verb));
            if whole.ends_with("--")
                && (PARTED.iter().any(|words| inside.starts_with(words)) || wrote())
            {
                return Some(count);
            }
        }
        return None;
    }
    let line = plain(first);
    let line = line.trim_end_matches([':', '：', ' ', '\u{A0}']);
    BEGINS.contains(&line).then_some(1)
}

fn label(line: &str) -> Option<Label> {
    let line = line.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, '*' | '_' | '|'));
    let at = line.find([':', '：', '|'])?;
    let name = line.get(..at).filter(|name| name.len() <= 60)?;
    let name: String = name.chars().filter(|c| *c != '*').collect();
    let name = name.trim().to_lowercase();
    // "主 题" is written with space between.
    let close: String = name.chars().filter(|c| !c.is_whitespace()).collect();
    let found = LABELS.iter().find(|one| {
        one.1.contains(&name.as_str()) || !close.is_ascii() && one.1.contains(&close.as_str())
    });
    found.map(|one| one.0)
}

/// Whether a header is copied here: who, and when or about what, close to each other.
fn header(lines: &[Line<'_>], at: usize) -> bool {
    let Some(first) = lines.get(at).and_then(|line| label(line.text)) else {
        return false;
    };
    if !matches!(first, Label::From | Label::Sent | Label::Subject) {
        return false;
    }
    let mut seen = vec![first];
    let mut others = 0;
    let (mut address, mut digits) = (false, 0);
    let mut look = |text: &str| {
        address |= text.contains('@');
        digits += text.bytes().filter(u8::is_ascii_digit).take(30).count();
    };
    look(lines.get(at).map_or("", |line| line.text));
    for line in lines
        .iter()
        .skip(at + 1)
        .filter(|line| !line.text.is_empty())
        .take(8)
    {
        match label(line.text) {
            Some(label) if !seen.contains(&label) => seen.push(label),
            Some(_) => {}
            // A long list of names goes on in the next line.
            None => others += 1,
        }
        if others > 3 {
            break;
        }
        if others == 0 {
            look(line.text);
        }
    }
    let has = |label: Label| seen.contains(&label);
    // "From: Hamburg, To: Rotterdam, Date: 3 March" is no header but an order: a subject or an address must be there.
    let long =
        seen.len() >= 3 && has(Label::From) && (has(Label::Subject) || has(Label::Sent) && address);
    // Two lines are enough with an address, a day and a time.
    let short = has(Label::Sent) && (has(Label::From) || has(Label::To)) && address && digits >= 10;
    long || short
}

/// "On 5 March 2026 Ann wrote:", also over several lines, seen from the first. How many lines it is.
fn wrote(lines: &[Line<'_>], at: usize) -> Option<usize> {
    let first = lines.get(at)?.text;
    let leads = |text: &str| {
        let lower = plain(text);
        LEADS.iter().any(|lead| lower.starts_with(lead))
    };
    let most = if leads(first) || first.contains(|c: char| c.is_ascii_digit()) {
        4
    } else {
        1
    };
    let mut whole = String::new();
    for count in 1..=most {
        let line = lines.get(at + count - 1)?.text;
        if line.is_empty() || line.starts_with('>') || line.len() > 500 || whole.len() > 600 {
            return None;
        }
        // The line proper begins here and not above: what is above is new.
        if count > 1 && leads(line) && attributes(line) {
            return None;
        }
        if !whole.is_empty() {
            whole.push(' ');
        }
        whole.push_str(line);
        if line
            .trim_end_matches(['*', '_', ' '])
            .ends_with([':', '：'])
        {
            return attributes(&whole).then_some(count);
        }
        // "2026/3/3 Ann <ann@example.com>" without a colon, but with a quote below.
        if count == 1
            && line.ends_with('>')
            && line.contains('<')
            && line.contains('@')
            && line.bytes().filter(u8::is_ascii_digit).count() >= 6
        {
            let next = lines.iter().skip(at + 1).find(|line| !line.text.is_empty());
            if next.is_some_and(|next| next.text.starts_with('>')) {
                return Some(1);
            }
        }
    }
    None
}

/// Whether a line that ends with a colon says who wrote something, and when.
fn attributes(whole: &str) -> bool {
    let lower = plain(whole);
    if !lower.ends_with([':', '：']) {
        return false;
    }
    let digits = lower.chars().filter(char::is_ascii_digit).count();
    let address = lower.contains('@');
    let verb = WROTE.iter().any(|verb| lower.contains(verb));
    // Some programs write only the day, the name and the address.
    verb && (digits >= 3 || address) || address && lower.contains('<') && digits >= 6
}

/// Finds the signature at the end of each new piece that nothing new follows.
fn signatures(lines: &[Line<'_>], kinds: &mut [(Is, By)], sure: &mut Sure) {
    let mut end = kinds.len();
    while end > 0 {
        let is_new = |at: usize| kinds.get(at).is_some_and(|kind| kind.0 == Is::New);
        if !is_new(end - 1) {
            end -= 1;
            continue;
        }
        let mut from = end;
        while from > 0 && is_new(from - 1) {
            from -= 1;
        }
        // The words of the lawyers stand below the signature.
        let mut end_here = end;
        if let Some(at) = notice(lines.get(from..end).unwrap_or_default()) {
            for kind in kinds.iter_mut().take(end).skip(from + at) {
                *kind = (Is::Signature, By::Notice);
            }
            *sure = (*sure).min(Sure::Medium);
            end_here = from + at;
        }
        // Short lines of an answer between quotes are not searched for more than the clear sign.
        let last = !kinds.iter().skip(end).any(|kind| kind.0 == Is::New);
        if let Some((at, by)) = signature(lines.get(from..end_here).unwrap_or_default(), last) {
            for kind in kinds.iter_mut().take(end_here).skip(from + at) {
                *kind = (Is::Signature, by);
            }
            if by == By::Closing {
                *sure = (*sure).min(Sure::Medium);
            }
        }
        end = from;
    }
}

/// Where the last paragraphs begin that only a lawyer writes: each begins with such words, and nothing else follows but
/// what goes with them.
fn notice(lines: &[Line<'_>]) -> Option<usize> {
    let begins = |at: usize| {
        let Some(line) = lines.get(at) else {
            return false;
        };
        let above = at.checked_sub(1).and_then(|above| lines.get(above));
        if !above.is_none_or(|above| {
            above.text.is_empty() || above.text.starts_with("--") || above.text.starts_with("__")
        }) {
            return false;
        }
        let head: String = line.text.chars().take(200).collect();
        let head = plain(&head);
        NOTICE.iter().any(|words| head.starts_with(words))
    };
    // It is long, and all of it at the end: seen from there, at most 60 lines.
    let first = lines.len().saturating_sub(60);
    (first..lines.len())
        .find(|at| begins(*at))
        .filter(|at| *at > 0)
}

/// A line as [`CLOSING`] has it.
fn closing(line: &str) -> String {
    let line = plain(line);
    line.trim_end_matches([',', '.', '!', '，', '。', '！', ';', ' '])
        .to_owned()
}

fn signature(lines: &[Line<'_>], last: bool) -> Option<(usize, By)> {
    // The last such line: a message pasted in may have had its own.
    if let Some(at) = lines.iter().rposition(|line| line.text == "--") {
        let after = lines
            .iter()
            .skip(at + 1)
            .filter(|line| !line.text.is_empty())
            .count();
        if (1..=30).contains(&after) {
            return Some((at, By::Dashes));
        }
    }
    if !last {
        return None;
    }
    let filled: Vec<usize> = (0..lines.len())
        .filter(|at| lines.get(*at).is_some_and(|line| !line.text.is_empty()))
        .collect();
    let text = |at: usize| lines.get(at).map_or("", |line| line.text);
    // The closing words, a name, and a few short lines.
    for (back, at) in filled.iter().rev().enumerate().take(14) {
        if back == 0 || !CLOSING.contains(&closing(text(*at)).as_str()) {
            continue;
        }
        let after = filled.iter().rev().take(back).rev().map(|at| text(*at));
        let mut after = after.skip_while(|line| CLOSING.contains(&closing(line).as_str()));
        let name = after.next().is_none_or(|name| {
            name.split_whitespace().count() <= 5
                && name.chars().count() <= 50
                && !name
                    .contains(|c: char| c.is_ascii_digit() || matches!(c, '?' | '？' | ':' | '：'))
                && !name.ends_with(['.', '。', '!', '！', ','])
        });
        if name && after.all(|line| line.chars().count() <= 120) {
            // It may take two lines.
            let above = filled.iter().rev().nth(back + 1);
            let above = above.filter(|above| CLOSING.contains(&closing(text(**above)).as_str()));
            return Some((*above.unwrap_or(at), By::Closing));
        }
    }
    let at = filled.iter().rev().take(3).rev().find(|at| {
        let line = plain(text(**at));
        line.chars().count() <= 80
            && (DEVICE.iter().any(|words| line.starts_with(words))
                || DEVICE_END.iter().any(|words| line.ends_with(words)))
    });
    at.map(|at| (*at, By::Device))
}
