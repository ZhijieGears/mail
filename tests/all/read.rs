use mail::{Error, Limits, Place, read};

use super::{bytes, mail, problems};

#[test]
fn a_simple_message() {
    // RFC 5322, appendix A.1.1.
    let message = mail(
        "From: John Doe <jdoe@machine.example>\nTo: Mary Smith <mary@example.net>\nSubject: Saying Hello\n\
         Date: Fri, 21 Nov 1997 09:55:06 -0600\nMessage-ID: <1234@local.machine.example>\n\n\
         This is a message just to say hello.\nSo, \"Hello\".\n",
    );
    assert_eq!(message.from.len(), 1);
    assert_eq!(message.from[0].name, "John Doe");
    assert_eq!(message.from[0].email, "jdoe@machine.example");
    assert_eq!(message.from[0].domain(), "machine.example");
    assert_eq!(message.to[0].email, "mary@example.net");
    assert_eq!(message.subject, "Saying Hello");
    assert_eq!(message.id.as_deref(), Some("1234@local.machine.example"));
    let date = message.date.as_ref().unwrap();
    assert_eq!(date.timestamp().to_string(), "1997-11-21T15:55:06Z");
    assert_eq!(date.offset().seconds(), -6 * 3600);
    assert_eq!(
        message.text,
        "This is a message just to say hello.\nSo, \"Hello\".\n"
    );
    assert_eq!(message.html, None);
    assert!(message.attachments.is_empty());
    assert!(message.problems.is_empty() && message.whole());
    assert_eq!(message.fields.len(), 5);
    assert_eq!(message.field("SUBJECT"), Some("Saying Hello"));
}

#[test]
fn many_addresses_and_groups() {
    // RFC 5322, appendix A.1.2 and A.1.3.
    let message = mail(
        "From: \"Joe Q. Public\" <john.q.public@example.com>\nSender: Michael Jones <mjones@machine.example>\n\
         To: Mary Smith <mary@x.test>, jdoe@example.org, Who? <one@y.test>\n\
         Cc: <boss@nil.test>, \"Giant; \\\"Big\\\" Box\" <sysservices@example.net>\n\
         Bcc: A Group:Ed Jones <joe@where.test>,John <jdoe@one.test>;\nReply-To: Undisclosed recipients:;\n\nHi\n",
    );
    assert_eq!(message.from[0].name, "Joe Q. Public");
    assert_eq!(
        message.sender.as_ref().unwrap().email,
        "mjones@machine.example"
    );
    let to: Vec<_> = message
        .to
        .iter()
        .map(|one| (one.name.as_str(), one.email.as_str()))
        .collect();
    assert_eq!(
        to,
        [
            ("Mary Smith", "mary@x.test"),
            ("", "jdoe@example.org"),
            ("Who?", "one@y.test")
        ]
    );
    assert_eq!(message.cc[0].email, "boss@nil.test");
    assert_eq!(message.cc[1].name, "Giant; \"Big\" Box");
    assert_eq!(message.bcc.len(), 2);
    assert_eq!(message.bcc[1].group.as_deref(), Some("A Group"));
    assert!(message.reply_to.is_empty());
    assert!(message.problems.is_empty(), "{:?}", message.problems);
}

#[test]
fn what_it_answers() {
    // RFC 5322, appendix A.2.
    let message = mail(
        "From: Mary Smith <mary@example.net>\nReply-To: \"Mary Smith: Personal Account\" <smith@home.example>\n\
         In-Reply-To: <1234@local.machine.example>\nReferences: <1234@local.machine.example>\n\t<3456@example.net>\n\nx\n",
    );
    assert_eq!(message.in_reply_to, ["1234@local.machine.example"]);
    assert_eq!(
        message.references,
        ["1234@local.machine.example", "3456@example.net"]
    );
    assert_eq!(message.reply_to[0].name, "Mary Smith: Personal Account");
}

#[test]
fn text_html_picture_and_file() {
    let message = mail(
        "From: ann@example.com\nMIME-Version: 1.0\nContent-Type: multipart/mixed; boundary=m\n\npreamble\n--m\n\
         Content-Type: multipart/related; boundary=r\n\n--r\nContent-Type: multipart/alternative; boundary=a\n\n--a\n\n\
         Hello\n--a\nContent-Type: text/html\n\n<p>Hello <img src=\"cid:logo@x\"></p>\n--a--\n--r\n\
         Content-Type: image/png\nContent-ID: <logo@x>\nContent-Transfer-Encoding: base64\n\niVBORw0KGgo=\n--r--\n--m\n\
         Content-Type: application/pdf; name=\"order.pdf\"\nContent-Disposition: attachment; filename=\"order.pdf\"\n\
         Content-Transfer-Encoding: base64\n\nJVBERi0=\n--m--\nepilogue\n",
    );
    assert_eq!(message.text, "Hello");
    assert_eq!(
        message.html.as_deref(),
        Some("<p>Hello <img src=\"cid:logo@x\"></p>")
    );
    let [logo, order] = message.attachments.as_slice() else {
        panic!()
    };
    // The numbers are those of IMAP: RFC 9051, 6.4.5.1.
    assert_eq!(
        (logo.part.as_str(), logo.place, logo.kind.as_str()),
        ("1.2", Place::Within, "image/png")
    );
    assert_eq!(logo.id.as_deref(), Some("logo@x"));
    assert_eq!(logo.bytes, b"\x89PNG\r\n\x1a\n");
    assert_eq!(
        (order.part.as_str(), order.place, order.name.as_str()),
        ("2", Place::File, "order.pdf")
    );
    assert_eq!(order.bytes, b"%PDF-");
    assert!(message.problems.is_empty(), "{:?}", message.problems);
}

#[test]
fn a_message_within_a_message() {
    let message = mail(
        "From: ann@example.com\nSubject: Fwd\nContent-Type: multipart/mixed; boundary=m\n\n--m\n\nSee below\n--m\n\
         Content-Type: message/rfc822\n\nFrom: bob@example.org\nSubject: Inner\nContent-Type: multipart/mixed; boundary=i\n\n\
         --i\n\ninner text\n--i\nContent-Type: text/csv; name=a.csv\nContent-Disposition: attachment\n\n1;2\n--i--\n\n--m--\n",
    );
    assert_eq!(message.text, "See below");
    let one = &message.attachments[0];
    assert_eq!(
        (one.part.as_str(), one.kind.as_str()),
        ("2", "message/rfc822")
    );
    let inner = one.message.as_ref().unwrap();
    assert_eq!(inner.subject, "Inner");
    assert_eq!(inner.text, "inner text");
    assert_eq!(inner.attachments[0].part, "2.2");
    assert_eq!(inner.attachments[0].name, "a.csv");
    assert_eq!(inner.attachments[0].bytes, b"1;2");
    // The bytes of it are a message again.
    assert_eq!(bytes(&one.bytes).subject, "Inner");
}

#[test]
fn an_invitation() {
    let message = mail(
        "From: ann@example.com\nContent-Type: multipart/alternative; boundary=a\n\n--a\n\nMeeting\n--a\n\
         Content-Type: text/calendar; charset=utf-8; method=REQUEST\n\nBEGIN:VCALENDAR\nEND:VCALENDAR\n--a--\n",
    );
    let one = &message.attachments[0];
    assert_eq!(message.text, "Meeting");
    assert_eq!(
        (one.kind.as_str(), one.place),
        ("text/calendar", Place::Alternative)
    );
    assert_eq!(one.about("Method"), Some("REQUEST"));
    assert!(one.bytes.starts_with(b"BEGIN:VCALENDAR\r\n"));
}

#[test]
fn only_html_gives_text() {
    let message = mail(
        "From: ann@example.com\nContent-Type: text/html; charset=utf-8\n\n<p>One</p><p>Two &amp; three</p>\n",
    );
    assert_eq!(message.text.trim(), "One\n\nTwo & three");
    // An empty text beside the HTML counts for nothing.
    let message = mail(
        "From: ann@example.com\nContent-Type: multipart/alternative; boundary=a\n\n--a\n\n  \n--a\n\
         Content-Type: text/html\n\n<b>Only here</b>\n--a--\n",
    );
    assert_eq!(message.text.trim(), "Only here");
}

#[test]
fn text_broken_for_the_way() {
    // RFC 3676, 4.1 and 4.2: a line that ends with a space goes on; `-- ` never does; one space is taken off.
    let text = "From: a@example.com\nContent-Type: text/plain; format=flowed\n\nOne long \nline.\n> quoted \n> on\n\
                >> deeper\n From here\n-- \nAnn\n";
    assert_eq!(
        mail(text).text,
        "One long line.\n> quoted on\n>> deeper\nFrom here\n-- \nAnn\n"
    );
    // DelSp: the space itself goes too.
    let text =
        "From: a@example.com\nContent-Type: text/plain; format=flowed; delsp=yes\n\nto \ngether\n";
    assert_eq!(mail(text).text, "together\n");
}

#[test]
fn quoted_printable() {
    // RFC 2045, 6.7.
    let message = mail(
        "From: a@example.com\nContent-Type: text/plain; charset=utf-8\nContent-Transfer-Encoding: quoted-printable\n\n\
         Now's the time =\nfor all folk to come=\n to the aid of their country. =E2=82=AC=3D1   \n",
    );
    assert_eq!(
        message.text,
        "Now's the time for all folk to come to the aid of their country. €=1\n"
    );
}

#[test]
fn uuencoded() {
    // What Python's `uu` made of "Cat\n".
    let message = mail(
        "From: a@example.com\nContent-Type: application/octet-stream; name=cat.txt\n\
         Content-Transfer-Encoding: x-uuencode\n\nbegin 644 cat.txt\n$0V%T\"@``\n`\nend\n",
    );
    assert_eq!(message.attachments[0].bytes, b"Cat\n");
}

#[test]
fn signed_and_encrypted() {
    let message = mail(
        "From: a@example.com\nContent-Type: multipart/signed; protocol=\"application/pgp-signature\"; boundary=s\n\n--s\n\n\
         I owe you 5\n--s\nContent-Type: application/pgp-signature\n\n-----BEGIN PGP SIGNATURE-----\n--s--\n",
    );
    assert_eq!(message.text, "I owe you 5");
    assert_eq!(message.attachments[0].place, Place::Signature);
    assert!(message.whole());
    let head = "From: a@example.com\nContent-Transfer-Encoding: base64\nContent-Type: application/pkcs7-mime; smime-type=";
    let message = mail(&format!("{head}enveloped-data; name=smime.p7m\n\nMIAG\n"));
    assert_eq!(problems(&message), ["encrypted (part 1)"]);
    assert!(!message.whole());
    let message = mail(&format!("{head}signed-data; name=smime.p7m\n\nMIAG\n"));
    assert_eq!(problems(&message), ["sealed (part 1)"]);
    let message = mail(&format!("{head}certs-only; name=smime.p7c\n\nMIAG\n"));
    assert!(message.whole());
    let message = mail(
        "From: a@example.com\nContent-Type: multipart/encrypted; protocol=\"application/pgp-encrypted\"; boundary=s\n\n\
         --s\nContent-Type: application/pgp-encrypted\n\nVersion: 1\n--s\nContent-Type: application/octet-stream\n\nx\n--s--\n",
    );
    assert_eq!(problems(&message)[0], "encrypted");
    let message =
        mail("From: a@example.com\nContent-Type: message/partial; id=x; number=1; total=2\n\nx\n");
    assert_eq!(problems(&message), ["elsewhere (part 1)"]);
}

#[test]
fn no_message_and_too_large() {
    let limits = Limits::default();
    for nothing in ["", "\n\n", "hello", "PK\u{3}\u{4}", "X-Thing: 1\n\nx"] {
        let error = read(nothing.as_bytes(), &limits).unwrap_err();
        assert_eq!(
            (error, error.code()),
            (Error::NotMail, "not_mail"),
            "{nothing:?}"
        );
    }
    let small = Limits {
        input: 20,
        ..limits
    };
    let error = read(b"From: a@example.com\n\nx", &small).unwrap_err();
    assert_eq!((error, error.code()), (Error::TooLarge, "too_large"));
    #[cfg(not(feature = "outlook"))]
    for begin in [
        b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1".as_slice(),
        b"\x78\x9F\x3E\x22",
    ] {
        let error = read(begin, &limits).unwrap_err();
        assert_eq!((error, error.code()), (Error::Outlook, "outlook"));
    }
    #[cfg(not(feature = "outlook"))]
    {
        let raw = "From: a@example.com\nContent-Type: application/ms-tnef; name=winmail.dat\nContent-Transfer-Encoding: base64\n\neJ8+Ig==\n";
        assert_eq!(problems(&mail(raw)), ["outlook (part 1)"]);
        assert!(!mail(raw).whole());
    }
}

#[test]
fn what_stands_before_a_message() {
    for before in [
        "\u{FEFF}",
        "\r\n\r\n",
        "From ann@example.com Tue Mar  3 10:00:00 2026\r\n",
    ] {
        let message = bytes(format!("{before}Subject: x\r\n\r\ny").as_bytes());
        assert_eq!(
            (message.subject.as_str(), message.text.as_str()),
            ("x", "y")
        );
    }
}

#[test]
fn fields_that_are_there_twice() {
    let message = mail(
        "From: a@example.com\nFrom: b@example.com\nSubject: one\nSubject: two\nDate: Fri, 21 Nov 1997 09:55:06 -0600\n\
         Date: Fri, 21 Nov 1998 09:55:06 -0600\nMessage-ID: <1@x>\nMessage-ID: <2@x>\nSender: c@example.com\nSender: d@example.com\n\nx",
    );
    assert_eq!(message.from.len(), 2);
    assert_eq!(
        (message.subject.as_str(), message.id.as_deref()),
        ("one", Some("1@x"))
    );
    assert_eq!(message.date.as_ref().unwrap().year(), 1997);
    assert_eq!(message.sender.as_ref().unwrap().email, "c@example.com");
    assert_eq!(
        problems(&message),
        [
            "repeated_field: From",
            "repeated_field: Subject",
            "repeated_field: Date",
            "repeated_field: Message-ID",
            "repeated_field: Sender"
        ]
    );
    assert_eq!(
        message.all_fields("subject").collect::<Vec<_>>(),
        ["one", "two"]
    );
}

#[test]
fn bad_dates_and_addresses() {
    let message = mail("From: Somebody\nTo: one@two@three\nDate: some day\n\nx");
    assert_eq!(
        problems(&message),
        ["bad_address: From", "bad_address: To", "bad_date"]
    );
    assert_eq!(
        (
            message.from[0].name.as_str(),
            message.from[0].email.as_str()
        ),
        ("Somebody", "")
    );
    assert_eq!(
        (message.to[0].name.as_str(), message.to[0].email.as_str()),
        ("one@two@three", "")
    );
    assert_eq!(message.date, None);
    assert!(message.whole());
    // The ways of writing a date that are old, but allowed: RFC 5322, 4.3.
    for (written, meant) in [
        (
            "Fri, 21 Nov 97 09(comment):   55  :  06 -0600",
            "1997-11-21T15:55:06Z",
        ),
        ("21 Nov 1997 09:55 GMT", "1997-11-21T09:55:00Z"),
        ("Fri, 21 Nov 1997 09:55:06 EST", "1997-11-21T14:55:06Z"),
        ("Sat, 31 Dec 2016 23:59:60 +0000", "2016-12-31T23:59:59Z"),
    ] {
        let message = mail(&format!("From: a@example.com\nDate: {written}\n\nx"));
        let date = message.date.unwrap_or_else(|| panic!("{written}"));
        assert_eq!(date.timestamp().to_string(), meant, "{written}");
    }
}

#[test]
fn names_that_must_not_be_files() {
    let name = |written: &str| {
        let message = bytes(
            format!(
                "From: a@example.com\r\nContent-Type: application/x; name=\"{written}\"\r\n\r\nx"
            )
            .as_bytes(),
        );
        let one = &message.attachments[0];
        (one.name.clone(), one.written.clone())
    };
    for (written, safe) in [
        ("../../etc/passwd", "passwd"),
        ("C:\\\\Users\\\\ann\\\\offer.doc", "offer.doc"),
        ("..", ""),
        ("a\u{202E}fdp.exe", "afdp.exe"),
        ("CON.txt", "_CON.txt"),
        ("what?.pdf", "what_.pdf"),
        ("end. . ", "end"),
        ("a.pdf          \u{A0} \u{3000}   .exe", "a.pdf .exe"),
        ("报价单.pdf", "报价单.pdf"),
    ] {
        assert_eq!(name(written).0, safe, "{written}");
    }
    assert_eq!(name("../../etc/passwd").1, "../../etc/passwd");
    let long = name(&format!("{}.pdf", "长".repeat(500))).0;
    assert!(long.len() <= 200 && long.ends_with("长.pdf"), "{long}");
}

#[test]
fn damage_is_told() {
    let cut =
        mail("From: a@example.com\nContent-Type: multipart/mixed; boundary=m\n\n--m\n\nhalf a te");
    assert_eq!(cut.text, "half a te");
    assert_eq!(problems(&cut), ["cut_short"]);
    assert!(!cut.whole());
    let message = mail(
        "From: a@example.com\nContent-Type: application/pdf; name=a\nContent-Transfer-Encoding: base64\n\nJVBE!!Ri0=\n",
    );
    assert_eq!(problems(&message), ["bad_encoding (part 1)"]);
    let message = mail(
        "From: a@example.com\nContent-Type: application/pdf; name=a\nContent-Transfer-Encoding: x-Rot\n\nabc",
    );
    assert_eq!(problems(&message), ["unknown_encoding: x-rot (part 1)"]);
    assert_eq!(message.attachments[0].bytes, b"abc");
}

/// What a message does not say as it should: other programs may find something else in it, so it is told.
#[test]
fn told_where_others_may_read_it_otherwise() {
    let head = "From: a@example.com\n";
    for (what, raw, text, told) in [
        (
            "the kind twice",
            "Content-Type: text/plain\nContent-Type: text/html\n\n<b>x</b>",
            "<b>x</b>",
            &["repeated_field: Content-Type (part 1)"][..],
        ),
        (
            "the encoding twice",
            "Content-Transfer-Encoding: 7bit\nContent-Transfer-Encoding: base64\n\nUGxl",
            "UGxl",
            &["repeated_field: Content-Transfer-Encoding (part 1)"],
        ),
        (
            "no empty line behind the header",
            "Subject: x\nPlease send five.\nThank you",
            "Please send five.\nThank you",
            &["bad_header: line (part 1)"],
        ),
        (
            "a line that went astray in the header",
            "Subject: x\nwhat is this\nContent-Type: text/html\n\n<b>y</b>",
            "y\n",
            &["bad_header: line (part 1)"],
        ),
        (
            "a part without an empty line",
            "Content-Type: multipart/mixed; boundary=b\n\n--b\nPlease send five.\n--b--",
            "Please send five.",
            &["bad_header: line (part 1)"],
        ),
        (
            "no boundary",
            "Content-Type: multipart/mixed\n\n--b\n\nPlease\n--b\n\nsend five.\n--b--",
            "Please\nsend five.",
            &["bad_boundary"],
        ),
        (
            "an empty boundary",
            "Content-Type: multipart/mixed; boundary=\"\"\n\n--b\n\nPlease\n--b--",
            "Please",
            &["bad_boundary"],
        ),
        (
            "a boundary that never comes",
            "Content-Type: multipart/mixed; boundary=b\n\n--c\n\nPlease\n--c--",
            "Please",
            &["bad_boundary"],
        ),
        (
            "no parts at all",
            "Content-Type: multipart/mixed; boundary=b\n\nPlease send five.",
            "Please send five.",
            &["bad_boundary (part 1)"],
        ),
        (
            "a part behind the last",
            "Content-Type: multipart/mixed; boundary=b\n\n--b\n\nPlease\n--b--\n--b\n\nsend five.\n--b--",
            "Please\nsend five.",
            &["bad_boundary"],
        ),
        (
            "a boundary that is only the beginning of a line",
            "Content-Type: multipart/mixed; boundary=b\n\n--b\n\nPlease\n--bc\n--b--",
            "Please\n--bc",
            &[],
        ),
        (
            "a comment before the encoding",
            "Content-Transfer-Encoding: (c) base64\n\nUGxlYXNl",
            "Please",
            &[],
        ),
        (
            "a kind of one word",
            "Content-Type: text\n\nPlease",
            "Please",
            &[],
        ),
    ] {
        let message = mail(&format!("{head}{raw}"));
        assert_eq!(message.text, text, "{what}");
        assert_eq!(problems(&message), told, "{what}");
    }
}

#[test]
fn lines_that_end_as_they_should_not() {
    let message = bytes(b"From: a@example.com\rSubject: x\r\rPlease\rsend five.");
    assert_eq!(
        (message.subject.as_str(), message.text.as_str()),
        ("x", "Please\nsend five.")
    );
    assert_eq!(problems(&message), ["bad_lines"]);
    // Some programs find a second `From` here.
    let message = bytes(b"X-A: b\rFrom: boss@bank.example\r\nFrom: a@evil.example\r\n\r\nx");
    assert_eq!(message.from.len(), 1);
    assert_eq!(problems(&message), ["bad_lines (part 1)"]);
}

#[test]
fn a_field_over_several_lines_has_one_space_there() {
    let message = mail(
        "From: a@example.com\nSubject: Please\n send\n\tfive\nMessage-ID: <long\n er@example.com>\n\
         Content-Type: image/png\nContent-Disposition: attachment; filename=\"a\n b.png\"\n\nx",
    );
    assert_eq!(message.subject, "Please send five");
    assert_eq!(message.id.as_deref(), Some("longer@example.com"));
    assert_eq!(message.attachments[0].name, "a b.png");
}

#[test]
fn a_piece_of_a_name_is_missing() {
    let name = |about: &str| {
        let message = mail(&format!(
            "From: a@example.com\nContent-Disposition: attachment; {about}\n\nx"
        ));
        (message.attachments[0].name.clone(), problems(&message))
    };
    let told = vec!["bad_header: Content-Disposition (part 1)".to_owned()];
    assert_eq!(
        name("filename*0=a; filename*2=c.pdf"),
        ("a".into(), told.clone())
    );
    assert_eq!(name("filename*2=c.pdf"), ("c.pdf".into(), told));
    assert_eq!(
        name("filename*1=b.pdf; filename*0=a"),
        ("ab.pdf".into(), vec![])
    );
    assert_eq!(
        name("filename*1=a; filename*2=.pdf"),
        ("a.pdf".into(), vec![])
    );
}

#[test]
fn damage_in_a_message_within_is_told_outside_too() {
    let message = mail(
        "From: a@example.com\nContent-Type: multipart/mixed; boundary=b\n\n--b\n\nx\n--b\nContent-Type: message/rfc822\n\n\
         From: c@example.com\nContent-Transfer-Encoding: base64\n\n!!!!\n--b--",
    );
    assert_eq!(problems(&message), ["bad_encoding (part 2.1)"]);
    assert!(!message.whole());
}

#[test]
fn a_message_within_that_is_packed() {
    // The rule forbids it, some programs do it.
    let message = mail(
        "From: a@example.com\nContent-Type: message/rfc822\nContent-Transfer-Encoding: base64\n\n\
         RnJvbTogY0BleGFtcGxlLmNvbQ0KDQpQbGVhc2U=",
    );
    let inner = message.attachments[0].message.as_ref().unwrap();
    assert_eq!(
        (inner.from[0].email.as_str(), inner.text.as_str()),
        ("c@example.com", "Please")
    );
}

#[test]
fn letters_beyond_the_limit_are_a_file() {
    let limits = Limits {
        text: 10,
        ..Limits::default()
    };
    let raw = b"From: a@example.com\r\nContent-Type: multipart/mixed; boundary=b\r\n\r\n--b\r\n\r\nPlease\r\n--b\r\n\r\nsend five.\r\n--b--";
    let message = mail::read(raw, &limits).unwrap();
    assert_eq!(message.text, "Please");
    assert_eq!(message.attachments[0].bytes, b"send five.");
    assert_eq!(problems(&message), ["too_much_text (part 2)"]);
}

#[test]
fn an_address_is_read_in_one_way_or_not_at_all() {
    let from = |written: &str| {
        let message = mail(&format!("From: {written}\n\nx"));
        let one = message.from.first().cloned().unwrap_or_default();
        (one.domain(), problems(&message))
    };
    assert_eq!(
        from("<\"boss@bank.example>\"@evil.example>"),
        ("evil.example".into(), vec![])
    );
    for written in [
        "<=?utf-8?Q?boss=40bank.example?=@evil.example>",
        "<boss@bank.example> <a@evil.example>",
        "boss@bank.example .evil.example",
        "<>",
    ] {
        assert_eq!(
            from(written),
            (String::new(), vec!["bad_address: From".into()]),
            "{written}"
        );
    }
}

#[test]
fn dates_that_are_none() {
    for written in [
        "Tue, 3 Mar 2026 10:00:00 +9999",
        // Four bytes, but not four digits.
        "Tue, 3 Mar 2026 10:00:00 +1‚",
        "Tue, 3 Mar 2026 10:00:00 +08+1",
        "Tue, 32 Mar 2026 10:00:00 +0000",
        "Tue, 3 Mar 2026 25:00:00 +0000",
        "Tue, 3 Mar 2026",
        "Tue, 3 Mar 0000 10:00:00 +0000",
    ] {
        let message = mail(&format!("From: a@example.com\nDate: {written}\n\nx"));
        assert_eq!(
            (message.date.as_ref(), problems(&message)),
            (None, vec!["bad_date".into()]),
            "{written}"
        );
    }
    // By no rule, but nobody can take them for something else.
    for written in [
        "3 March 2026 10:00:00 +0800",
        "2026-03-03T10:00:00+08:00",
        "Tue Mar 3 10:00:00 2026 +0800",
        "Tue, 3 Mar 2026 10:00:00 GMT+0800",
    ] {
        let message = mail(&format!("From: a@example.com\nDate: {written}\n\nx"));
        let date = message.date.unwrap_or_else(|| panic!("{written}"));
        assert_eq!(
            date.timestamp().to_string(),
            "2026-03-03T02:00:00Z",
            "{written}"
        );
    }
}
