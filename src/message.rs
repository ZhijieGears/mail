//! What a message is once it is read.

use jiff::ZonedDateTime;

use crate::error::{Problem, Trouble};
use crate::html::{self, Page};

/// A message. All fields can be read and changed; nothing of it needs the bytes it came from any more.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Message {
    /// Who it says it is from. Mostly one. **Anybody can write anything here**: see [`Message::checked`].
    pub from: Vec<Address>,
    /// Who sent it for them, if it says so.
    pub sender: Option<Address>,
    /// Where an answer should go, if not to `from`.
    pub reply_to: Vec<Address>,
    /// To whom.
    pub to: Vec<Address>,
    /// To whom as a copy.
    pub cc: Vec<Address>,
    /// To whom as a copy the others do not know of. Mostly it is removed on the way.
    pub bcc: Vec<Address>,
    /// The subject on one line; empty if there is none.
    pub subject: String,
    /// When the sender says it was written, with the offset from UTC there.
    pub date: Option<ZonedDateTime>,
    /// Its message id without `<` and `>`.
    pub id: Option<String>,
    /// The ids of the messages it answers.
    pub in_reply_to: Vec<String>,
    /// The ids of the conversation before it, the oldest first.
    pub references: Vec<String>,
    /// What it says as text, with `\n` at the ends of lines. Of parts that are only there as HTML it is made as
    /// [`page`](crate::page) does.
    pub text: String,
    /// The parts written as HTML, one after the other. **Never show it as it is.**
    pub html: Option<String>,
    /// Everything else, in its order.
    pub attachments: Vec<Attachment>,
    /// All header fields in their order. A file of Outlook has them only for what came by the Internet.
    pub fields: Vec<Field>,
    /// What is not as it should be.
    pub problems: Vec<Problem>,
}

/// An address with its name.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Address {
    /// The name, empty if there is none. Some write a false address here, for many programs show nothing else.
    pub name: String,
    /// The address, such as `ann@example.com`, as it is written. Empty if there is none that can be one.
    pub email: String,
    /// The name of the group it stands in, if it stands in one: at most 100 letters of it.
    pub group: Option<String>,
}

impl Address {
    /// What stands behind the `@`, in small letters. Empty if there is none.
    pub fn domain(&self) -> String {
        let domain = self.email.rsplit_once('@').map(|two| two.1);
        domain.unwrap_or_default().to_ascii_lowercase()
    }
}

/// A header field.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Field {
    /// Its name as written.
    pub name: String,
    /// What it says, on one line and with its letters read.
    pub value: String,
}

/// Something in a message beside its text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Attachment {
    /// Its number as IMAP counts parts: `2`, `2.1`. What is unpacked from a `winmail.dat` has a `/` in it: `3/1`.
    pub part: String,
    /// A name that can be used for a file: without a path, without letters that are not seen or not allowed. Empty if
    /// it has none.
    pub name: String,
    /// The name as the message has it. **Never use it for a file.**
    pub written: String,
    /// What the sender says it is, such as `application/pdf`. It need not be true.
    pub kind: String,
    /// What the message says besides about its kind, such as `method` of a calendar invitation or `charset`.
    pub about: Vec<(String, String)>,
    /// Its content id without `<` and `>`: how the HTML names it.
    pub id: Option<String>,
    /// What it is there for.
    pub place: Place,
    /// What is in it.
    pub bytes: Vec<u8>,
    /// What it says, if it is itself a message.
    pub message: Option<Box<Message>>,
}

impl Attachment {
    /// What the message says about its kind under this name.
    pub fn about(&self, name: &str) -> Option<&str> {
        self.about
            .iter()
            .find(|one| one.0.eq_ignore_ascii_case(name))
            .map(|one| one.1.as_str())
    }
}

/// What an attachment is there for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Place {
    /// The sender attached it.
    #[default]
    File,
    /// It is shown within the text: the HTML names it, or it is a picture that says so. Often a logo; with some programs
    /// also a photo that somebody put into the text.
    Within,
    /// It says the same as the text in another way: an invitation as `text/calendar`, a page for AMP.
    Alternative,
    /// The signature of the message, for S/MIME or PGP.
    Signature,
    /// A report for programs: what [`Message::report`] reads.
    Report,
    /// A `winmail.dat`: what was in it stands behind it, each on its own.
    Unpacked,
}

impl Message {
    /// Whether all was read that the sender wrote, as far as can be known.
    pub fn whole(&self) -> bool {
        !self.problems.iter().any(|problem| problem.what.loses())
    }

    /// The first header field with this name; large and small letters are the same.
    pub fn field(&self, name: &str) -> Option<&str> {
        let mut all = self.fields.iter();
        let found = all.find(|field| field.name.eq_ignore_ascii_case(name))?;
        Some(&found.value)
    }

    /// All header fields with this name, from top to bottom.
    pub fn all_fields<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> {
        self.fields
            .iter()
            .filter(move |field| field.name.eq_ignore_ascii_case(name))
            .map(|field| field.value.as_str())
    }

    /// What is in its HTML, if it has some: hidden text, pictures from outside, links.
    pub fn page(&self) -> Option<Page> {
        self.html.as_deref().map(html::page)
    }

    pub(crate) fn tell(&mut self, what: Trouble, part: &str) {
        // The same again tells nothing new, and nobody reads thousands.
        if self.problems.len() < 200
            && !self
                .problems
                .iter()
                .any(|problem| problem.what == what && problem.part == part)
        {
            self.problems.push(Problem {
                what,
                part: part.to_owned(),
            });
        }
    }
}
