#![cfg_attr(all(feature = "outlook", feature = "imap"), doc = include_str!("../README.md"))]
#![cfg_attr(
    not(all(feature = "outlook", feature = "imap")),
    doc = "Reads e-mail that comes in. The whole page needs all features."
)]

mod address;
mod answer;
mod checked;
mod common;
mod css;
mod date;
mod error;
mod html;
#[cfg(feature = "imap")]
pub mod imap;
mod letters;
mod look;
mod message;
mod mime;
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
