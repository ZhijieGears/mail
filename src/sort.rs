//! Where a message belongs, and whether a person wrote it.

use jiff::ZonedDateTime;
use memchr::memmem;

use crate::date::date_of;
use crate::message::Message;
use crate::report::{Doing, Report};
use crate::words::{ANSWER, AWAY, FAILED, FORWARD};

/// The subject without what programs put before it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Topic {
    /// The subject alone. Two messages with the same need not belong together.
    pub text: String,
    /// It had `Re:` before it, or what other languages write: `AW:`, `回复：`.
    pub answer: bool,
    /// It had `Fwd:` before it, or what other languages write: `WG:`, `转发：`.
    pub forward: bool,
}

/// What a message says about the conversation it belongs to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Conversation {
    /// The ids of the messages before it, the nearest first: look for each among those you have sent and got, and take
    /// the first you know.
    pub ids: Vec<String>,
    /// What Outlook gives to all messages of one conversation, in small hexadecimal digits.
    pub outlook: Option<String>,
}

/// A mark a system puts into a subject or an address, to know the answer again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark {
    /// In small letters, as `after`.
    before: String,
    after: String,
    value: Letters,
}

/// What a mark may hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Letters {
    /// `0` to `9`.
    Digits,
    /// `0` to `9`, `A` to `Z`, `a` to `z`, `-` and `_`.
    Word,
}

/// A mark that was found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// What it holds, as it is written there. Some programs change large letters in addresses to small ones.
    pub value: String,
    /// Where it was.
    pub at: At,
}

/// Where a mark was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum At {
    /// In an address the message went to.
    Address,
    /// In the id of a message it answers.
    Id,
    /// In the subject.
    Subject,
    /// In the text, also in what it quotes.
    Text,
}

impl Mark {
    /// A mark from what it looks like, with `{}` where the value is: `[#{}]`, `orders+{}@example.com`. `None` if
    /// there is not one `{}`, or nothing before and behind it.
    pub fn new(pattern: &str, value: Letters) -> Option<Self> {
        let (before, after) = pattern.split_once("{}")?;
        if after.contains("{}") || before.is_empty() && after.is_empty() {
            return None;
        }
        Some(Self {
            before: before.to_ascii_lowercase(),
            after: after.to_ascii_lowercase(),
            value,
        })
    }

    /// Whether what stands here is a part of a longer word, or of a longer address if this is one:
    /// `notorders+7@example.com`, `orders+7@example.com.evil.example`.
    fn longer(&self, text: &[u8], from: usize, to: usize) -> bool {
        let address = self.before.contains('@') || self.after.contains('@');
        let joins =
            |byte: u8, more: &[u8]| byte.is_ascii_alphanumeric() || address && more.contains(&byte);
        let ends = |byte: Option<&u8>| byte.is_some_and(u8::is_ascii_alphanumeric);
        let before = from.checked_sub(1).and_then(|at| text.get(at));
        let after = text.get(to);
        let begun = ends(self.before.as_bytes().first())
            && before.is_some_and(|byte| joins(*byte, b".+-_"));
        let goes_on = ends(self.after.as_bytes().last())
            && after.is_some_and(|byte| {
                // A point may end the sentence.
                joins(*byte, b"-_") || address && *byte == b'.' && ends(text.get(to + 1))
            });
        begun || goes_on
    }

    fn may(&self, byte: u8) -> bool {
        byte.is_ascii_digit()
            || self.value == Letters::Word
                && (byte.is_ascii_alphabetic() || matches!(byte, b'-' | b'_'))
    }

    /// Every value in `text`. Large and small letters are the same around it; the value is at most 100 letters long and
    /// has none of its own sort beside it, and the mark is no part of a longer word or address.
    fn all_in(&self, text: &str) -> Vec<String> {
        let lower = text.to_ascii_lowercase();
        let bytes = lower.as_bytes();
        let same = |at: usize, what: &str| {
            bytes
                .get(at..)
                .is_some_and(|rest| rest.starts_with(what.as_bytes()))
        };
        // What follows may be of letters the value may have too: then the value is what is before it.
        let begins_so = self.after.bytes().next().is_some_and(|byte| self.may(byte));
        let finder = memmem::Finder::new(&self.before);
        let mut found = Vec::new();
        // Where the row of letters ends that the value may have, once it is known.
        let mut row = 0;
        let mut next = 0;
        while let Some(at) = bytes.get(next..).and_then(|rest| finder.find(rest)) {
            let at = next + at;
            let from = at + self.before.len();
            next = at + 1;
            if self.before.is_empty() {
                // Not within a row: it is one value or none.
                next = next.max(row);
                if at
                    .checked_sub(1)
                    .and_then(|at| bytes.get(at))
                    .is_some_and(|byte| self.may(*byte))
                {
                    continue;
                }
            }
            if row <= from {
                let rest = bytes.get(from..).unwrap_or_default();
                row = from + rest.iter().take_while(|byte| self.may(**byte)).count();
            }
            if row - from > 100 {
                continue;
            }
            let mut end = row;
            if begins_so {
                while end > from && !same(end, &self.after) {
                    end -= 1;
                }
            }
            if end > from
                && same(end, &self.after)
                && !self.longer(bytes, at, end + self.after.len())
                && let Some(value) = text.get(from..end)
            {
                found.push(value.to_owned());
                next = end + self.after.len();
            }
        }
        found
    }
}

/// How much the sender says it hurries. See [`Message::urgency`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Urgency {
    /// It can wait.
    Low,
    /// It says nothing, or that it is as others are.
    #[default]
    Normal,
    /// It is marked as important or urgent. Advertising often is.
    High,
}

/// Who wrote a message, as far as it can be told.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Writer {
    /// What it seems to be.
    pub is: Kind,
    /// What says so: names of header fields, `sender`, `subject`, `report`. The subject alone is weak: people answer
    /// what a program wrote, and then it stands here though a person wrote.
    pub signs: Vec<&'static str>,
}

/// What wrote a message. [`Kind::code`] is what programs go by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Kind {
    /// Nothing says that it was a program. This proves nothing: many programs do not say it.
    Person,
    /// A program answers while somebody is away.
    Away,
    /// A message could not be delivered, or not yet: see [`Message::report`].
    Failure,
    /// A program says that a message was delivered or opened.
    Receipt,
    /// Somebody pressed "this is spam".
    Complaint,
    /// It came by a mailing list. A person may have written it, but an answer goes to all.
    List,
    /// Sent to many: advertising, news.
    Bulk,
    /// Another program wrote it: an order from a shop, a warning from a machine.
    Program,
}

impl Kind {
    /// What it is called: never changes once published.
    pub fn code(self) -> &'static str {
        match self {
            Self::Person => "person",
            Self::Away => "away",
            Self::Failure => "failure",
            Self::Receipt => "receipt",
            Self::Complaint => "complaint",
            Self::List => "list",
            Self::Bulk => "bulk",
            Self::Program => "program",
        }
    }
}

impl Writer {
    /// Whether a program may answer it. If not, two programs could write to each other without end.
    ///
    /// Also remember to whom a program has answered: at most once a day to the same address stops what this does not
    /// see.
    pub fn may_be_answered(&self) -> bool {
        self.is == Kind::Person && self.signs.is_empty()
    }
}

impl Message {
    /// The subject without `Re:` and `Fwd:`, in the ways of many languages.
    pub fn topic(&self) -> Topic {
        let mut topic = Topic::default();
        let mut rest = self.subject.trim();
        while let Some((sign, tail)) = sign(rest) {
            match sign {
                Sign::Answer => topic.answer = true,
                Sign::Forward => topic.forward = true,
            }
            rest = tail;
        }
        rest.clone_into(&mut topic.text);
        topic
    }

    /// Whether the last who sent it passed it on: `Fwd: Re: x`, and not `Re: Fwd: x`.
    pub(crate) fn passed_on(&self) -> bool {
        matches!(sign(self.subject.trim()), Some((Sign::Forward, _)))
    }

    /// What it says about the messages before it. Anybody can write any id here: that somebody knows one does not say
    /// that he may see the conversation.
    pub fn conversation(&self) -> Conversation {
        let mut ids: Vec<String> = Vec::new();
        let before = self.in_reply_to.iter().chain(self.references.iter().rev());
        // Very long conversations are cut by most programs; more than these help nobody.
        for id in before.take(1000) {
            if !ids.contains(id) && ids.len() < 100 {
                ids.push(id.clone());
            }
        }
        let outlook = self.field("Thread-Index").and_then(|index| {
            // 22 bytes for the conversation, then 5 for each answer: [MS-OXOMSG] 2.2.1.3.
            let bytes = letters_to_bytes(index);
            let head = bytes.get(..22)?;
            Some(head.iter().map(|byte| format!("{byte:02x}")).collect())
        });
        Conversation { ids, outlook }
    }

    /// Looks for your marks where answers keep them: in the addresses the message went to, in the ids it answers, in
    /// the subject, in the text; in this order, each value once for each place.
    ///
    /// Anybody can write a mark. Before you show or change anything on its word, see who writes ([`Message::checked`]),
    /// or put something into the mark that cannot be guessed.
    pub fn marks(&self, marks: &[Mark]) -> Vec<Found> {
        const WENT: [&str; 6] = [
            "Delivered-To",
            "X-Original-To",
            "Envelope-To",
            "X-Envelope-To",
            "X-Forwarded-To",
            "Resent-To",
        ];
        let mut found: Vec<Found> = Vec::new();
        let mut look = |text: &str, at: At| {
            for mark in marks {
                for value in mark.all_in(text) {
                    if found.len() < 1000
                        && !found.iter().any(|one| one.at == at && one.value == value)
                    {
                        found.push(Found { value, at });
                    }
                }
            }
        };
        for one in self.to.iter().chain(&self.cc).chain(&self.bcc) {
            look(&one.email, At::Address);
        }
        for field in WENT {
            self.all_fields(field)
                .for_each(|text| look(text, At::Address));
        }
        for id in self.in_reply_to.iter().chain(&self.references) {
            look(id, At::Id);
        }
        look(&self.subject, At::Subject);
        look(&self.text, At::Text);
        found
    }

    /// How much the sender says it hurries, in one of the four fields programs write it to.
    pub fn urgency(&self) -> Urgency {
        for name in ["Importance", "X-Priority", "X-MSMail-Priority", "Priority"] {
            let value = self.field(name).unwrap_or_default().trim().to_lowercase();
            // `1 (Highest)` to `5 (Lowest)`.
            let word = value.split([' ', '(']).next().unwrap_or_default();
            match word {
                "high" | "highest" | "urgent" | "1" | "2" => return Urgency::High,
                "low" | "lowest" | "non-urgent" | "4" | "5" => return Urgency::Low,
                "" => {}
                _ => return Urgency::Normal,
            }
        }
        Urgency::Normal
    }

    /// When the last server took it: the date of the topmost `Received`, which your own server wrote. `date` is what
    /// the sender says, and may be anything.
    pub fn arrived(&self) -> Option<ZonedDateTime> {
        let (_, date) = self.field("Received")?.rsplit_once(';')?;
        date_of(date)
    }

    /// Whether a person wrote it or a program. Ask before a program answers.
    pub fn writer(&self) -> Writer {
        let mut signs: Vec<&'static str> = Vec::new();
        let value = |name: &str| self.field(name).unwrap_or_default().trim().to_lowercase();
        let subject = self.subject.to_lowercase();
        let report = self.report();
        let from = self
            .from
            .first()
            .map(|one| one.email.to_lowercase())
            .unwrap_or_default();
        let user = from.split('@').next().unwrap_or_default();

        let auto = value("Auto-Submitted");
        let auto = auto.split([';', ' ', '(']).next().unwrap_or_default();
        if !auto.is_empty() && auto != "no" {
            signs.push("Auto-Submitted");
        }
        for name in [
            "X-Autoreply",
            "X-Autorespond",
            "X-Autoresponder",
            "X-Auto-Reply",
            "X-Autogenerated",
            "X-Failed-Recipients",
            "X-Cron-Env",
            "X-MS-Exchange-Generated-Message-Source",
            "X-MS-Exchange-Inbox-Rules-Loop",
            "X-Google-AutoReply",
        ] {
            if self
                .field(name)
                .is_some_and(|value| !value.trim().eq_ignore_ascii_case("no"))
            {
                signs.push(name);
            }
        }
        let suppress = value("X-Auto-Response-Suppress");
        if !suppress.is_empty() && suppress != "none" {
            signs.push("X-Auto-Response-Suppress");
        }
        let precedence = value("Precedence");
        if matches!(
            precedence.as_str(),
            "bulk" | "junk" | "list" | "auto_reply" | "auto-reply"
        ) {
            signs.push("Precedence");
        }
        for name in ["List-Id", "List-Post", "List-Unsubscribe", "Feedback-ID"] {
            if self.field(name).is_some() {
                signs.push(name);
            }
        }
        // Nobody wants to hear that this could not be delivered.
        if self
            .field("Return-Path")
            .is_some_and(|path| matches!(path.trim(), "<>" | "< >"))
        {
            signs.push("Return-Path");
        }
        let class = value(CLASS);
        if class.starts_with("report.") || class.starts_with("ipm.note.rules.") {
            signs.push(CLASS);
        }
        let post = matches!(
            user,
            "mailer-daemon" | "postmaster" | "mail-daemon" | "mailerdaemon"
        ) || user.starts_with("microsoftexchange329e");
        // `From: <>`, or none that can be read: there is nobody to answer.
        let nobody = self
            .field("From")
            .is_some_and(|from| from.trim_end().ends_with("<>"));
        if post || nobody || from.is_empty() || is_deaf(user) {
            signs.push("sender");
        }
        // People answer what a program wrote, and its subject stays: alone it says little.
        let topic = self.topic();
        let text = topic.text.to_lowercase();
        let named = AWAY
            .iter()
            .any(|words| text.starts_with(words) || subject.starts_with(words));
        let hard = signs
            .iter()
            .any(|sign| !matches!(*sign, "X-Auto-Response-Suppress" | "sender"))
            || post
            || nobody;
        let plain = !topic.answer
            && !topic.forward
            && AWAY
                .iter()
                .any(|words| subject.strip_prefix(words).is_some_and(ends_there));
        let away = named && hard
            || class.starts_with("ipm.note.rules.oof")
            || plain
                && (self.in_reply_to.is_empty() || {
                    let answer = self.answer();
                    answer.new_text().is_empty() || answer.quoted().is_empty()
                });
        let failed = FAILED.iter().any(|words| subject.starts_with(words));
        if named || failed && (post || signs.contains(&"Return-Path")) {
            signs.push("subject");
        }
        if report.is_some() {
            signs.push("report");
        }
        let replied = matches!(precedence.as_str(), "auto_reply" | "auto-reply")
            || signs.iter().any(|sign| {
                matches!(
                    *sign,
                    "X-Autoreply" | "X-Autorespond" | "X-Auto-Reply" | "X-Google-AutoReply"
                )
            });
        let list = signs
            .iter()
            .any(|sign| matches!(*sign, "List-Id" | "List-Post"));
        let is = match report {
            Some(Report::Delivery { recipients, .. })
                if !recipients.is_empty()
                    && recipients.iter().all(|one| {
                        matches!(
                            one.doing,
                            Doing::Delivered | Doing::Relayed | Doing::Expanded
                        )
                    }) =>
            {
                Kind::Receipt
            }
            Some(Report::Delivery { .. }) => Kind::Failure,
            Some(Report::Opened { .. }) => Kind::Receipt,
            Some(Report::Complaint { .. }) => Kind::Complaint,
            None if failed && signs.contains(&"subject") => Kind::Failure,
            None if class.starts_with("report.") => {
                if class.ends_with(".ndr") || class.ends_with(".delayed") {
                    Kind::Failure
                } else {
                    Kind::Receipt
                }
            }
            None if auto == "auto-replied" || away || replied => Kind::Away,
            None if list => Kind::List,
            None if signs.contains(&"List-Unsubscribe")
                || matches!(precedence.as_str(), "bulk" | "junk") =>
            {
                Kind::Bulk
            }
            // Exchange writes the wish for no answer also under what people write.
            None if hard || is_deaf(user) => Kind::Program,
            None => Kind::Person,
        };
        Writer { is, signs }
    }
}

/// The field under which the class of a message from a file of Outlook is kept.
pub(crate) const CLASS: &str = "X-Message-Class";

/// Whether an address says that nobody reads it: `no-reply`, `noreply7`, `orders.noreply`, but not `noreplyson`.
fn is_deaf(user: &str) -> bool {
    const DEAF: [&str; 7] = [
        "noreply",
        "noreplies",
        "donotreply",
        "dontreply",
        "nichtantworten",
        "nepasrepondre",
        "noresponder",
    ];
    let words: Vec<&str> = user
        .split(|c: char| !c.is_ascii_alphanumeric())
        .take(20)
        .collect();
    (0..words.len()).any(|from| {
        let mut whole = String::new();
        words.iter().skip(from).take(4).any(|word| {
            whole.push_str(word);
            DEAF.contains(&whole.trim_end_matches(|c: char| c.is_ascii_digit()))
        })
    })
}

/// Whether the words of a program before a subject end here: `: Order`, ` (back on Monday)`, ` Re: Order`, and not
/// ` on Friday - who is in?`.
fn ends_there(rest: &str) -> bool {
    let rest = rest.trim_start();
    !rest.ends_with(['?', '？'])
        && (rest.is_empty()
            || rest.starts_with([
                ':', '：', '(', '（', '[', '【', ',', '，', '.', '。', '!', '！', '-', '–', '—',
                '|', '/',
            ])
            || sign(rest).is_some())
}

/// What stands before a subject.
enum Sign {
    Answer,
    Forward,
}

/// The `Re:` or `Fwd:` a subject begins with, and what is behind it.
fn sign(subject: &str) -> Option<(Sign, &str)> {
    let at = subject.find([':', '：'])?;
    let head = subject.get(..at).unwrap_or_default().trim();
    // "Re[2]:", "Re (3):", "RE^2:".
    let word = head.trim_end_matches(|c: char| {
        c.is_ascii_digit() || matches!(c, '[' | ']' | '(' | ')' | '^' | ' ')
    });
    let word = word.to_lowercase();
    let sign = if ANSWER.contains(&word.as_str()) {
        Sign::Answer
    } else if FORWARD.contains(&word.as_str()) {
        Sign::Forward
    } else {
        return None;
    };
    let rest = subject.get(at..).unwrap_or_default();
    Some((
        sign,
        rest.trim_start_matches([':', '：', ' ', '\u{3000}', '\u{A0}']),
    ))
}

/// Base64 without looking at what does not belong to it.
fn letters_to_bytes(text: &str) -> Vec<u8> {
    crate::letters::sixty_four(text.get(..400).unwrap_or(text).as_bytes())
}
