//! Mail that wants to harm: it is read in a time that grows with its size, or left out where a limit says so.

use std::time::Instant;

use mail::{Limits, page, read};

use super::{bytes, letter, mail, problems};

/// Reads it in all ways there are, within a time that anything quadratic at this size would miss by far.
fn all_of_it(what: &str, raw: &[u8]) {
    let begin = Instant::now();
    if let Ok(message) = read(raw, &Limits::default()) {
        message.answer();
        message.writer();
        message.conversation();
        message.checked("mx.example.com");
        message.page();
        message.report();
    }
    let spent = begin.elapsed().as_secs();
    assert!(spent < 20, "{what}: {spent} s");
}

const MANY: usize = 200_000;

#[test]
fn floods_of_one_thing() {
    let head = "From: a@example.com\r\nIn-Reply-To: <1@x>\r\n";
    let html = "Content-Type: text/html\r\n\r\n";
    for (what, one) in [
        ("words that never end", "=?"),
        ("words without an end", "=?utf-8?Q?a "),
        ("words", "=?utf-8?Q?a?= "),
        ("words of two sets", "=?utf-8?Q?a?= =?gbk?Q?a?= "),
        ("quotes", "\""),
        ("comments", "("),
        ("groups", "a:"),
        ("angles", "<"),
        ("addresses", "a@b.example, "),
        ("ids", "<a@b>"),
        ("backslashes", "\\"),
        ("semicolons", "x*0*=a;"),
        ("re", "Re: "),
    ] {
        for field in [
            "Subject",
            "To",
            "References",
            "Content-Type",
            "Content-Disposition",
            "Date",
            "Authentication-Results",
        ] {
            let raw = format!(
                "{head}{field}: mx.example.com;{}\r\n\r\nx",
                one.repeat(MANY)
            );
            all_of_it(&format!("{what} in {field}"), raw.as_bytes());
        }
    }
    for (what, one) in [
        ("lines", "\n"),
        ("quotes", "> a\nb\n"),
        ("deep quotes", ">"),
        ("dashes", "--\n"),
        ("leads", "On 3 March 2026 x\n"),
        ("labels", "From: a\n"),
        ("colons", "a:"),
        ("wrote", "wrote 2026 "),
        ("thanks", "Thanks\n"),
        ("spaces", " "),
        ("marks", "[#"),
    ] {
        let raw = format!("{head}\r\n{}", one.repeat(MANY));
        all_of_it(&format!("{what} in the text"), raw.as_bytes());
        let flowed = format!(
            "{head}Content-Type: text/plain; format=flowed\r\n\r\n{}",
            one.repeat(MANY)
        );
        all_of_it(&format!("{what} in flowed text"), flowed.as_bytes());
    }
    for (what, one) in [
        ("div", "<div>"),
        ("b", "<b>x"),
        ("closed", "<b></i>"),
        ("quotes", "<blockquote>x"),
        ("quotes that are marked", "<blockquote type=cite>x"),
        ("marks", "<div class=gmail_quote>x</div>y"),
        ("signatures", "<div class=gmail_signature>x"),
        ("tables", "<table><tr><td>x"),
        ("links", "<a href=https://a.example/>x"),
        ("pictures", "<img src=https://a.example/>"),
        ("open tags", "<a "),
        ("comments", "<!--"),
        ("lists", "<ol><li>x"),
        ("styles", "<p style='display:none;"),
        ("signs", "&amp"),
        ("lines", "<br>"),
    ] {
        let raw = format!("{head}{html}{}", one.repeat(MANY));
        all_of_it(&format!("{what} in HTML"), raw.as_bytes());
    }
}

#[test]
fn a_mark_is_sought_quickly() {
    let mark = mail::Mark::new("aaaaaaaaaaaaaaaaaaaa{}b", mail::Letters::Word).unwrap();
    let begin = Instant::now();
    letter("", &"a".repeat(2_000_000)).marks(&[mark]);
    assert!(begin.elapsed().as_secs() < 20);
}

#[test]
fn too_deep() {
    let mut raw = String::from("From: a@example.com\r\n");
    for at in 0..500 {
        raw.push_str(&format!(
            "Content-Type: multipart/mixed; boundary=b{at}\r\n\r\n--b{at}\r\n"
        ));
    }
    let message = bytes(raw.as_bytes());
    assert!(
        problems(&message)
            .iter()
            .any(|one| one.starts_with("too_deep")),
        "{:?}",
        message.problems
    );
    assert!(!message.whole());
    let raw = "From: a@example.com\r\nContent-Type: message/rfc822\r\n\r\n".repeat(500);
    let mut message = Some(&bytes(raw.as_bytes())).cloned();
    let (mut depth, mut told) = (0, false);
    while let Some(one) = message {
        depth += 1;
        told |= problems(&one).iter().any(|one| one.starts_with("too_deep"));
        message = one
            .attachments
            .first()
            .and_then(|one| one.message.as_deref().cloned());
    }
    assert!(told && depth <= 31, "{depth}");
}

#[test]
fn too_many_parts() {
    let mut raw =
        String::from("From: a@example.com\r\nContent-Type: multipart/mixed; boundary=b\r\n\r\n");
    for at in 0..50 {
        raw.push_str(&format!(
            "--b\r\nContent-Type: application/x; name=f{at}\r\n\r\n{at}\r\n"
        ));
    }
    raw.push_str("--b--\r\n");
    let limits = Limits {
        parts: 10,
        ..Limits::default()
    };
    let message = read(raw.as_bytes(), &limits).unwrap();
    assert!(message.attachments.len() < 10);
    assert_eq!(message.attachments[0].bytes, b"0");
    assert!(
        problems(&message)
            .iter()
            .any(|one| one.starts_with("too_many_parts")),
        "{:?}",
        message.problems
    );
    assert!(!message.whole());
    assert!(bytes(raw.as_bytes()).whole());
}

#[test]
fn too_much_header() {
    let limits = Limits {
        fields: 5,
        ..Limits::default()
    };
    let raw = format!("From: a@example.com\r\n{}\r\nx", "X-A: 1\r\n".repeat(20));
    let message = read(raw.as_bytes(), &limits).unwrap();
    assert_eq!(message.fields.len(), 5);
    assert_eq!(problems(&message), ["too_much_header (part 1)"]);
    let limits = Limits {
        header: 1000,
        ..Limits::default()
    };
    let raw = format!(
        "From: a@example.com\r\nX-Long: {}\r\n\r\nx",
        "a".repeat(5000)
    );
    let message = read(raw.as_bytes(), &limits).unwrap();
    assert_eq!(problems(&message), ["too_much_header (part 1)"]);
    assert_eq!(message.from[0].email, "a@example.com");
}

#[test]
fn too_much_content() {
    // Each message within counts again: small on the way, large once unpacked.
    let mut raw = format!("From: a@example.com\r\n\r\n{}", "x".repeat(10_000));
    for _ in 0..10 {
        raw = format!("From: a@example.com\r\nContent-Type: message/rfc822\r\n\r\n{raw}");
    }
    let limits = Limits {
        decoded: 50_000,
        ..Limits::default()
    };
    let message = read(raw.as_bytes(), &limits).unwrap();
    let (mut one, mut total, mut told) = (Some(&message), 0, false);
    while let Some(message) = one {
        told |= problems(message)
            .iter()
            .any(|one| one.starts_with("too_much_content"));
        total += message
            .attachments
            .iter()
            .map(|one| one.bytes.len())
            .sum::<usize>();
        one = message
            .attachments
            .first()
            .and_then(|one| one.message.as_deref());
    }
    assert!(told && total <= 50_000, "{total}");
}

#[test]
fn every_cut_and_many_spoiled_bytes() {
    let raw = "From: =?utf-8?B?5oKo?= <ann@example.com>\nSubject: Re: [#12] =?gb2312?Q?=C4=FA?=\nIn-Reply-To: <1@x>\n\
               Date: Tue, 3 Mar 2026 10:00:00 +0800\nAuthentication-Results: mx; dkim=pass header.d=example.com\n\
               Content-Type: multipart/mixed; boundary=\"m\"\n\n--m\nContent-Type: multipart/alternative; boundary=a\n\n--a\n\
               Content-Type: text/plain; charset=gbk; format=flowed\nContent-Transfer-Encoding: quoted-printable\n\n=C4=FA \n\
               On 3 Mar 2026 Bob wrote:\n> x\n--a\nContent-Type: text/html\n\n<p>a<blockquote type=cite>b &amp; <img src=\"cid:1\">\n--a--\n--m\n\
               Content-Type: message/delivery-status\n\nReporting-MTA: dns; x\n\nFinal-Recipient: rfc822; a@example.com\nStatus: 5.1.1\n--m\n\
               Content-Disposition: attachment; filename*0*=utf-8''%E6%8A; filename*1*=%A5.pdf\nContent-Transfer-Encoding: base64\n\nJVBERi0=\n--m\n\
               Content-Type: message/rfc822\n\nSubject: inner\n\nx\n--m--\n"
        .replace('\n', "\r\n");
    let raw = raw.as_bytes();
    let whole = bytes(raw);
    assert!(whole.problems.is_empty(), "{:?}", whole.problems);
    assert_eq!(whole.attachments.len(), 3);
    for end in 0..raw.len() {
        all_of_it("cut", &raw[..end]);
    }
    // Always the same numbers: xorshift.
    let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        usize::try_from(seed >> 33).unwrap()
    };
    for _ in 0..3000 {
        let mut raw = raw.to_vec();
        for _ in 0..1 + next() % 8 {
            let at = next() % raw.len();
            match next() % 3 {
                0 => raw[at] = u8::try_from(next() % 256).unwrap(),
                1 => drop(raw.remove(at)),
                _ => {
                    let to = (at + next() % 60).min(raw.len());
                    let piece = raw[at..to].to_vec();
                    let into = next() % raw.len();
                    raw.splice(into..into, piece);
                }
            }
        }
        all_of_it("spoiled", &raw);
    }
}

#[test]
fn a_subject_cannot_begin_a_field() {
    let message =
        mail("From: a@example.com\nSubject: =?utf-8?B?eA0KQmNjOiBiQGV4YW1wbGUuY29t?=\n\nx");
    assert!(!message.subject.contains(['\r', '\n']) && message.bcc.is_empty());
    assert!(
        message
            .fields
            .iter()
            .all(|one| !one.value.contains(char::is_control))
    );
}

#[test]
fn html_that_is_very_deep_keeps_its_text() {
    let page = page(&format!(
        "{}deep{}",
        "<div>".repeat(MANY),
        "</div>".repeat(MANY)
    ));
    assert_eq!(page.text.trim(), "deep");
}
