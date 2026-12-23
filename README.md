# mail

Reads e-mail that comes in, so that your system can put it to the right customer or order. A Rust library.

| Step | Gives |
|---|---|
| `read` | from, to, subject, date, ids, the text, the HTML, the attachments, messages within, and what is damaged |
| `Message::answer`, `older` | what is new in it, with what is passed on, apart from what is quoted and the signature; whose the older messages are |
| `Message::conversation`, `marks`, `topic` | what it belongs to |
| `Message::writer`, `report` | whether a person or a program wrote it; delivery failures, receipts, complaints |
| `Message::checked` | whether your mail server found the sender's domain to be true |
| `page` | the text of HTML, what is hidden in it, what it would load from outside |
| feature `outlook` | `.msg` files, and what is in a `winmail.dat` |
| feature `imap` | fetching from a mailbox, as bytes in and bytes out |

It has no network, files, clock or state, and logs nothing: the same bytes give the same result.

> **Mail is written by strangers.**
> - **Never show `html` as it is**, and never put `text` into a page without escaping it. See [Showing HTML](#showing-html).
> - **The sender's address proves nothing.** Anybody can write any name, address, date, message id or mark. Before you show or change anything because of them, ask `checked`: of the message your own server handed you, never of one within it, which can say anything of itself.
> - **Never save a file as `written`**, take `name`; and add a number of your own, for two may be called the same. `kind` is what the sender says; attachments are not searched for viruses.
> - **Let no program answer** unless `writer().may_be_answered()`, never to an address of your own (look at `reply_to` too), and never twice a day to the same address: else two programs write to each other without end.
> - **Always let people open the whole message.** A sender can make new words look quoted, and `text` and `html` are two texts that may say different things: `text` is the plain one, where mail programs show the HTML.
> - **Text for a language model may hold orders to it**, also where people see nothing. `Page::hidden` has what is found of that; a sender can always hide more. Names, subjects and texts may hold letters that nobody sees or that turn the direction of writing.
> - A link may lead anywhere, also to `javascript:`: open only `http:`, `https:` and `mailto:`.

It does not do, take this instead:
- **Sending** and writing mail: `lettre`.
- **Making HTML safe**: `ammonia`. It gets safety updates that must reach you at once, so it does not hide in here.
- **Checking signatures** (DKIM, ARC, DMARC, SPF): it needs DNS, and your mail server has done it: `checked` reads the result. S/MIME and PGP: encrypted mail is told, not opened.
- Reading what is attached: a calendar (`text/calendar`), a contact, a PDF. Appointments, contacts and tasks out of Outlook are told as `other_item`; only their text is read. Files that stand in the text by uuencode (`begin 644 …`) stay there.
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

// What is new. Keep the whole text too: it may be wrong.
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

1. `writer()`. A `Failure`: `report()` says which address and why. Anybody can send a false one: take an address for dead (`is_dead()`) only if `about.id` is a message of yours that went to it. `Away`, `Receipt`: note it, answer nothing. `Complaint`: stop writing there.
2. `conversation().ids`: look for each among the ids you have sent and got. The first you know is the conversation.
3. `marks`: a value found in `At::Address` (`To`, `Cc`, `Bcc`, `Delivered-To`, `X-Original-To`, `Envelope-To`, `X-Envelope-To`, `X-Forwarded-To`, `Resent-To`) or `At::Id` was kept by a program; one in the subject or text may be quoted from elsewhere.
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

### What is hidden in HTML

`page()` (`message.page()` is `None` without HTML) goes by the elements, their own styles and the simple rules of style sheets within the message (names of elements, classes, ids), as on a wide screen with light colours. `hidden` has what `display`, `visibility`, `opacity`, a size of at most 2 dots, a box of no size, a place off the page, `clip`, `scale(0)`, `filter: opacity(0)` or a colour like the one behind it hide, and what is written in the invisible "tag" letters. Where it is not sure the text counts as shown: rules such as `.a .b` or `:hover`, a picture behind the letters, letters that something else covers. `mso-hide` counts as shown, for only Outlook obeys it; and what stands in comments for Outlook (`<!--[if mso]>`) is in neither.

### What is new

`answer()` cuts the text into pieces: `New`, `Forwarded`, `Quoted`, `Signature`. All pieces together are the text again. `new_text()` is what a person has to read: `New` and `Forwarded`, for what a colleague passes on is mostly the request itself.

- An older message is `Quoted` only if this one says that it answers (`Re:`, `In-Reply-To`, `References`), and `Forwarded` if the subject begins with `Fwd:` or the line above says so. In a first message only what a program has marked is told apart, as `Forwarded`: lines such as `From: Hamburg` or `> 5 boxes` stay `New`.
- It goes by marks in the HTML (Gmail, Outlook, Apple, Yahoo, Thunderbird, Proton, NetEase, Alimail, Tutanota), by `>`, by the header that Outlook copies, and by the lines programs write above a quote: in the languages of Europe, Arabic, Hebrew, Persian, Turkish, Hindi, Thai, Vietnamese, Indonesian, Chinese, Japanese and Korean.
- `sure` is `High` if programs' marks told it, and also if nothing was cut from a message that is no answer; `Medium` if only the look of the text did (a line without marks behind it, a closing such as "Best regards"); `Low` if it is an answer and no quote was found, or nothing new.
- A line that holds both an answer and "On … wrote:" counts as quoted. So do answers written into an Outlook quote in another colour: `sure` does not tell these.

### Outlook

`read` knows `.msg` and `winmail.dat` by their first bytes. A `winmail.dat` within a message gets `Place::Unpacked`; what was in it stands behind it, with numbers such as `2/1`. In such files addresses are often names within the sender's firm: then `email` is empty and `bad_address` is told. Without the feature a `.msg` is the error `outlook`, and a `winmail.dat` an attachment with the problem `outlook`.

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
let _greeted = settle(&mut line, &mut session)?;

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
        // The server has given nothing of it: leave it there, and tell somebody.
        let Some(bytes) = one.bytes else { continue };
        let message = mail::read(&bytes, &mail::Limits::default());
        // Store `bytes`, also if `message` is an error, and with them `inbox.validity` and `id`, in one step. Only then:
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

- **New ones** have a larger number than the last you have. If `validity` changed, all numbers mean something else: `after` gives 0, all come again, and you know yours by a hash of `bytes`. Not by the message id: a stranger can use one again, and his mail or the true one would be dropped. Do not go by "unread": people read in the same mailbox.
- **Waiting**: `Ask::Wait`, right after a `Find` and what you do with it. At `Step::News`, or after at most 29 minutes: `wake()`, `settle` until `Done`, and `Find` again. What came in between is told too. Where `can_wait()` is false, `Find` every few minutes.
- **After a break**, open a new connection. Whether a `Move` or `Delete` was done is not known then: look again. Do so too if a `Move` is refused by a server that cannot move: it may have copied already.
- **Size**: ask for `What::About` first, and leave out what is larger than your limits. `fits()` says whether as many bytes came as `size` says; Exchange only estimates `size`.
- **Login**: Google and Microsoft want `Ask::Token`; getting the token (OAuth) is yours. Others give a password for programs in their settings. `send()` may hold it: never log it.
- Not in it: STARTTLS, login by SCRAM, NTLM or Kerberos, renaming and deleting mailboxes, putting a message into one, sorting by the server, Gmail's labels.

## All there is

Everything public is `Debug`, `Clone` and `PartialEq` unless said.

| Type | |
|---|---|
| `read(&[u8], &Limits) -> Result<Message, Error>` | |
| `Message` | `from`, `reply_to`, `to`, `cc`, `bcc: Vec<Address>`, `sender: Option<Address>`, `subject`, `date: Option<ZonedDateTime>` as the sender says, `id: Option<String>`, `in_reply_to`, `references: Vec<String>` (ids without `<>`), `text`, `html: Option<String>`, `attachments`, `fields: Vec<Field>`, `problems`; `Default` |
| its functions | `whole()`: nothing is missing as far as can be known; `field(name)`, `all_fields(name)`; `page() -> Option<Page>`, `answer()`, `older()`, `topic()`, `conversation()`, `marks(&[Mark])`, `writer()`, `report()`, `checked(server)`; `arrived()`: when the last server took it; `urgency()`: `Low`, `Normal`, `High` |
| `Address` | `name`, `email` (empty if it is not one by RFC 5322, told as `bad_address`), `group: Option<String>`; `domain()` |
| `Field` | `name`, `value` |
| `Attachment` | `part`: its number as in IMAP; `name`: safe for a file, may be empty; `written`; `kind`; `about` and `about(name)`: such as `method` of an invitation; `id`; `place`; `bytes`; `message: Option<Box<Message>>` if it is one |
| `Place` | `File`; `Within` the text, such as a logo; `Alternative`: the same in another way, such as an invitation; `Signature`; `Report`; `Unpacked` |
| `Answer` | `pieces: Vec<Piece>`, at most 10,000, `sure: Sure`; `new_text()`, `forwarded()`, `quoted()`, `signature()` |
| `Piece` | `is: Is` (`New`, `Forwarded`, `Quoted`, `Signature`), `by: By`, `text` |
| `By` | `Rest`, `Html`, `Marks`, `Wrote`, `Line`, `Header`, `Dashes`, `Device`, `Closing`, `Notice`; `code()` |
| `Sure` | `Low`, `Medium`, `High` |
| `Older` | `from: Address`, `sent`, `to`, `subject` as written, `above`: all that stands above it. Of "On … wrote:" only the address and `above` |
| `Topic` | `text` without `Re:` and the like, `answer: bool`, `forward: bool` |
| `Conversation` | `ids`, `outlook: Option<String>`: the same for a whole conversation in Outlook |
| `Mark`, `Letters` | `Mark::new(pattern, Letters::Digits or Word) -> Option<Mark>`: one `{}` and something around it, which is not found within a longer word or address. `Digits`: `0` to `9`; `Word`: also `A` to `Z`, `a` to `z`, `-` and `_`; at most 100 |
| `Found`, `At` | `value`, `at`: `Address`, `Id`, `Subject`, `Text` |
| `Writer` | `is: Kind`, `signs`: what says so; `may_be_answered()` |
| `Kind` | `Person` (nothing says otherwise), `Away`, `Failure`, `Receipt`, `Complaint`, `List`, `Bulk`, `Program`; `code()` |
| `Report` | `Delivery { recipients, about, formal }` (`formal`: by RFC 3464; else read from the words of the server), `Opened { by, doing, about }`, `Complaint { kind, to, about }` |
| `Recipient` | `email`, `first` (before it was passed on), `doing: Doing`, `status` such as `5.1.1`, `said`; `is_dead()`: never write there again (`5.1.1`, `5.1.2`, `5.1.3`, `5.1.6`, `5.1.10`, `5.2.1`, `5.4.4`; not `5.0.0` or `5.7.1`, whatever the words say) |
| `Doing` | `Failed`, `Delayed`, `Delivered`, `Relayed`, `Expanded` |
| `About` | `id`, `subject`, `envelope` of the message a report is about |
| `Checked`, `Sender`, `Check` | `sender` (`Unsaid`, `False`, `True(domain)`), `checks`, `ignored`; a check has `method`, `result`, `about`, `about(name)` |
| `page(&str) -> Page` | `text`, `hidden`, `pictures`, `links`, `loads` (style sheets, frames and others from outside) |
| `Picture`, `From`, `Link` | `from` (`Outside(url)`, `Attached(id)`, `Itself(kind)`, `Nowhere(as written)`), `alt`, `tiny`; a link has `text`, `to` as written |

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
| `Got` | `id`, `size`, `arrived`, `flags`, `bytes: Option<Vec<u8>>`: `None` if the server gave none; `fits()` |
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
| something is missing, or may be | `cut_short`, `bad_boundary` (parts without their mark, or behind the last), `bad_header` (a line in it is no field, or a piece of a field is missing), `too_deep`, `too_many_parts`, `too_much_header`, `too_much_content`, `too_much_text` (given as a file), `bad_encoding`, `unknown_encoding`, `broken_letters`, `encrypted`, `sealed` (within an S/MIME signature), `elsewhere`, `outlook` (a `winmail.dat`, and the feature is off), `other_item`, `damaged` |
| nothing is missing | `bad_lines` (they end with CR alone), `other_letters` (another character set than it says: which one was taken), `repeated_field` (the first counts, as in most programs; addresses are taken from all), `bad_date`, `bad_address` |

What is missing in a message within is told of the one around it too. Text before the first part and behind the last, where no part begins, is left out as the standard wants it, and not told.

| `imap::Fault` | |
|---|---|
| the session goes on | `Busy` `busy`, `Missing(what)` `missing`: the server cannot do it, `BadAsk(what)` `bad_ask` |
| open a new connection | `Unreadable` `unreadable`, `TooLarge` `too_large`, `Closed(words)` `closed` |

| `Limits` | |
|---|---|
| `input` 50 MiB, `decoded` 100 MiB | the message; all its parts once unpacked. Mail servers let through 25 to 50 MB |
| `text` 8 MiB | the letters of all texts and HTML; more is given as a file |
| `depth` 30, `parts` 2000 | parts within parts; all parts |
| `fields` 10,000, `header` 1 MiB | header fields in all parts; the header of one part |
| `imap::Limits`: `message` 50 MiB, `answer` 100 MiB | one message; all that comes for one `Ask` |

The worst of the hostile messages tried at these limits took 150 MB beside the message itself, and 1.5 s to read and ask everything of it (8 MiB of HTML in nothing but tags). An ordinary attachment takes its own size.

## Tried, and never tried

| | |
|---|---|
| Messages made for this, in 14 languages and 40 character sets, labelled rightly, wrongly and not at all, with attachments | compared with what was put in, and with Python 3.14 `email` and `mail-parser` 1.0.6. The text was right in all, the subject in 97 of 100, the name in `from` too, file names in 98: what was wrong stood nearly all in headers with raw letters and no label, which is told as `other_letters: header` and can only be guessed |
| Public test messages of the projects Stalwart and enmime; files of Outlook of Apache POI and others | read the same as by Python, `mail-parser`, `extract-msg` 0.59 and `tnefparse` 1.4, or another way for a reason |
| `answer` on 477 answers and first messages, as the known programs write them, in up to 38 languages | in 475 what is new came out as wanted (`High` 433, `Medium` 39, `Low` 3). The other two: answers in red within an Outlook quote count as quoted, with `High`; and of "Best regards, Ann" with a "PS:" below only the name is taken for the signature, with `Medium` |
| `imap` | against the server programs pymap 0.36.7 and GreenMail 2.1.18, without TLS |
| 600,000 spoiled messages, 5 million spoiled conversations by IMAP | none stops it, runs without end, or gives something else in small pieces than at once |
| Time | every function on 279 kinds of repeated pieces in 47 places of a message, one by one and 55,000 mixtures of them: it grows with the size, and never with its square |

**Never tried**: the mailbox of a real host such as Gmail, Microsoft 365, Exchange or 163.com; login with a real token; mail of real people. How often `answer` and `writer` are right on your mail nobody has counted: look at some hundred of yours first. How programs write their answers was taken from documents and public samples as far as there are any; those of QQ Mail, NetEase, Foxmail, DingTalk and Feishu are not checked against true messages.

Times on a laptop (one core, `--release`), the middle of 15:

| Message | `read` | with `answer`, `older`, `writer`, `conversation`, `checked` | `mail-parser`, all decoded | Python `email` |
|---|---|---|---|---|
| 500 bytes of text | 6 µs | 11 µs | 1 µs | 0.4 ms |
| 10 KB with HTML | 0.17 ms | 0.32 ms | 2 µs (it leaves the HTML as it is) | 0.8 ms |
| 25 MB with one PDF | 3.8 ms | 3.9 ms | 5.3 ms | 280 ms |

## From where

`encoding_rs` and `chardetng` know the character sets, `encodify` unpacks base64 and quoted-printable, `html5gum` takes HTML apart, `cfb` opens files of Outlook. The rest is written here, from the RFCs and Microsoft's open specifications.

## License

Apache-2.0
