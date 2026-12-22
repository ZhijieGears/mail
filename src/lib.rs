//! Mail.

mod answer;
mod checked;
mod common;
mod error;
mod html;
#[cfg(feature = "imap")]
pub mod imap;
mod letters;
mod message;
mod name;
#[cfg(feature = "outlook")]
mod outlook;
mod pages;
mod params;
mod read;
mod report;
mod sort;
mod words;

pub use answer::{Answer, By, Is, Older, Piece, Sure};
pub use checked::{Check, Checked, Sender};
pub use error::{Error, Problem, Trouble};
pub use html::{From, Link, Page, Picture, page};
pub use message::{Address, Attachment, Field, Message, Place};
pub use read::{Limits, read};
pub use report::{About, Doing, Recipient, Report};
pub use sort::{At, Conversation, Found, Kind, Letters, Mark, Topic, Urgency, Writer};
