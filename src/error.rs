use std::fmt;

/// Why nothing could be read. [`Error::code`] is what programs go by. What is only damaged is no error: see
/// [`Problem`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// It is larger than [`Limits::input`](crate::Limits::input).
    TooLarge,
    /// It is no message: it has not one header field that messages have.
    NotMail,
    /// It is a file of Outlook, and the feature `outlook` is not on.
    Outlook,
    /// It begins as a file of Outlook, but cannot be read as one: what of it is damaged.
    Damaged(&'static str),
}

impl Error {
    /// What it is called: never changes once published.
    pub fn code(&self) -> &'static str {
        match self {
            Self::TooLarge => "too_large",
            Self::NotMail => "not_mail",
            Self::Outlook => "outlook",
            Self::Damaged(_) => "damaged",
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())?;
        match self {
            Self::Damaged(what) => write!(f, ": {what}"),
            Self::TooLarge | Self::NotMail | Self::Outlook => Ok(()),
        }
    }
}

impl std::error::Error for Error {}

/// Something in a message that is not as it should be. The rest was read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// What it is.
    pub what: Trouble,
    /// In which part, by its number as in [`Attachment::part`](crate::Attachment::part); empty for the message itself.
    pub part: String,
}

/// What may be wrong in a message. [`Trouble::code`] is what programs go by.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Trouble {
    /// The message ends before its parts do: it was probably cut on the way.
    CutShort,
    /// The mark between two parts is not the one the message names, or a part stands behind the last: other programs may
    /// find other parts.
    BadBoundary,
    /// Something in a header is no field (`line`), or a piece of a field is missing: other programs may read it otherwise.
    BadHeader(&'static str),
    /// Lines of a header end with a `\r` alone: other programs may find other fields.
    BadLines,
    /// Parts within parts deeper than [`Limits::depth`](crate::Limits::depth): this one was not opened.
    TooDeep,
    /// More parts than [`Limits::parts`](crate::Limits::parts): the rest was not read.
    TooManyParts,
    /// More header than [`Limits::fields`](crate::Limits::fields) or [`Limits::header`](crate::Limits::header) allow:
    /// the rest of it was left out.
    TooMuchHeader,
    /// All parts together are larger than [`Limits::decoded`](crate::Limits::decoded): this one was left empty.
    TooMuchContent,
    /// More letters than [`Limits::text`](crate::Limits::text): this one is given as a file, or out of a
    /// file of Outlook not at all.
    TooMuchText,
    /// Base64 or quoted-printable with something in it that belongs not there. The rest was read.
    BadEncoding,
    /// The bytes are packed in a way nobody knows: they are given as they are.
    UnknownEncoding(String),
    /// The text is in another character set than the message says, or it says none: which one was taken.
    OtherLetters(&'static str),
    /// Some bytes mean nothing in the character set and became U+FFFD.
    BrokenLetters,
    /// A field that may be there once is there again: which one. The first counts, addresses are taken from all.
    RepeatedField(&'static str),
    /// The date cannot be read, or is none.
    BadDate,
    /// Something in this field is no address.
    BadAddress(&'static str),
    /// It is encrypted: what it says is not here.
    Encrypted,
    /// It is packed into its signature (S/MIME): what it says is not here.
    Sealed,
    /// What it says is not in the message but elsewhere, or in several messages.
    Elsewhere,
    /// It is a `winmail.dat`, and the feature `outlook` is not on: what is in it is not here.
    Outlook,
    /// It is no letter but something else Outlook keeps, such as `IPM.Appointment`: only what letters have too was read.
    OtherItem(String),
    /// Something in a file of Outlook is damaged: what.
    Damaged(&'static str),
}

impl Trouble {
    /// What it is called: never changes once published.
    pub fn code(&self) -> &'static str {
        match self {
            Self::CutShort => "cut_short",
            Self::BadBoundary => "bad_boundary",
            Self::BadHeader(_) => "bad_header",
            Self::BadLines => "bad_lines",
            Self::TooDeep => "too_deep",
            Self::TooManyParts => "too_many_parts",
            Self::TooMuchHeader => "too_much_header",
            Self::TooMuchContent => "too_much_content",
            Self::TooMuchText => "too_much_text",
            Self::BadEncoding => "bad_encoding",
            Self::UnknownEncoding(_) => "unknown_encoding",
            Self::OtherLetters(_) => "other_letters",
            Self::BrokenLetters => "broken_letters",
            Self::RepeatedField(_) => "repeated_field",
            Self::BadDate => "bad_date",
            Self::BadAddress(_) => "bad_address",
            Self::Encrypted => "encrypted",
            Self::Sealed => "sealed",
            Self::Elsewhere => "elsewhere",
            Self::Outlook => "outlook",
            Self::OtherItem(_) => "other_item",
            Self::Damaged(_) => "damaged",
        }
    }

    /// Whether something the sender wrote is missing in what was read, or may be.
    pub fn loses(&self) -> bool {
        match self {
            Self::CutShort
            | Self::BadBoundary
            | Self::BadHeader(_)
            | Self::TooDeep
            | Self::TooManyParts
            | Self::TooMuchHeader
            | Self::TooMuchContent
            | Self::TooMuchText
            | Self::BadEncoding
            | Self::UnknownEncoding(_)
            | Self::BrokenLetters
            | Self::Encrypted
            | Self::Sealed
            | Self::Elsewhere
            | Self::Outlook
            | Self::OtherItem(_)
            | Self::Damaged(_) => true,
            Self::BadLines
            | Self::OtherLetters(_)
            | Self::RepeatedField(_)
            | Self::BadDate
            | Self::BadAddress(_) => false,
        }
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.what.code())?;
        match &self.what {
            Trouble::UnknownEncoding(what) | Trouble::OtherItem(what) => write!(f, ": {what}")?,
            Trouble::OtherLetters(what)
            | Trouble::RepeatedField(what)
            | Trouble::BadAddress(what)
            | Trouble::BadHeader(what)
            | Trouble::Damaged(what) => write!(f, ": {what}")?,
            _ => {}
        }
        if self.part.is_empty() {
            Ok(())
        } else {
            write!(f, " (part {})", self.part)
        }
    }
}
