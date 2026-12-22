//! What the library promises, seen from outside.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "a test that meets something else has failed"
)]

mod answer;
mod checked;
mod growth;
mod hostile;
#[cfg(feature = "imap")]
mod imap;
mod letters;
#[cfg(feature = "outlook")]
mod outlook;
mod page;
mod read;
mod report;
mod sort;

use mail::{Limits, Message, read};

/// Reads a message written with `\n`.
fn mail(text: &str) -> Message {
    bytes(text.replace('\n', "\r\n").as_bytes())
}

fn bytes(bytes: &[u8]) -> Message {
    read(bytes, &Limits::default()).unwrap()
}

/// A message with a text.
fn letter(head: &str, text: &str) -> Message {
    mail(&format!(
        "From: ann@example.com\n{head}Content-Type: text/plain; charset=utf-8\n\n{text}"
    ))
}

fn problems(message: &Message) -> Vec<String> {
    message.problems.iter().map(ToString::to_string).collect()
}
