//! What is new in a message, apart from what it quotes and from the signature.

use crate::html::{Marked, Page, What};
use crate::message::{Address, Message};
use crate::words::{
    AFTER, BEGINS, CLOSING, DEVICE, DEVICE_END, LABELS, LEADS, Label, NOTICE, PARTED, PASSED, WROTE,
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
    /// An older message that this one answers, with the lines above it that say whose it is.
    Quoted,
    /// A message that is passed on, with the lines above it that say whose it is: what a customer wrote to a colleague
    /// stands here. Part of [`Answer::new_text`].
    Forwarded,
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
    /// Told by marks that programs make, or there is nothing to tell apart.
    High,
}

impl Answer {
    fn of(&self, is: &[Is]) -> String {
        let pieces = self.pieces.iter().filter(|piece| is.contains(&piece.is));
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

    /// What is new to whoever gets it: what was written for this message, and what is passed on with it. Several pieces,
    /// as where somebody answers between the lines, are parted by an empty line.
    pub fn new_text(&self) -> String {
        self.of(&[Is::New, Is::Forwarded])
    }

    /// What is passed on.
    pub fn forwarded(&self) -> String {
        self.of(&[Is::Forwarded])
    }

    /// What is quoted.
    pub fn quoted(&self) -> String {
        self.of(&[Is::Quoted])
    }

    /// The signature.
    pub fn signature(&self) -> String {
        self.of(&[Is::Signature])
    }
}

/// What a message says of itself in its header.
#[derive(Clone, Copy, Debug)]
struct Said {
    /// It answers another, or passes one on.
    answers: bool,
    /// It passes one on.
    passes: bool,
}

impl Said {
    /// What an older message is in it. Without a word that this is an answer nothing is taken from what people are shown.
    fn older(self) -> Is {
        if self.answers && !self.passes {
            Is::Quoted
        } else {
            Is::Forwarded
        }
    }
}

impl Message {
    /// Parts what is new from what is quoted and from the signature. Nothing is thrown away, and it may be wrong:
    /// always let people see the whole text too.
    pub fn answer(&self) -> Answer {
        let page = self.page().filter(|page| !page.marked.is_empty());
        let topic = self.topic();
        let said = Said {
            answers: !self.in_reply_to.is_empty()
                || !self.references.is_empty()
                || topic.answer
                || topic.forward,
            passes: self.passed_on(),
        };
        let mut found = split(&self.text, page.as_ref(), said);
        // Somebody who writes says something: if nothing is new, it was probably not found.
        if found.quoted().len() + found.signature().len() > 0 && found.new_text().is_empty() {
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
            if header(&lines, at).is_some_and(|header| header > Header::Names) {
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
            || turns(c)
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
                    .trim_start_matches(|c: char| c.is_whitespace() || c == '|')
                    .split_once([':', '：', '|', '\t'])
                    .map_or("", |two| two.1);
                value.trim_matches(|c: char| c.is_whitespace() || matches!(c, '*' | '|'))
            }
            // A name again belongs to the letter below, or to the next header.
            Some(_) => break,
            // A long list goes on in the next line, but nothing behind an empty one. Behind anything else the letter begins,
            // for some programs leave no empty line.
            None if empty == 0 && matches!(seen.last(), Some(Label::To | Label::Copy)) => line.text,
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
    // QQ ends each line with one.
    for value in [&mut one.sent, &mut one.to, &mut one.subject] {
        value.truncate(value.trim_end_matches([';', ' ']).len());
    }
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

/// More pieces than these are not parted: the rest is one.
const MANY: usize = 10_000;

fn split(text: &str, page: Option<&Page>, said: Said) -> Answer {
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
    let by_html = page.is_some_and(|page| html_marks(text, &lines, page, &mut kinds, said));
    let by_look = quotes(&lines, &mut kinds, said, by_html);
    let mut sure = match (by_html, by_look) {
        (false, None) if said.answers => Sure::Low,
        (_, by_look) => by_look.unwrap_or(Sure::High),
    };
    signatures(text, &lines, &mut kinds, &mut sure);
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
        let full = pieces.len() >= MANY;
        match pieces.last_mut() {
            Some(last) if last.is == is || full => {
                if last.is != is {
                    (last.is, last.by) = (Is::New, By::Rest);
                    sure = Sure::Low;
                }
                last.text.push_str(words);
            }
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

/// Takes over the marks of the HTML. Whether some piece of the text is an older message by them.
fn html_marks(
    text: &str,
    lines: &[Line<'_>],
    page: &Page,
    kinds: &mut [(Is, By)],
    said: Said,
) -> bool {
    let same = page.text == text;
    let mut found = false;
    for mark in page.marked.iter().take(20) {
        let place = if same {
            Some((mark.from, mark.to))
        } else {
            place(text, page, mark)
        };
        let Some((from, to)) = place else { continue };
        let first = lines.partition_point(|line| line.to <= from);
        let is = match mark.what {
            What::Signature => Is::Signature,
            What::Forward => Is::Forwarded,
            What::Quote if said.passes => Is::Forwarded,
            What::Quote => {
                let begin = (first..lines.len()).find(|at| !text_at(lines, *at).is_empty());
                match begin.and_then(|at| parted(lines, at)) {
                    Some((_, true)) => Is::Forwarded,
                    _ => Is::Quoted,
                }
            }
        };
        let mut begin = None;
        for (at, (line, kind)) in lines.iter().zip(kinds.iter_mut()).enumerate().skip(first) {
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
                if is != Is::Signature && !line.text.is_empty() {
                    begin = begin.or(Some(at));
                }
            }
        }
        if let Some(begin) = begin {
            found = true;
            // Some programs leave the line that says whose it is above the mark.
            if let Some(above) = above(lines, begin) {
                for kind in kinds.iter_mut().take(begin).skip(above) {
                    if kind.0 == Is::New {
                        *kind = (is, By::Html);
                    }
                }
            }
        }
    }
    found
}

fn text_at<'t>(lines: &[Line<'t>], at: usize) -> &'t str {
    lines.get(at).map_or("", |line| line.text)
}

/// Where the line begins that stands right above this one and says whose words follow, if there is one.
fn above(lines: &[Line<'_>], below: usize) -> Option<usize> {
    let last = (below.saturating_sub(4)..below)
        .rev()
        .find(|at| !text_at(lines, *at).is_empty())?;
    (last.saturating_sub(3)..=last).rev().find(|at| {
        let count = last - at + 1;
        wrote(lines, *at) == Some(count)
            || parted(lines, *at).is_some_and(|found| found.0 == count)
            || count == 1 && is_parted(&plain(text_at(lines, *at)))
    })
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

/// Finds older messages by the look of the text. How sure it is, none if there are none.
fn quotes(lines: &[Line<'_>], kinds: &mut [(Is, By)], said: Said, by_html: bool) -> Option<Sure> {
    let mut sure: Option<Sure> = None;
    let mut to_end: Option<(Is, By)> = None;
    // A line above has said whose words those behind `>` are.
    let mut led = by_html;
    let mut at = 0;
    while let Some(line) = lines.get(at) {
        let here = at;
        at += 1;
        if let Some(kind) = to_end {
            put(kinds, here, kind);
            continue;
        }
        if line.text.is_empty() || by_html && kinds.get(here).is_some_and(|kind| kind.0 != Is::New)
        {
            continue;
        }
        if line.text.starts_with('>') {
            let begins = !text_at(lines, here.wrapping_sub(1)).starts_with('>');
            led = led || begins && says_whose(lines, here);
            // `> 5 boxes: 10% off` is no quote, if nothing says that there is one.
            if led || said.answers {
                put(kinds, here, (said.older(), By::Marks));
                let by = if led && said.answers {
                    Sure::High
                } else {
                    Sure::Medium
                };
                sure = Some(sure.map_or(by, |sure| sure.min(by)));
            }
            continue;
        }
        // Signs of the text add nothing where the HTML has said where the quote is.
        if by_html {
            continue;
        }
        let copied = header(lines, here).filter(|header| said.answers || *header == Header::Whole);
        let (by, count, passed) = if let Some((count, passed)) = parted(lines, here) {
            (By::Line, count, passed)
        } else if copied.is_some() {
            (By::Header, 1, false)
        } else if let Some(count) = wrote(lines, here) {
            (By::Wrote, count, false)
        } else {
            continue;
        };
        let next = lines
            .iter()
            .skip(here + count)
            .find(|line| !line.text.is_empty());
        let marked = next.is_some_and(|next| next.text.starts_with('>'));
        if by == By::Wrote && !marked && !said.answers {
            // "On Monday the customer wrote:" and then his words: a person may write so too.
            continue;
        }
        let is = if passed { Is::Forwarded } else { said.older() };
        for one in here..here + count {
            put(kinds, one, (is, by));
        }
        at = here + count;
        led = true;
        let doubt = !said.answers
            || by == By::Wrote && !marked
            || by == By::Header && copied == Some(Header::Names);
        let how = if doubt { Sure::Medium } else { Sure::High };
        sure = Some(sure.map_or(how, |sure| sure.min(how)));
        if !marked {
            // No line is marked: all that follows is the older message.
            to_end = Some((is, by));
        }
    }
    if let Some((is, By::Header)) = to_end {
        // The line that Outlook draws above.
        let first = kinds
            .iter()
            .position(|kind| kind.1 == By::Header)
            .unwrap_or(0);
        for back in (first.saturating_sub(2)..first).rev() {
            let text = text_at(lines, back);
            let drawn =
                text.len() >= 5 && text.chars().all(|letter| matches!(letter, '_' | '-' | '='));
            if drawn || is_parted(&plain(text)) {
                for one in back..first {
                    put(kinds, one, (is, By::Header));
                }
            }
        }
    }
    sure
}

/// Whether the first lines behind `>` say themselves whose they are, as some telephones write it.
fn says_whose(lines: &[Line<'_>], at: usize) -> bool {
    let inner: Vec<Line<'_>> = lines
        .iter()
        .skip(at)
        .take(12)
        .map(|line| Line {
            text: line.text.trim_start_matches(['>', ' ']),
            ..*line
        })
        .skip_while(|line| line.text.is_empty())
        .collect();
    header(&inner, 0).is_some() || wrote(&inner, 0).is_some() || parted(&inner, 0).is_some()
}

fn put(kinds: &mut [(Is, By)], at: usize, kind: (Is, By)) {
    if let Some(one) = kinds.get_mut(at) {
        *one = kind;
    }
}

/// Letters that only turn the direction of writing: some programs put them around names and numbers.
fn turns(letter: char) -> bool {
    matches!(letter, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// Small letters without the stars and lines of text that was thick or slanted.
fn plain(line: &str) -> String {
    let line: String = line.chars().filter(|letter| !turns(*letter)).collect();
    line.trim_matches(|c: char| c.is_whitespace() || matches!(c, '*' | '_' | '|'))
        .to_lowercase()
}

fn is_parted(line: &str) -> bool {
    PARTED.iter().chain(&PASSED).any(|words| line == *words)
}

/// "-----Original Message-----", also broken into two lines. How many lines it is, and whether the message below is
/// passed on.
fn parted(lines: &[Line<'_>], at: usize) -> Option<(usize, bool)> {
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
            // Some programs make text of HTML badly.
            let whole = whole.join(" ").replace("&nbsp;", " ");
            let inside = whole
                .trim_matches(|c: char| c == '-' || c.is_whitespace())
                .to_lowercase();
            if !whole.ends_with("--") {
                continue;
            }
            if PASSED.iter().any(|words| inside.starts_with(words)) {
                return Some((count, true));
            }
            // Android writes "---- Ann wrote ----".
            if PARTED.iter().any(|words| inside.starts_with(words))
                || WROTE.iter().any(|verb| inside.ends_with(verb))
            {
                return Some((count, false));
            }
        }
        return None;
    }
    let line = plain(first);
    let line = line.trim_end_matches([':', '：', ' ', '\u{A0}']);
    BEGINS.contains(&line).then_some((1, true))
}

fn label(line: &str) -> Option<Label> {
    let line = line.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, '*' | '_' | '|'));
    let at = line.find([':', '：', '|', '\t'])?;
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

/// How much a copied header looks like one a program wrote.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Header {
    /// Only its names: "From: Hamburg, Date: 3 March, To: Rotterdam, Subject: 5 pallets" may be an order.
    Names,
    /// There is an address or a time of the day in it.
    Filled,
    /// It says from which address, and when.
    Whole,
}

/// Whether a header is copied here: who, and when or about what, close to each other.
fn header(lines: &[Line<'_>], at: usize) -> Option<Header> {
    let first = lines.get(at).and_then(|line| label(line.text))?;
    if !matches!(first, Label::From | Label::Sent | Label::Subject) {
        return None;
    }
    let mut seen: Vec<Label> = Vec::new();
    let mut others = 0;
    // An address anywhere, one behind "From", a time of the day, and digits.
    let (mut address, mut by, mut time, mut digits) = (false, false, false, 0);
    let filled = lines
        .iter()
        .skip(at)
        .filter(|line| !line.text.is_empty())
        .take(9);
    for line in filled {
        let label = label(line.text);
        match label {
            Some(label) if !seen.contains(&label) => seen.push(label),
            Some(_) => {}
            // A long list of names goes on in the next line.
            None => others += 1,
        }
        if others > 3 {
            break;
        }
        if others == 0 {
            address |= line.text.contains('@');
            by |= label == Some(Label::From) && address_in(line.text).is_some();
            time |= label == Some(Label::Sent) && has_time(line.text);
            digits += line
                .text
                .bytes()
                .filter(u8::is_ascii_digit)
                .take(30)
                .count();
        }
    }
    let has = |label: Label| seen.contains(&label);
    let long =
        seen.len() >= 3 && has(Label::From) && (has(Label::Subject) || has(Label::Sent) && address);
    // Two lines are enough with an address, a day and a time.
    let short = has(Label::Sent) && (has(Label::From) || has(Label::To)) && address && digits >= 10;
    if !long && !short {
        None
    } else if by && has(Label::Sent) && digits >= 4 {
        Some(Header::Whole)
    } else if address || time {
        Some(Header::Filled)
    } else {
        Some(Header::Names)
    }
}

/// `9:00` or `9.00`, but not the points of a date.
fn has_time(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.windows(4).enumerate().any(|(at, four)| {
        let [hour, mark, ten, one] = four else {
            return false;
        };
        let after = bytes.get(at + 4);
        hour.is_ascii_digit()
            && matches!(mark, b':' | b'.')
            && matches!(ten, b'0'..=b'5')
            && one.is_ascii_digit()
            && !after.is_some_and(|byte| byte.is_ascii_digit() || *byte == b'.')
            && (*mark == b':'
                || at.checked_sub(2).and_then(|at| bytes.get(at)) != Some(&b'.')
                    && at.checked_sub(3).and_then(|at| bytes.get(at)) != Some(&b'.'))
    })
}

/// "On 5 March 2026 Ann wrote:", also over several lines, seen from the first. How many lines it is.
fn wrote(lines: &[Line<'_>], at: usize) -> Option<usize> {
    let first = lines.get(at)?.text;
    let leads = |text: &str| {
        let lower = plain(text);
        LEADS.iter().any(|lead| lower.starts_with(lead))
    };
    let most = if leads(first) || first.contains(char::is_numeric) {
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
            .trim_end_matches(|c: char| turns(c) || matches!(c, '*' | '_' | ' '))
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
    let digits = lower.chars().filter(|letter| letter.is_numeric()).count();
    let address = lower.contains('@');
    let verb = WROTE.iter().any(|verb| lower.contains(verb));
    // Some programs write only the day, the name and the address.
    verb && (digits >= 3 || address) || address && lower.contains('<') && digits >= 6
}

/// Finds the signature at the end of each new piece that nothing new follows.
fn signatures(text: &str, lines: &[Line<'_>], kinds: &mut [(Is, By)], sure: &mut Sure) {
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
        let piece = lines.get(from..end_here).unwrap_or_default();
        if let Some((at, by, program)) = signature(text, piece, last) {
            let until = at + after(piece.get(at..).unwrap_or_default());
            for kind in kinds.iter_mut().take(from + until).skip(from + at) {
                *kind = (Is::Signature, by);
            }
            if !program {
                *sure = (*sure).min(Sure::Medium);
            }
        }
        end = from;
    }
}

/// How many lines the signature has that begins here: "PS:" and a question below it are new again.
fn after(lines: &[Line<'_>]) -> usize {
    let again = |line: &Line<'_>| {
        let words = plain(line.text);
        words.ends_with(['?', '？'])
            || AFTER.iter().any(|sign| {
                words
                    .strip_prefix(sign)
                    .is_some_and(|rest| rest.starts_with([':', '：', '.', ' ', '-', '，', ',']))
            })
    };
    let found = lines.iter().skip(1).position(again);
    found.map_or(lines.len(), |at| at + 1)
}

/// Where the last paragraphs begin that only a lawyer writes: each begins with such words, or is long.
fn notice(lines: &[Line<'_>]) -> Option<usize> {
    let begins = |at: usize| {
        let head: String = text_at(lines, at).chars().take(200).collect();
        let head = plain(&head);
        NOTICE.iter().any(|words| head.starts_with(words))
    };
    let paragraph = |at: usize| {
        at == 0 || {
            let above = text_at(lines, at - 1);
            above.is_empty() || above.starts_with("--") || above.starts_with("__")
        }
    };
    // It is long, and all of it at the end: seen from there, at most 60 lines.
    let first = lines.len().saturating_sub(60);
    let mut found = None;
    for at in (first..lines.len()).rev() {
        if text_at(lines, at).is_empty() || !paragraph(at) {
            continue;
        }
        let length: usize = lines
            .iter()
            .skip(at)
            .take_while(|line| !line.text.is_empty())
            .map(|line| line.text.chars().count())
            .sum();
        if begins(at) {
            found = Some(at);
        } else if length < 150 && speaks(lines, at) {
            // A short sentence below it is not of the lawyers.
            break;
        }
    }
    found.filter(|at| *at > 0)
}

/// Whether the paragraph that begins here ends as a sentence does.
fn speaks(lines: &[Line<'_>], at: usize) -> bool {
    let last = lines
        .iter()
        .skip(at)
        .take_while(|line| !line.text.is_empty())
        .last();
    last.is_some_and(|line| is_sentence(line.text))
}

/// Whether a line ends as a sentence does, and not as `Example Co., Ltd.` does.
fn is_sentence(line: &str) -> bool {
    if line.ends_with(['?', '!', '。', '？', '！']) {
        return true;
    }
    let words: Vec<&str> = line.split_whitespace().collect();
    let last = words
        .last()
        .unwrap_or(&"")
        .trim_end_matches('.')
        .to_lowercase();
    let short = [
        "ltd", "inc", "co", "corp", "llc", "plc", "gmbh", "ag", "kg", "sa", "s.a", "srl", "s.r.l",
        "bv", "b.v", "jr", "sr", "dr", "no", "tel", "st", "str", "ph.d",
    ];
    line.ends_with('.') && words.len() >= 3 && last.len() > 1 && !short.contains(&last.as_str())
}

/// A line as [`CLOSING`] has it.
fn closing(line: &str) -> String {
    let line = plain(line);
    line.trim_end_matches([',', '.', '!', '，', '。', '！', ';', ' '])
        .to_owned()
}

/// Where the signature begins, by what, and whether that is a mark of a program.
fn signature(text: &str, lines: &[Line<'_>], last: bool) -> Option<(usize, By, bool)> {
    let raw = |line: &Line<'_>| {
        let raw = text.get(line.from..line.to).unwrap_or_default();
        raw.trim_end_matches(['\n', '\r'])
    };
    let filled: Vec<usize> = (0..lines.len())
        .filter(|at| !text_at(lines, *at).is_empty())
        .collect();
    // The last such line: a message pasted in may have had its own.
    let dashes = |exact: bool| {
        let at = lines.iter().rposition(|line| {
            if exact {
                raw(line) == "-- "
            } else {
                line.text == "--"
            }
        })?;
        let below: Vec<&str> = filled
            .iter()
            .filter(|one| **one > at)
            .map(|at| text_at(lines, *at))
            .collect();
        let short =
            (1..=15).contains(&below.len()) && below.iter().all(|line| line.chars().count() <= 120);
        // Without the space behind it, people draw it too: twice, or above a sentence.
        let sure = exact
            || lines.iter().filter(|line| line.text == "--").count() == 1
                && !below.iter().any(|line| is_sentence(line));
        (short && sure).then_some((at, By::Dashes, exact))
    };
    if let Some(found) = dashes(true).or_else(|| dashes(false)) {
        return Some(found);
    }
    if !last {
        return None;
    }
    // The closing words, a name, and a few short lines.
    for (back, at) in filled.iter().rev().enumerate().take(14) {
        if back == 0 || !CLOSING.contains(&closing(text_at(lines, *at)).as_str()) {
            continue;
        }
        let after = filled
            .iter()
            .rev()
            .take(back)
            .rev()
            .map(|at| text_at(lines, *at));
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
            let above =
                above.filter(|above| CLOSING.contains(&closing(text_at(lines, **above)).as_str()));
            return Some((*above.unwrap_or(at), By::Closing, false));
        }
    }
    // Only such lines may follow, and it is no sentence of a person: "Sent from my iPhone the order did not work".
    let device = |line: &str| {
        let line = plain(line);
        line.chars().count() <= 80
            && line.split_whitespace().count() <= 12
            && (DEVICE.iter().any(|words| line.starts_with(words))
                || DEVICE_END.iter().any(|words| line.ends_with(words)))
    };
    let rest = filled
        .iter()
        .rev()
        .take(3)
        .take_while(|at| {
            let line = text_at(lines, **at);
            device(line) || line.chars().all(|letter| matches!(letter, '_' | '-' | '='))
        })
        .filter(|at| device(text_at(lines, **at)))
        .last()?;
    Some((*rest, By::Device, true))
}
