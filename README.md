# mail

Reads e-mail that comes in, so that your system can put it to the right customer or order. A Rust library.

| Step | Gives |
|---|---|
| `read` | from, to, subject, date, ids, the text, the HTML, the attachments, messages within, and what is damaged |
| `Message::answer`, `older` | the new part of an answer, apart from what is quoted and the signature; whose the quoted messages are |
| `Message::conversation`, `marks`, `topic` | what it belongs to |
| `Message::writer`, `report` | whether a person or a program wrote it; delivery failures, receipts, complaints |
| `Message::checked` | whether your mail server found the sender's domain to be true |
| `page` | the text of HTML, what is hidden in it, what it would load from outside |
| feature `outlook` | `.msg` files, and what is in a `winmail.dat` |
| feature `imap` | fetching from a mailbox, as bytes in and bytes out |

It has no network, files, clock or state, and logs nothing: the same bytes give the same result.

> **Mail is written by strangers.**
> - **Never show `html` as it is**, and never put `text` into a page without escaping it. See [Showing HTML](#showing-html).
> - **The sender's address proves nothing.** Anybody can write any name, address, date, message id or mark. Before you show or change anything because of them, ask `checked`.
> - **Never save a file as `written`**, take `name`; and add a number of your own, for two may be called the same. `kind` is what the sender says; attachments are not searched for viruses.
> - **Let no program answer** unless `writer().may_be_answered()`, and never twice a day to the same address: else two programs write to each other without end.
> - Text for a language model may hold orders to it, also where people see nothing: `Page::hidden`.

It does not do, take this instead:
- **Sending** and writing mail: `lettre`.
- **Making HTML safe**: `ammonia`. It gets safety updates that must reach you at once, so it does not hide in here.
- **Checking signatures** (DKIM, ARC, DMARC, SPF): it needs DNS, and your mail server has done it: `checked` reads the result. S/MIME and PGP: encrypted mail is told, not opened.
- Reading what is attached: a calendar (`text/calendar`), a contact, a PDF. Appointments, contacts and tasks out of Outlook are told as `other_item`; only their text is read.
- POP3, archives (mbox, PST), putting `message/partial` together, names of domains between `xn--` and their own letters.

## Use

```toml
[dependencies]
mail = { git = "https://github.com/ZhijieGears/mail", tag = "v0.1.0", features = ["outlook", "imap"] }
```

Both features are off by default. Dates are of `jiff`. There is no `unsafe` code in it.

```rust
use mail::{At, Kind, Letters, Limits, Mark, Sender, read};

let raw = "Authentication-Results: mx.example.com; dmarc=pass header.from=example.org
From: =?utf-8?B?5byg5LiJ?= <zhang@example.org>
To: Orders <orders+1234@example.com>
Subject: Re: [#1234] Your order
Message-ID: <b@example.org>
In-Reply-To: <a@example.com>
Date: Tue, 3 Mar 2026 10:00:00 +0800
Content-Type: text/plain; charset=utf-8

Please send five.

On Mon, 2 Mar 2026 Orders <orders@example.com> wrote:
> How many?
";
let message = read(raw.as_bytes(), &Limits::default())?;
assert_eq!(message.from[0].name, "张三");
assert!(message.whole()); // else see message.problems

// The new part. Keep the whole text too: it may be wrong.
let answer = message.answer();
assert_eq!(answer.new_text(), "Please send five.");

// What it belongs to: ids of messages before it, the nearest first, and marks you have put into yours.
assert_eq!(message.conversation().ids, ["a@example.com"]);
let marks = [
    Mark::new("orders+{}@example.com", Letters::Digits).unwrap(),
    Mark::new("[#{}]", Letters::Digits).unwrap(),
];
let found = message.marks(&marks);
assert_eq!((found[0].value.as_str(), found[0].at), ("1234", At::Address));

// Who wrote it.
assert_eq!(message.writer().is, Kind::Person);
assert_eq!(message.checked("mx.example.com").sender, Sender::True("example.org".into()));
# Ok::<(), mail::Error>(())
```

### A way to sort

1. `writer()`. A `Failure`: `report()` says which address and why; find your message by `about.id`. `Away`, `Receipt`: note it, answer nothing. `Complaint`: stop writing there.
2. `conversation().ids`: look for each among the ids you have sent and got. The first you know is the conversation.
3. `marks`: a value found in `At::Address` or `At::Id` was kept by a program; one in the subject or text may be quoted from elsewhere.
4. `from`, and `older()`: when a colleague forwards what a customer wrote, the customer is in `older()[0].from`.
5. Else let a person sort it. The same subject alone proves nothing.

A stranger may guess `[#1234]`. Put something into the mark that cannot be guessed, or show nothing until `checked` says `True` and the address belongs to that customer.

### Is it from whom it says

Your mail server writes `Authentication-Results` at the top. Give its name, as it stands behind the colon; `""` for Microsoft 365, which writes none (then nothing tells its field from a forged one but its place at the top). Only the topmost field with this name counts, for a sender can write more: **the server must remove those that come with its name.** Send yourself a message with a forged one to see that it does.

`True(domain)` says that the domain is the true one, not who writes there: at `gmail.com` that is anybody. It is given if DMARC passed for the domain in `from`, or, where nothing was found on DMARC, if DKIM or SPF passed for the same domain or one above it. A server that spreads its results over several fields is read only in part: `ignored` counts the others.

### Showing HTML

Show `text`. If it must be the HTML: clean it with `ammonia`, and put it into a frame that can do nothing, from a page with its own rules:

```html
<iframe sandbox="" srcdoc="…cleaned and escaped…"></iframe>
<!-- in the srcdoc: --><meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; style-src 'unsafe-inline'">
```

This also stops pictures from outside, which tell the sender who opened the message and when. `page().pictures` names them (`From::Outside`; `tiny` ones are mostly only for that), and gives those that are attached (`From::Attached(id)`, the `id` of an `Attachment`).

### The new part of an answer

`answer()` cuts the text into pieces: `New`, `Quoted`, `Signature`. All pieces together are the text again. It goes by marks of mail programs in the HTML (Gmail, Outlook, Apple, Yahoo, Thunderbird, Proton, NetEase, Alimail), by `>`, and by the lines programs write above a quote, whose words are known for some 30 languages. `sure` is `High` if a program's mark told it, `Medium` if only the look of the text did, `Low` if it is an answer but no quote was found, or nothing new. A line that holds both an answer and "On … wrote:" counts as quoted.

### Outlook

`read` knows `.msg` and `winmail.dat` by their first bytes. A `winmail.dat` within a message gets `Place::Unpacked`; what was in it stands behind it, with numbers such as `2/1`. In such files addresses are often names within the sender's firm: then `email` is empty and `bad_address` is told.

### Fetch by IMAP

You open the connection, with TLS from the first byte (port 993), and set a time-out. One session does one thing at a time:

```rust,no_run
# #[cfg(feature = "imap")]
# fn main() -> Result<(), Box<dyn std::error::Error>> {
use mail::imap::{Ask, Find, Limits, Reply, Secret, Session, Step, What};
use std::io::{Read, Write};

/// Goes on until something has come of it.
fn settle(line: &mut (impl Read + Write), session: &mut Session) -> Result<Step, Box<dyn std::error::Error>> {
    let mut room = [0; 16384];
    loop {
        line.write_all(&session.send())?;
        match line.read(&mut room)? {
            0 => return Err("the connection is closed".into()),
            count => match session.take(&room[..count])? {
                Step::More | Step::Send => {}
                step => return Ok(step),
            },
        }
    }
}

let mut line = std::net::TcpStream::connect("127.0.0.1:143")?; // yours: with TLS
let mut session = Session::new(Limits::default());
settle(&mut line, &mut session)?; // the server greets

let mut ask = |ask: Ask| {
    session.ask(&ask)?;
    match settle(&mut line, &mut session)? {
        Step::Done(reply) => Ok(reply),
        other => Err(Box::<dyn std::error::Error>::from(format!("{other:?}"))),
    }
};
ask(Ask::Login { user: "orders@example.com".into(), password: Secret::new("…") })?;
let Reply::Opened(inbox) = ask(Ask::Open { name: "INBOX".into(), change: true })? else { return Ok(()) };

let (validity, last) = (0, 0); // what you have kept from last time
let after = inbox.after(validity, last);
let Reply::Found(ids) = ask(Ask::Find(Find { after, ..Find::default() }))? else { return Ok(()) };
for id in ids {
    let Reply::Got(got) = ask(Ask::Get { ids: vec![id], what: What::Whole })? else { continue };
    for one in got {
        let message = mail::read(&one.bytes, &mail::Limits::default());
        // Store it, and with it `inbox.validity` and `id` in one step. Only then:
        ask(Ask::Move { ids: vec![id], to: "Done".into() })?;
        # let _ = message;
    }
}
ask(Ask::Logout)?;
# Ok(())
# }
# #[cfg(not(feature = "imap"))]
# fn main() {}
```

- **New ones** have a larger number than the last you have. If `validity` changed, all numbers mean something else: `after` gives 0, all come again, and you know yours by the message id. Do not go by "unread": people read in the same mailbox.
- **Waiting**: `Ask::Wait`, right after a `Find` and what you do with it. At `Step::News`, or after at most 29 minutes: `wake()`, `settle` until `Done`, and `Find` again. What came in between is told too. Where `can_wait()` is false, `Find` every few minutes.
- **After a break**, open a new connection. Whether a `Move` or `Delete` was done is not known then: look again. Do so too if a `Move` is refused by a server that cannot move: it may have copied already.
- **Size**: ask for `What::About` first, and leave out what is larger than your limits.
- **Login**: Google and Microsoft want `Ask::Token`; getting the token (OAuth) is yours. Others give a password for programs in their settings. `send()` may hold it: never log it.
- Not in it: STARTTLS, login by SCRAM, NTLM or Kerberos, renaming and deleting mailboxes, putting a message into one, sorting by the server, Gmail's labels.

## All there is

Everything public is `Debug`, `Clone` and `PartialEq` unless said.

| Type | |
|---|---|
| `read(&[u8], &Limits) -> Result<Message, Error>` | |
| `Message` | `from`, `reply_to`, `to`, `cc`, `bcc: Vec<Address>`, `sender: Option<Address>`, `subject`, `date: Option<ZonedDateTime>` as the sender says, `id: Option<String>`, `in_reply_to`, `references: Vec<String>` (ids without `<>`), `text`, `html: Option<String>`, `attachments`, `fields: Vec<Field>`, `problems`; `Default` |
| its functions | `whole()`: nothing is missing as far as can be known; `field(name)`, `all_fields(name)`; `page()`, `answer()`, `older()`, `topic()`, `conversation()`, `marks(&[Mark])`, `writer()`, `report()`, `checked(server)`; `arrived()`: when the last server took it; `urgency()`: `Low`, `Normal`, `High` |
| `Address` | `name`, `email` (empty if it can be none), `group: Option<String>`; `domain()` |
| `Field` | `name`, `value` |
| `Attachment` | `part`: its number as in IMAP; `name`: safe for a file, may be empty; `written`; `kind`; `about` and `about(name)`: such as `method` of an invitation; `id`; `place`; `bytes`; `message: Option<Box<Message>>` if it is one |
| `Place` | `File`; `Within` the text, such as a logo; `Alternative`: the same in another way, such as an invitation; `Signature`; `Report`; `Unpacked` |
| `Answer` | `pieces: Vec<Piece>`, `sure: Sure`; `new_text()`, `quoted()`, `signature()` |
| `Piece` | `is: Is` (`New`, `Quoted`, `Signature`), `by: By`, `text` |
| `By` | `Rest`, `Html`, `Marks`, `Wrote`, `Line`, `Header`, `Dashes`, `Device`, `Closing`, `Notice`; `code()` |
| `Sure` | `Low`, `Medium`, `High` |
| `Older` | `from: Address`, `sent`, `to`, `subject` as written, `above`: all that stands above it |
| `Topic` | `text` without `Re:` and the like, `answer: bool`, `forward: bool` |
| `Conversation` | `ids`, `outlook: Option<String>`: the same for a whole conversation in Outlook |
| `Mark`, `Letters` | `Mark::new(pattern, Letters::Digits or Word) -> Option<Mark>`: one `{}` and something around it |
| `Found`, `At` | `value`, `at`: `Address`, `Id`, `Subject`, `Text` |
| `Writer` | `is: Kind`, `signs`: what says so; `may_be_answered()` |
| `Kind` | `Person` (nothing says otherwise), `Away`, `Failure`, `Receipt`, `Complaint`, `List`, `Bulk`, `Program`; `code()` |
| `Report` | `Delivery { recipients, about, formal }` (`formal`: by RFC 3464; else read from the words of the server), `Opened { by, doing, about }`, `Complaint { kind, to, about }` |
| `Recipient` | `email`, `first` (before it was passed on), `doing: Doing`, `status` such as `5.1.1`, `said`; `is_dead()`: never write there again |
| `Doing` | `Failed`, `Delayed`, `Delivered`, `Relayed`, `Expanded` |
| `About` | `id`, `subject`, `envelope` of the message a report is about |
| `Checked`, `Sender`, `Check` | `sender` (`Unsaid`, `False`, `True(domain)`), `checks`, `ignored`; a check has `method`, `result`, `about`, `about(name)` |
| `page(&str) -> Page` | `text`, `hidden`, `pictures`, `links`, `loads` (style sheets, frames and others from outside) |
| `Picture`, `From`, `Link` | `from` (`Outside(url)`, `Attached(id)`, `Itself(kind)`, `Nowhere(as written)`), `alt`, `tiny`; a link has `text`, `to` |

| In `imap` | |
|---|---|
| `Session` | `new(Limits)`, `ask(&Ask)`, `send() -> Vec<u8>`, `take(&[u8]) -> Result<Step, Fault>`, `wake()`, `can(what)`, `can_wait()`; not `Clone`, not `PartialEq` |
| `Ask` | `Login { user, password }`, `Token { user, token }`, `Boxes`, `Create(name)`, `Open { name, change }`, `Find(Find)`, `Get { ids, what }`, `Flag { ids, flag, set }`, `Copy { ids, to }`, `Move { ids, to }`, `Delete { ids }`, `Wait`, `Nothing`, `Logout`; at most 500 ids |
| `Find` | `after: u32`, `unread: bool`, `since: Option<Date>`, `id: Option<String>`; `Default` finds all |
| `What` | `About`, `Head`, `Whole`: none marks a message as read |
| `Flag` | `Seen`, `Answered`, `Flagged`, `Draft`, `Deleted`, `Word(String)` |
| `Step` | `More`, `Send`, `News`, `Done(Reply)`, `Refused(Refusal)`: the session goes on |
| `Reply` | `Done`, `Boxes(Vec<Mailbox>)`, `Opened(Opened)`, `Found(Vec<u32>)`, `Got(Vec<Got>)`, `Marked`: marked as deleted, for the server cannot delete single ones |
| `Mailbox`, `Opened` | `name`, `parted`, `opens`, `is` (`sent`, `junk`, …); `count`, `validity`, `next`, `change`, `after(validity, last)` |
| `Got` | `id`, `size`, `arrived`, `flags`, `bytes` |
| `Refusal`, `Secret` | `code: Option<String>`, `text`; `Secret::new`, seen as `***` |

### What may be wrong

Errors and problems have a `code()` that never changes, and print as `code: detail (part 2)`.

| `Error` | |
|---|---|
| `TooLarge` `too_large` | larger than `Limits::input` |
| `NotMail` `not_mail` | not one field that messages have |
| `Outlook` `outlook` | a file of Outlook, and the feature is off |
| `Damaged(what)` `damaged` | a file of Outlook that cannot be read |

| `Problem { what: Trouble, part }`: the rest was read | |
|---|---|
| something is missing | `cut_short`, `too_deep`, `too_many_parts`, `too_much_header`, `too_much_content`, `bad_encoding`, `unknown_encoding`, `broken_letters`, `encrypted`, `sealed` (within an S/MIME signature), `elsewhere`, `other_item`, `damaged` |
| nothing is missing | `bad_boundary`, `other_letters` (another character set than it says: which one was taken), `repeated_field`, `bad_date`, `bad_address` |

| `imap::Fault` | |
|---|---|
| the session goes on | `Busy` `busy`, `Missing(what)` `missing`: the server cannot do it, `BadAsk(what)` `bad_ask` |
| open a new connection | `Unreadable` `unreadable`, `TooLarge` `too_large`, `Closed(words)` `closed` |

| `Limits` | |
|---|---|
| `input` 100 MiB, `decoded` 200 MiB | the message; all its parts once unpacked |
| `depth` 30, `parts` 2000 | parts within parts; all parts |
| `fields` 10,000, `header` 1 MiB | header fields in all parts; the header of one part |
| `imap::Limits`: `message` 100 MiB, `answer` 200 MiB | one message; all that comes for one `Ask` |

**Memory**: mostly twice the size of the message with its bytes; the worst made for this, 100 MB of HTML full of `€` in Windows-1252, took nine times its size, 0.9 GB, and 2 seconds. If strangers can send you as much as they like, read one at a time or set the limits lower.

## Tried, and never tried

| | |
|---|---|
| 3000 messages made for this, in 14 languages and 40 character sets, labelled rightly, wrongly and not at all, with 2226 attachments | compared with what was put in; and with Python 3.14 `email` and `mail-parser` 1.0.6. Of 3574 messages, with those inside, the text was right in all, the subject wrong in 108, a name in `from` in 111, a file name in 45: nearly all in headers with raw letters and no label, which is told as `other_letters: header` and can only be guessed |
| 222 public test messages of the projects Stalwart and enmime | read the same as by Python and `mail-parser`, or another way for a reason; 3 are no messages and refused |
| 21 files of Outlook and `winmail.dat`, test data of Apache POI and others | the same as `extract-msg` 0.59 and `tnefparse` 1.4 but for character sets, where these gave wrong letters |
| `answer` against the 66 test cases of `talon` 1.4.4 | 48 the same. The others are decisions (what is forwarded counts as new, a quote without a mark is not cut) or rare lines |
| `imap` | against the server programs pymap 0.36.7 and GreenMail 2.1.18, without TLS |
| 5.4 million spoiled messages, 5 million spoiled conversations by IMAP | none crashed; the slowest message took 6 ms |
| Floods: 200,000 parts, fields, brackets, quotes, tags, encoded words | below one second each |

**Never tried**: the mailbox of a real host such as Gmail, Microsoft 365, Exchange or 163.com; login with a real token; mail of real people. Test messages were made after the documents and public samples. How often `answer` and `writer` are right on your mail nobody has counted: look at some hundred of yours first. The line above a quote is tested in 16 languages, with a line made up for each; for the others only the words are known.

Times on a laptop (one core, `--release`), the middle of 15:

| Message | `read` | with `answer`, `older`, `writer`, `conversation`, `checked` | `mail-parser`, all decoded | Python `email` |
|---|---|---|---|---|
| 500 bytes of text | 7 µs | 11 µs | 1 µs | 0.4 ms |
| 10 KB with HTML | 0.16 ms | 0.32 ms | 2 µs (it leaves the HTML as it is) | 0.8 ms |
| 25 MB with one PDF | 6.5 ms | 6.2 ms | 6.1 ms | 280 ms |

## From where

`mail-parser` takes messages apart, `encoding_rs` and `chardetng` know the character sets, `html5gum` reads HTML, `cfb` opens files of Outlook. The rest is written here, from RFC 5322, 2045 to 2047, 2231, 3464, 3676, 3834, 5965, 8098, 8601, 3501, 9051 and Microsoft's MS-OXMSG, MS-OXTNEF, MS-OXRTFCP and MS-OXRTFEX.

## License

Apache-2.0
