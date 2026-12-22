//! Fetching messages from a mailbox by IMAP (RFC 3501, RFC 9051) without a network: bytes in, bytes out.
//!
//! Open the connection yourself, with TLS from the first byte (port 993). Then, for one [`Session`] each:
//!
//! 1. Give all that comes to [`Session::take`] until it says [`Step::Done`]: the server has greeted.
//! 2. [`Session::ask`] for something. Send what [`Session::send`] gives, then give what comes to [`Session::take`].
//!    [`Step::Send`]: send again what [`Session::send`] gives. [`Step::Done`] and [`Step::Refused`] end it.
//! 3. Ask for the next.

mod names;
mod wire;

use std::collections::VecDeque;
use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use jiff::ZonedDateTime;
use jiff::civil;
use jiff::tz::{Offset, TimeZone};

use wire::{Item, Line, Lines};

/// How much a session takes from a server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Bytes of one message. 50 MiB, as [`read`](crate::read) takes. Get [`What::About`] first, and leave out what is larger.
    pub message: usize,
    /// Bytes of all that comes for one [`Ask`]. 100 MiB: ask for few messages at a time.
    pub answer: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            message: 50 << 20,
            answer: 100 << 20,
        }
    }
}

/// A password or a token. It is not seen in `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    /// Keeps it.
    pub fn new(secret: impl Into<String>) -> Self {
        Self(secret.into())
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("***")
    }
}

/// What to ask a server for. In names of mailboxes all letters may stand.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// Log in with a password. It goes over the line as it is: only with TLS. Then the server is told the name of this
    /// library, for some (163.com) open no mailbox before that.
    Login {
        /// Mostly the address.
        user: String,
        /// Often one made for programs only.
        password: Secret,
    },
    /// Log in with a token, as Google and Microsoft ask for (XOAUTH2, else OAUTHBEARER). Getting the token is yours.
    Token {
        /// The address.
        user: String,
        /// The access token, without `Bearer`.
        token: Secret,
    },
    /// Which mailboxes there are.
    Boxes,
    /// Make a mailbox.
    Create(String),
    /// Open a mailbox. The one opened before is closed.
    Open {
        /// Its name; `INBOX` is where new messages come.
        name: String,
        /// Whether anything may be changed in it.
        change: bool,
    },
    /// Look for messages in the open mailbox.
    Find(Find),
    /// Get messages. They do not become read by this.
    Get {
        /// Their numbers, at most 500.
        ids: Vec<u32>,
        /// How much of them.
        what: What,
    },
    /// Set or take away a flag.
    Flag {
        /// Their numbers, at most 500.
        ids: Vec<u32>,
        /// Which.
        flag: Flag,
        /// Whether to set it.
        set: bool,
    },
    /// Copy messages into another mailbox.
    Copy {
        /// Their numbers, at most 500.
        ids: Vec<u32>,
        /// Its name.
        to: String,
    },
    /// Move messages into another mailbox. With servers that cannot, they are copied and then deleted.
    Move {
        /// Their numbers, at most 500.
        ids: Vec<u32>,
        /// Its name.
        to: String,
    },
    /// Delete messages.
    Delete {
        /// Their numbers, at most 500.
        ids: Vec<u32>,
    },
    /// Wait until something changes in the open mailbox (IDLE): [`Step::News`] says so. End it with
    /// [`Session::wake`], at the latest after 29 minutes, and ask again. Without it, ask for [`Ask::Find`] from time to
    /// time: [`Session::can_wait`].
    Wait,
    /// Nothing, so that the server does not hang up.
    Nothing,
    /// Log out. Then close the connection.
    Logout,
}

/// Which messages to look for. All that is given must fit; without anything, it is all of them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Find {
    /// Only those with a larger number: with the last you have, those that are new. See [`Opened::after`].
    pub after: u32,
    /// Only those nobody has read.
    pub unread: bool,
    /// Only those that arrived on this day or later.
    pub since: Option<civil::Date>,
    /// Only the one with this message id, without `<` and `>`.
    pub id: Option<String>,
}

/// How much of a message to get.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    /// Only its size, flags and when it arrived.
    About,
    /// The header too.
    Head,
    /// All of it.
    Whole,
}

/// What a message is marked with.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Flag {
    /// It was read.
    Seen,
    /// It was answered.
    Answered,
    /// People are to look at it.
    Flagged,
    /// It is a draft.
    Draft,
    /// It is to be deleted.
    Deleted,
    /// A word of your own, such as `Imported`: ASCII letters, digits, `-`, `_`, `$`. Not every server keeps them.
    Word(String),
}

impl Flag {
    fn written(&self) -> &str {
        match self {
            Self::Seen => "\\Seen",
            Self::Answered => "\\Answered",
            Self::Flagged => "\\Flagged",
            Self::Draft => "\\Draft",
            Self::Deleted => "\\Deleted",
            Self::Word(word) => word,
        }
    }

    fn read(text: &str) -> Self {
        let all = [
            Self::Seen,
            Self::Answered,
            Self::Flagged,
            Self::Draft,
            Self::Deleted,
        ];
        all.into_iter()
            .find(|flag| flag.written().eq_ignore_ascii_case(text))
            .unwrap_or_else(|| Self::Word(text.to_owned()))
    }
}

/// What to do next.
#[derive(Clone, Debug, PartialEq)]
#[must_use = "it says what to do next"]
pub enum Step {
    /// Go on listening.
    More,
    /// Send what [`Session::send`] gives, then go on listening.
    Send,
    /// Something changed in the mailbox while waiting: [`Session::wake`], then look.
    News,
    /// It is done, and this came of it.
    Done(Reply),
    /// The server has not done it. The session goes on.
    Refused(Refusal),
}

/// What came of an [`Ask`].
#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
    /// It was done.
    Done,
    /// Of [`Ask::Boxes`].
    Boxes(Vec<Mailbox>),
    /// Of [`Ask::Open`].
    Opened(Opened),
    /// Of [`Ask::Find`]: numbers, the smallest first.
    Found(Vec<u32>),
    /// Of [`Ask::Get`], the smallest number first. Those that are gone are missing.
    Got(Vec<Got>),
    /// Of [`Ask::Move`] and [`Ask::Delete`], from servers that cannot delete single messages: they are marked as deleted,
    /// but are still there until somebody clears the mailbox.
    Marked,
}

/// Why a server did not do something.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    /// The code it gave (RFC 9051, 7.1), such as `AUTHENTICATIONFAILED`, `TRYCREATE`, `OVERQUOTA`. Many give none.
    pub code: Option<String>,
    /// Its words, for people.
    pub text: String,
}

/// A mailbox: what mail programs call a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mailbox {
    /// Its whole name, as [`Ask::Open`] takes it.
    pub name: String,
    /// What parts the names of one within another, such as `/`.
    pub parted: Option<char>,
    /// Whether it can be opened. Some are only there to hold others.
    pub opens: bool,
    /// What it is for, if the server says it: `sent`, `junk`, `trash`, `drafts`, `archive`, `all`, `flagged` (RFC 6154).
    pub is: Option<String>,
}

/// A mailbox that was opened.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Opened {
    /// How many messages there are.
    pub count: u32,
    /// Keep it with the numbers of messages: if it changes, all numbers mean something else (UIDVALIDITY).
    pub validity: u32,
    /// The number the next message will have at least, if the server says it.
    pub next: Option<u32>,
    /// Whether something may be changed in it.
    pub change: bool,
}

impl Opened {
    /// What to give as [`Find::after`], from what you have kept: the last number, or 0 if the numbers mean something
    /// else now. Then all messages come again, and you know those you have by a hash of their bytes: anybody can
    /// use a message id again.
    pub fn after(&self, validity: u32, last: u32) -> u32 {
        if validity == self.validity { last } else { 0 }
    }
}

/// A message as the server has it.
#[derive(Clone, PartialEq)]
pub struct Got {
    /// Its number in this mailbox (UID).
    pub id: u32,
    /// How many bytes it has, as the server says. Exchange only estimates it: see [`Got::fits`].
    pub size: u64,
    /// When it came into the mailbox.
    pub arrived: Option<ZonedDateTime>,
    /// What it is marked with.
    pub flags: Vec<Flag>,
    /// The message or its header, for [`read`](crate::read). `None` for [`What::About`], and if the server has not
    /// given it though it was asked: then the message is still there, and nothing of it is here.
    pub bytes: Option<Vec<u8>>,
}

impl Got {
    /// Whether as many bytes came of a whole message as the server says it has. If not, the server has miscounted, as
    /// Exchange does, or the message is damaged there.
    pub fn fits(&self) -> bool {
        let came = self.bytes.as_ref().map(Vec::len);
        came.and_then(|came| u64::try_from(came).ok()) == Some(self.size)
    }
}

impl fmt::Debug for Got {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Got")
            .field("id", &self.id)
            .field("size", &self.size)
            .field("arrived", &self.arrived)
            .field("flags", &self.flags)
            .field("bytes", &self.bytes.as_ref().map(Vec::len))
            .finish()
    }
}

/// Why a session cannot go on, or an [`Ask`] cannot be sent. [`Fault::code`] is what programs go by.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Fault {
    /// Something else is not done yet, or the server has not greeted yet. The session goes on.
    Busy,
    /// The server cannot do this: what it lacks. The session goes on.
    Missing(&'static str),
    /// Something in the [`Ask`] cannot be sent: what. The session goes on.
    BadAsk(&'static str),
    /// The server said what cannot be read. Open a new connection.
    Unreadable,
    /// More came than [`Limits`] allow. Open a new connection, and leave out what is too large.
    TooLarge,
    /// The server has ended the session: its words. Open a new connection.
    Closed(String),
}

impl Fault {
    /// What it is called: never changes once published.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Busy => "busy",
            Self::Missing(_) => "missing",
            Self::BadAsk(_) => "bad_ask",
            Self::Unreadable => "unreadable",
            Self::TooLarge => "too_large",
            Self::Closed(_) => "closed",
        }
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())?;
        match self {
            Self::Missing(what) | Self::BadAsk(what) => write!(f, ": {what}"),
            Self::Closed(words) => write!(f, ": {words}"),
            Self::Busy | Self::Unreadable | Self::TooLarge => Ok(()),
        }
    }
}

impl std::error::Error for Fault {}

/// A command as it goes over the line: after each piece but the last the server is waited for.
#[derive(Clone, Default)]
struct Command {
    pieces: VecDeque<Vec<u8>>,
    kind: Kind,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Kind {
    #[default]
    Plain,
    /// The server may say why a token is wrong, and waits for an empty line then.
    Token,
    /// What the server can. Not asked if it has just said it by itself.
    Abilities,
    /// Who asks (RFC 2971). Not said to servers that do not know this; what comes of it does not matter.
    Name,
    Idle,
    Leave,
}

/// What is asked for at the moment.
#[derive(Debug)]
struct Now {
    ids: Vec<u32>,
    after: u32,
    reply: Reply,
}

/// One connection to a server.
pub struct Session {
    lines: Lines,
    out: Vec<u8>,
    /// What the server can, in large letters.
    can: Vec<String>,
    /// It said so in the answer to the last command.
    told: bool,
    greeted: bool,
    now: Option<Now>,
    /// Commands still to be sent for what is asked now; the first is on its way.
    commands: VecDeque<Command>,
    number: u32,
    /// The server is waiting for something to happen; `woken` once it was told to stop.
    idle: bool,
    woken: bool,
    /// Something came since the last [`Ask::Find`]. It may be told during any command, and only once: without this,
    /// what comes just before the server waits would be found only with the next message.
    news: bool,
    fault: Option<Fault>,
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // What is to be sent may hold a password.
        f.debug_struct("Session")
            .field("can", &self.can)
            .field("busy", &self.now.is_some())
            .field("fault", &self.fault)
            .finish_non_exhaustive()
    }
}

/// How many messages one command may name: more would make lines that some servers refuse.
const IDS: usize = 500;
/// How many numbers a search may give, where a server can write millions in a few letters.
const FOUND: usize = 10_000_000;
/// How many mailboxes a server may have.
const BOXES: usize = 100_000;

impl Session {
    /// A session on a new connection: the server speaks first.
    pub fn new(limits: Limits) -> Self {
        Self {
            lines: Lines::new(limits),
            out: Vec::new(),
            can: Vec::new(),
            told: false,
            greeted: false,
            now: Some(Now {
                ids: Vec::new(),
                after: 0,
                reply: Reply::Done,
            }),
            commands: VecDeque::new(),
            number: 0,
            idle: false,
            woken: false,
            news: false,
            fault: None,
        }
    }

    /// Whether the server says that it can do this, such as `IDLE` or `MOVE`.
    pub fn can(&self, what: &str) -> bool {
        self.can.iter().any(|one| one.eq_ignore_ascii_case(what))
    }

    /// Whether [`Ask::Wait`] works.
    pub fn can_wait(&self) -> bool {
        self.can("IDLE")
    }

    /// Takes the bytes to send now; empty if there are none. They may hold the password: do not log them.
    pub fn send(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.out)
    }

    /// Asks for something. Then send what [`send`](Self::send) gives.
    ///
    /// # Errors
    /// If something else is not done yet, the server cannot do it, or it cannot be written. Nothing was asked then.
    pub fn ask(&mut self, ask: &Ask) -> Result<(), Fault> {
        if let Some(fault) = &self.fault {
            return Err(fault.clone());
        }
        if self.now.is_some() {
            return Err(Fault::Busy);
        }
        let mut now = Now {
            ids: Vec::new(),
            after: 0,
            reply: Reply::Done,
        };
        let commands = match ask {
            Ask::Login { user, password } => self.login(user, password)?,
            Ask::Token { user, token } => self.token(user, token)?,
            Ask::Boxes => {
                now.reply = Reply::Boxes(Vec::new());
                vec![plain("LIST \"\" \"*\"")]
            }
            Ask::Create(name) => vec![plain(&format!("CREATE {}", self.mailbox(name)?))],
            Ask::Open { name, change } => {
                now.reply = Reply::Opened(Opened {
                    change: *change,
                    ..Opened::default()
                });
                let how = if *change { "SELECT" } else { "EXAMINE" };
                vec![plain(&format!("{how} {}", self.mailbox(name)?))]
            }
            Ask::Find(find) => {
                self.news = false;
                now.after = find.after;
                now.reply = Reply::Found(Vec::new());
                vec![plain(&searched(find)?)]
            }
            Ask::Get { ids, what } => {
                now.reply = Reply::Got(Vec::new());
                now.ids = ids.clone();
                now.ids.sort_unstable();
                let body = match what {
                    What::About => "",
                    What::Head => " BODY.PEEK[HEADER]",
                    What::Whole => " BODY.PEEK[]",
                };
                let set = numbers(ids)?;
                vec![plain(&format!(
                    "UID FETCH {set} (UID FLAGS INTERNALDATE RFC822.SIZE{body})"
                ))]
            }
            Ask::Flag { ids, flag, set } => {
                if let Flag::Word(word) = flag {
                    let good = |byte: u8| {
                        byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'$' | b'.')
                    };
                    if word.is_empty() || word.len() > 100 || !word.bytes().all(good) {
                        return Err(Fault::BadAsk("flag"));
                    }
                }
                let sign = if *set { '+' } else { '-' };
                let ids = numbers(ids)?;
                vec![plain(&format!(
                    "UID STORE {ids} {sign}FLAGS.SILENT ({})",
                    flag.written()
                ))]
            }
            Ask::Copy { ids, to } => {
                vec![plain(&format!(
                    "UID COPY {} {}",
                    numbers(ids)?,
                    self.mailbox(to)?
                ))]
            }
            Ask::Move { ids, to } => {
                let (set, to) = (numbers(ids)?, self.mailbox(to)?);
                if self.can("MOVE") || self.can("IMAP4REV2") {
                    vec![plain(&format!("UID MOVE {set} {to}"))]
                } else {
                    let mut all = vec![plain(&format!("UID COPY {set} {to}"))];
                    all.extend(self.delete(&set, &mut now));
                    all
                }
            }
            Ask::Delete { ids } => {
                let set = numbers(ids)?;
                self.delete(&set, &mut now)
            }
            Ask::Wait => {
                if !self.can_wait() {
                    return Err(Fault::Missing("IDLE"));
                }
                vec![Command {
                    pieces: VecDeque::from([b"IDLE\r\n".to_vec()]),
                    kind: Kind::Idle,
                }]
            }
            Ask::Nothing => vec![plain("NOOP")],
            Ask::Logout => vec![Command {
                kind: Kind::Leave,
                ..plain("LOGOUT")
            }],
        };
        self.now = Some(now);
        self.commands = commands.into();
        self.lines.begin();
        self.next();
        Ok(())
    }

    /// Ends [`Ask::Wait`]. Send what [`send`](Self::send) gives, and go on until [`Step::Done`].
    pub fn wake(&mut self) {
        if self.doing(Kind::Idle) && !self.woken {
            self.woken = true;
            // Before the server has said that it waits, it would not understand this.
            if self.idle {
                self.out.extend_from_slice(b"DONE\r\n");
            }
        }
    }

    /// Takes what came, in whatever pieces it came.
    ///
    /// # Errors
    /// If the session cannot go on. Every later call gives the same.
    pub fn take(&mut self, came: &[u8]) -> Result<Step, Fault> {
        if let Some(fault) = &self.fault {
            return Err(fault.clone());
        }
        let step = self.lines.feed(came).and_then(|()| self.go());
        if let Err(fault) = &step {
            self.fault = Some(fault.clone());
        }
        step
    }

    fn doing(&self, kind: Kind) -> bool {
        self.commands.front().is_some_and(|one| one.kind == kind)
    }

    /// A server of the new kind only (RFC 9051) writes names as they are and answers a search with `ESEARCH`.
    fn only_new(&self) -> bool {
        self.can("IMAP4REV2") && !self.can("IMAP4REV1")
    }

    /// The name of a mailbox as it goes over the line.
    fn mailbox(&self, name: &str) -> Result<String, Fault> {
        if name.is_empty() || name.len() > 1000 || name.contains(|c: char| c.is_control()) {
            return Err(Fault::BadAsk("name"));
        }
        Ok(if self.only_new() {
            quoted(name)
        } else {
            quoted(&names::written(name))
        })
    }

    fn go(&mut self) -> Result<Step, Fault> {
        while let Some(line) = self.lines.next()? {
            if let Some(step) = self.line(line)? {
                return Ok(step);
            }
        }
        if !self.out.is_empty() {
            return Ok(Step::Send);
        }
        if self.news && self.doing(Kind::Idle) && !self.woken {
            self.news = false;
            return Ok(Step::News);
        }
        Ok(Step::More)
    }

    /// Puts the command that is first now on its way.
    fn next(&mut self) {
        while let Some(command) = self.commands.front_mut() {
            let idle = match command.kind {
                Kind::Abilities => self.told,
                Kind::Name => !self.can.iter().any(|one| one == "ID"),
                _ => false,
            };
            if idle {
                self.commands.pop_front();
                continue;
            }
            self.told = false;
            self.number += 1;
            self.out
                .extend_from_slice(format!("a{} ", self.number).as_bytes());
            if let Some(piece) = command.pieces.pop_front() {
                self.out.extend_from_slice(&piece);
            }
            return;
        }
    }

    fn login(&self, user: &str, password: &Secret) -> Result<Vec<Command>, Fault> {
        let password = &password.0;
        for (what, text) in [("user", user), ("password", password.as_str())] {
            if text.contains(['\0', '\r', '\n']) {
                return Err(Fault::BadAsk(what));
            }
        }
        let first = if self.can("AUTH=PLAIN") {
            self.sasl("PLAIN", &format!("\0{user}\0{password}"), Kind::Plain)
        } else if self.can("LOGINDISABLED") {
            return Err(Fault::Missing("LOGIN"));
        } else {
            let mut pieces = VecDeque::from([b"LOGIN ".to_vec()]);
            for (text, end) in [(user, " "), (password.as_str(), "\r\n")] {
                let plain = text.is_ascii() && !text.contains(|c: char| c.is_ascii_control());
                let mut piece = Vec::new();
                if plain {
                    piece.extend_from_slice(quoted(text).as_bytes());
                } else {
                    // Any letters may stand in a literal; the server is asked first.
                    if let Some(last) = pieces.back_mut() {
                        last.extend_from_slice(format!("{{{}}}\r\n", text.len()).as_bytes());
                    }
                    pieces.push_back(Vec::new());
                    piece.extend_from_slice(text.as_bytes());
                }
                piece.extend_from_slice(end.as_bytes());
                if let Some(last) = pieces.back_mut() {
                    last.extend_from_slice(&piece);
                }
            }
            Command {
                pieces,
                kind: Kind::Plain,
            }
        };
        Ok(logged_in(first))
    }

    fn token(&self, user: &str, token: &Secret) -> Result<Vec<Command>, Fault> {
        let token = &token.0;
        for (what, text) in [("user", user), ("token", token.as_str())] {
            if text.contains(|c: char| c.is_control()) {
                return Err(Fault::BadAsk(what));
            }
        }
        let first = if self.can("AUTH=XOAUTH2") {
            let said = format!("user={user}\u{1}auth=Bearer {token}\u{1}\u{1}");
            self.sasl("XOAUTH2", &said, Kind::Token)
        } else if self.can("AUTH=OAUTHBEARER") {
            // RFC 7628; `,` and `=` stand for something in a name.
            let user = user.replace('=', "=3D").replace(',', "=2C");
            let said = format!("n,a={user},\u{1}auth=Bearer {token}\u{1}\u{1}");
            self.sasl("OAUTHBEARER", &said, Kind::Token)
        } else {
            return Err(Fault::Missing("XOAUTH2"));
        };
        Ok(logged_in(first))
    }

    /// RFC 9051, 6.2.2; what is said goes with the command where the server allows it.
    fn sasl(&self, how: &str, said: &str, kind: Kind) -> Command {
        let said = STANDARD.encode(said);
        let pieces = if self.can("SASL-IR") || self.can("IMAP4REV2") {
            VecDeque::from([format!("AUTHENTICATE {how} {said}\r\n").into_bytes()])
        } else {
            VecDeque::from([
                format!("AUTHENTICATE {how}\r\n").into_bytes(),
                format!("{said}\r\n").into_bytes(),
            ])
        };
        Command { pieces, kind }
    }

    fn delete(&self, set: &str, now: &mut Now) -> Vec<Command> {
        let mut all = vec![plain(&format!("UID STORE {set} +FLAGS.SILENT (\\Deleted)"))];
        if self.can("UIDPLUS") || self.can("IMAP4REV2") {
            all.push(plain(&format!("UID EXPUNGE {set}")));
        } else {
            // EXPUNGE alone would also delete what others have marked.
            now.reply = Reply::Marked;
        }
        all
    }

    /// Takes one whole line of the server.
    fn line(&mut self, line: Line) -> Result<Option<Step>, Fault> {
        let (tag, rest) = line.word_at(0);
        match tag {
            b"+" => {
                self.go_on()?;
                Ok(None)
            }
            b"*" => self.untagged(&line, rest),
            tag => {
                let own = format!("a{}", self.number);
                if self.commands.is_empty() || !tag.eq_ignore_ascii_case(own.as_bytes()) {
                    return Err(Fault::Unreadable);
                }
                self.tagged(&line, rest)
            }
        }
    }

    /// The server waits for more of a command.
    fn go_on(&mut self) -> Result<(), Fault> {
        let Some(command) = self.commands.front_mut() else {
            return Err(Fault::Unreadable);
        };
        if let Some(piece) = command.pieces.pop_front() {
            self.out.extend_from_slice(&piece);
        } else if command.kind == Kind::Idle && !self.idle {
            self.idle = true;
            if self.woken {
                self.out.extend_from_slice(b"DONE\r\n");
            }
        } else if command.kind == Kind::Token {
            // It says why, in JSON, and gives the refusal after an empty line.
            self.out.extend_from_slice(b"\r\n");
        } else {
            return Err(Fault::Unreadable);
        }
        Ok(())
    }

    fn tagged(&mut self, line: &Line, rest: usize) -> Result<Option<Step>, Fault> {
        let (how, rest) = line.word_at(rest);
        let refusal = refusal(line, rest);
        let good = match how.to_ascii_uppercase().as_slice() {
            b"OK" => true,
            b"NO" | b"BAD" => false,
            _ => return Err(Fault::Unreadable),
        };
        self.said(&refusal);
        let kind = self.commands.pop_front().unwrap_or_default().kind;
        if kind == Kind::Idle {
            self.idle = false;
            self.woken = false;
        }
        if !good && kind != Kind::Name {
            self.commands.clear();
            self.now = None;
            return Ok(Some(Step::Refused(refusal)));
        }
        self.next();
        Ok(self.done())
    }

    /// What came of it, if no command is left.
    fn done(&mut self) -> Option<Step> {
        if !self.commands.is_empty() {
            return None;
        }
        let mut reply = self.now.take()?.reply;
        match &mut reply {
            Reply::Found(all) => {
                all.sort_unstable();
                all.dedup();
            }
            Reply::Got(all) => all.sort_unstable_by_key(|one| one.id),
            _ => {}
        }
        Some(Step::Done(reply))
    }

    /// Takes over what stands in the brackets of an answer.
    fn said(&mut self, words: &Refusal) {
        let Some(said) = &words.code else { return };
        let mut parts = said.split_ascii_whitespace();
        let name = parts.next().unwrap_or_default().to_ascii_uppercase();
        if name == "CAPABILITY" {
            self.can = parts.map(str::to_ascii_uppercase).take(500).collect();
            self.told = true;
            return;
        }
        let number = parts.next().and_then(|number| number.parse().ok());
        if let Some(Now {
            reply: Reply::Opened(opened),
            ..
        }) = &mut self.now
        {
            match (name.as_str(), number) {
                ("UIDVALIDITY", Some(number)) => opened.validity = number,
                ("UIDNEXT", number) => opened.next = number,
                ("READ-ONLY", _) => opened.change = false,
                _ => {}
            }
        }
    }

    fn untagged(&mut self, line: &Line, rest: usize) -> Result<Option<Step>, Fault> {
        let (first, rest) = line.word_at(rest);
        let first = first.to_ascii_uppercase();
        match first.as_slice() {
            b"OK" | b"NO" | b"BAD" | b"PREAUTH" => {
                let words = refusal(line, rest);
                self.said(&words);
                if !self.greeted {
                    self.greeted = true;
                    self.commands.push_back(Command {
                        kind: Kind::Abilities,
                        ..plain("CAPABILITY")
                    });
                    self.next();
                    return Ok(self.done());
                }
            }
            b"BYE" => {
                // It says so before it confirms that one has logged out.
                if !self.doing(Kind::Leave) {
                    return Err(Fault::Closed(refusal(line, rest).text));
                }
            }
            _ if !self.greeted => return Err(Fault::Unreadable),
            b"CAPABILITY" => {
                let all = String::from_utf8_lossy(line.after(rest)).into_owned();
                self.can = all
                    .split_ascii_whitespace()
                    .map(str::to_ascii_uppercase)
                    .take(500)
                    .collect();
                self.told = true;
            }
            b"SEARCH" => {
                if let Some(Now {
                    reply: Reply::Found(found),
                    after,
                    ..
                }) = &mut self.now
                {
                    for word in line
                        .after(rest)
                        .split(u8::is_ascii_whitespace)
                        .filter(|word| !word.is_empty())
                    {
                        // `(MODSEQ 5)` may stand at the end.
                        let Some(number) = number(word) else { break };
                        // `n:*` always gives the last one, also if it is older.
                        if number > *after {
                            found.push(number);
                        }
                    }
                }
            }
            b"ESEARCH" => {
                if let Some(Now {
                    reply: Reply::Found(found),
                    after,
                    ..
                }) = &mut self.now
                {
                    // `(TAG "a5") UID ALL 1:3,7`, without ALL if there is none.
                    let items = line.items(rest)?;
                    let mut items = items.iter().skip_while(
                        |item| !matches!(item, Item::Word(word) if word.eq_ignore_ascii_case(b"ALL")),
                    );
                    if items.next().is_some() {
                        let set = items.next().ok_or(Fault::Unreadable)?.text();
                        for run in set.split(',') {
                            let (from, to) = run.split_once(':').unwrap_or((run, run));
                            let from = number(from.as_bytes()).ok_or(Fault::Unreadable)?;
                            let to = number(to.as_bytes()).ok_or(Fault::Unreadable)?;
                            let (from, to) =
                                (from.min(to).max(after.saturating_add(1)), from.max(to));
                            if to >= from && to.abs_diff(from) as usize + found.len() > FOUND {
                                return Err(Fault::TooLarge);
                            }
                            found.extend(from..=to);
                        }
                    }
                }
            }
            b"LIST" => {
                let new = self.only_new();
                if let Some(Now {
                    reply: Reply::Boxes(all),
                    ..
                }) = &mut self.now
                {
                    let one = listed(&line.items(rest)?, new).ok_or(Fault::Unreadable)?;
                    if all.len() >= BOXES {
                        return Err(Fault::TooLarge);
                    }
                    all.push(one);
                }
            }
            digits if digits.first().is_some_and(u8::is_ascii_digit) => {
                let count = number(digits).ok_or(Fault::Unreadable)?;
                let (what, rest) = line.word_at(rest);
                match what.to_ascii_uppercase().as_slice() {
                    b"EXISTS" => {
                        if let Some(Now {
                            reply: Reply::Opened(opened),
                            ..
                        }) = &mut self.now
                        {
                            opened.count = count;
                        }
                        self.news = true;
                    }
                    b"EXPUNGE" => self.news |= self.doing(Kind::Idle),
                    b"FETCH" => {
                        self.news |= self.doing(Kind::Idle);
                        self.fetched(line.items(rest)?)?;
                    }
                    _ => {}
                }
            }
            // FLAGS, STATUS, ID, ENABLED, VANISHED and what else may come.
            _ => {}
        }
        Ok(None)
    }

    fn fetched(&mut self, items: Vec<Item>) -> Result<(), Fault> {
        let Some(Now {
            reply: Reply::Got(all),
            ids,
            ..
        }) = &mut self.now
        else {
            return Ok(());
        };
        let Some(Item::List(items)) = items.into_iter().next() else {
            return Err(Fault::Unreadable);
        };
        let mut one = Got {
            id: 0,
            size: 0,
            arrived: None,
            flags: Vec::new(),
            bytes: None,
        };
        let mut items = items.into_iter();
        while let (Some(name), Some(value)) = (items.next(), items.next()) {
            let name = name.text().to_ascii_uppercase();
            match name.as_str() {
                "UID" => one.id = number(value.text().as_bytes()).ok_or(Fault::Unreadable)?,
                "RFC822.SIZE" => one.size = value.text().parse().unwrap_or(0),
                "INTERNALDATE" => one.arrived = arrived(&value.text()),
                "FLAGS" => {
                    if let Item::List(flags) = value {
                        one.flags = flags
                            .iter()
                            .map(Item::text)
                            // It only says that no program has seen it before; new servers do not know it.
                            .filter(|flag| !flag.eq_ignore_ascii_case("\\Recent"))
                            .map(|flag| Flag::read(&flag))
                            .collect();
                    }
                }
                _ if name.starts_with("BODY[") => {
                    if let Item::Word(bytes) | Item::Text(bytes) = value {
                        one.bytes = Some(bytes);
                    }
                }
                _ => {}
            }
        }
        // Others may have changed something at the same time: that is no answer to this.
        if one.id == 0 || ids.binary_search(&one.id).is_err() {
            return Ok(());
        }
        match all.iter_mut().find(|known| known.id == one.id) {
            // A server may say it in several pieces.
            Some(known) => {
                known.size = known.size.max(one.size);
                known.arrived = one.arrived.or(known.arrived.take());
                if !one.flags.is_empty() {
                    known.flags = one.flags;
                }
                if one.bytes.is_some() {
                    known.bytes = one.bytes;
                }
            }
            None => all.push(one),
        }
        Ok(())
    }
}

fn plain(command: &str) -> Command {
    Command {
        pieces: VecDeque::from([format!("{command}\r\n").into_bytes()]),
        kind: Kind::Plain,
    }
}

/// What follows once somebody is known: the server may be able to do more now, and wants to know who asks.
fn logged_in(first: Command) -> Vec<Command> {
    let ability = Command {
        kind: Kind::Abilities,
        ..plain("CAPABILITY")
    };
    let name = concat!(
        "ID (\"name\" \"mail\" \"version\" \"",
        env!("CARGO_PKG_VERSION"),
        "\")"
    );
    let name = Command {
        kind: Kind::Name,
        ..plain(name)
    };
    vec![first, ability, name]
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// `1:3,7`.
fn numbers(ids: &[u32]) -> Result<String, Fault> {
    if ids.is_empty() || ids.len() > IDS || ids.contains(&0) {
        return Err(Fault::BadAsk("ids"));
    }
    let mut ids = ids.to_vec();
    ids.sort_unstable();
    ids.dedup();
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for id in ids {
        match runs.last_mut() {
            Some(run) if run.1 + 1 == id => run.1 = id,
            _ => runs.push((id, id)),
        }
    }
    let runs = runs.iter().map(|(from, to)| {
        if from == to {
            from.to_string()
        } else {
            format!("{from}:{to}")
        }
    });
    Ok(runs.collect::<Vec<_>>().join(","))
}

fn searched(find: &Find) -> Result<String, Fault> {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let mut all = String::from("UID SEARCH");
    if find.after > 0 {
        all.push_str(&format!(" UID {}:*", find.after.saturating_add(1)));
    }
    if find.unread {
        all.push_str(" UNSEEN");
    }
    if let Some(day) = find.since {
        let month = usize::try_from(day.month())
            .ok()
            .and_then(|month| MONTHS.get(month.checked_sub(1)?));
        if day.year() < 1 {
            return Err(Fault::BadAsk("since"));
        }
        all.push_str(&format!(
            " SINCE {}-{}-{:04}",
            day.day(),
            month.unwrap_or(&"Jan"),
            day.year()
        ));
    }
    if let Some(id) = &find.id {
        if id.is_empty() || id.len() > 1000 || !id.bytes().all(|byte| byte.is_ascii_graphic()) {
            return Err(Fault::BadAsk("id"));
        }
        all.push_str(&format!(
            " HEADER Message-ID {}",
            quoted(&format!("<{id}>"))
        ));
    }
    if all.len() == "UID SEARCH".len() {
        all.push_str(" ALL");
    }
    Ok(all)
}

fn number(digits: &[u8]) -> Option<u32> {
    std::str::from_utf8(digits).ok()?.parse().ok()
}

/// `[CODE more] words`.
fn refusal(line: &Line, rest: usize) -> Refusal {
    let said = String::from_utf8_lossy(line.after(rest)).into_owned();
    let said = said.trim();
    let coded = said.strip_prefix('[').and_then(|said| said.split_once(']'));
    let (code, text) = match coded {
        Some((code, text)) => (Some(code.to_owned()), text.trim()),
        None => (None, said),
    };
    let text = text
        .chars()
        .filter(|c| !c.is_control())
        .take(1000)
        .collect();
    Refusal { code, text }
}

/// `(\HasNoChildren \Sent) "/" "Sent"`.
fn listed(items: &[Item], new: bool) -> Option<Mailbox> {
    let [Item::List(flags), parted, name, ..] = items else {
        return None;
    };
    let flags: Vec<String> = flags
        .iter()
        .map(|flag| flag.text().to_lowercase())
        .collect();
    let uses = [
        "sent", "junk", "trash", "drafts", "archive", "all", "flagged",
    ];
    let is = flags
        .iter()
        .filter_map(|flag| flag.strip_prefix('\\'))
        .find(|flag| uses.contains(flag));
    let parted = match parted {
        Item::Nil => None,
        other => other.text().chars().next(),
    };
    Some(Mailbox {
        name: if new {
            name.text()
        } else {
            names::read(&name.text())
        },
        parted,
        opens: !flags
            .iter()
            .any(|flag| flag == "\\noselect" || flag == "\\nonexistent"),
        is: is.map(str::to_owned),
    })
}

/// `17-Jul-1996 02:44:25 -0700`.
fn arrived(text: &str) -> Option<ZonedDateTime> {
    let (day, rest) = text.trim().split_once('-')?;
    let (month, rest) = rest.split_once('-')?;
    let months = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let month = months
        .iter()
        .position(|one| one.eq_ignore_ascii_case(month))?
        + 1;
    let mut parts = rest.split_ascii_whitespace();
    let year = parts.next()?.parse().ok()?;
    let mut time = parts.next()?.split(':').map(str::parse::<i8>);
    let mut next = || time.next()?.ok();
    let zone: i32 = parts.next()?.parse().ok()?;
    let date = civil::Date::new(year, i8::try_from(month).ok()?, day.trim().parse().ok()?).ok()?;
    let time = civil::Time::new(next()?, next()?, next()?.min(59), 0).ok()?;
    let zone = Offset::from_seconds(zone / 100 * 3600 + zone % 100 * 60).ok()?;
    TimeZone::fixed(zone)
        .to_zoned_datetime(date.to_datetime(time))
        .ok()
}
