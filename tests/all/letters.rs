use encoding_rs::Encoding;

use super::{bytes, problems};

/// A message with these bytes as its text.
fn text(label: &str, body: &[u8]) -> mail::Message {
    let label = if label.is_empty() {
        String::new()
    } else {
        format!("; charset={label}")
    };
    let mut all =
        format!("From: a@example.com\r\nContent-Type: text/plain{label}\r\n\r\n").into_bytes();
    all.extend_from_slice(body);
    bytes(&all)
}

fn coded(set: &str, text: &str) -> Vec<u8> {
    let (bytes, _, bad) = Encoding::for_label(set.as_bytes()).unwrap().encode(text);
    assert!(!bad);
    bytes.into_owned()
}

const CHINESE: &str = "您好，订单已经发出，请查收附件中的发票。谢谢！";

#[test]
fn every_set_by_its_label() {
    for (set, words) in [
        ("gb2312", CHINESE),
        ("gbk", "镕、喆：您好，请确认订单。"),
        ("gb18030", "𠮷野家的订单㐂"),
        ("big5", "您好，請確認訂單與發票。"),
        (
            "shift_jis",
            "お世話になっております。注文書を添付いたします。",
        ),
        ("euc-jp", "お世話になっております。注文書を添付いたします。"),
        (
            "iso-2022-jp",
            "お世話になっております。注文書を添付いたします。",
        ),
        ("euc-kr", "안녕하세요, 주문서를 첨부합니다."),
        ("koi8-r", "Здравствуйте, счёт во вложении."),
        ("windows-1251", "Здравствуйте, счёт во вложении."),
        ("iso-8859-2", "Proszę potwierdzić zamówienie."),
        ("windows-1252", "Schöne Grüße – 5 €"),
        ("iso-8859-15", "Übermäßig: 5 €"),
        ("windows-1255", "שלום, ההזמנה נשלחה היום"),
        ("windows-1256", "مرحبا، تم إرسال الطلب"),
        ("windows-874", "สวัสดีครับ"),
        ("utf-8", "Đơn hàng 🎉"),
    ] {
        let message = text(set, &coded(set, words));
        assert_eq!(message.text, words, "{set}");
        assert!(message.problems.is_empty(), "{set}: {:?}", message.problems);
    }
}

#[test]
fn sets_that_no_browser_knows() {
    // Made with Python's codecs.
    for (set, body, words) in [
        ("utf-7", b"Hi Mom +Jjo-!".as_slice(), "Hi Mom ☺!"), // RFC 2152
        (
            "hz-gb-2312",
            b"This sentence is in ASCII. ~{<:Ky2;S{#,NpJ)l6HK!#~}Bye.",
            "This sentence is in ASCII. 己所不欲，勿施於人。Bye.",
        ), // RFC 1843
        ("iso-2022-kr", b"\x1b$)C\x0e>H3g\x0f!", "안녕!"),
        ("cp850", b"Sch\x94n f\x81r 5", "Schön für 5"),
        ("cp437", b"Le d\x82lai", "Le délai"),
        ("cp852", b"Prosz\xa9", "Proszę"),
        ("cp936", b"\xc4\xfa\xba\xc3", "您好"),
        ("cp950", b"\xb1\x7a\xa6\x6e", "您好"),
        ("big5_tw", b"\xb1\x7a\xa6\x6e", "您好"),
        ("eucgb2312_cn", b"\xc4\xfa\xba\xc3", "您好"),
        ("utf-32", b"\xff\xfe\0\0H\0\0\0i\0\0\0", "Hi"),
        ("utf-32be", b"\0\0\0H\0\0\0i", "Hi"),
        ("utf-16", b"\xff\xfeH\0i\0", "Hi"),
        ("utf-16be", b"`\xa8Y}", "您好"),
    ] {
        let message = text(set, body);
        assert_eq!(message.text, words, "{set}");
        assert!(message.whole(), "{set}: {:?}", message.problems);
    }
}

#[test]
fn a_label_that_is_wrong() {
    // UTF-8 called something else.
    for label in ["gb2312", "iso-8859-1", "us-ascii", "big5", "windows-1251"] {
        let message = text(label, CHINESE.as_bytes());
        assert_eq!(message.text, CHINESE, "{label}");
    }
    assert_eq!(
        problems(&text("gb2312", CHINESE.as_bytes())),
        ["other_letters: UTF-8 (part 1)"]
    );
    // GBK called something else, or nothing.
    for label in [
        "",
        "utf-8",
        "iso-8859-1",
        "us-ascii",
        "x-unknown",
        "nonsense",
    ] {
        let message = text(label, &coded("gbk", CHINESE));
        assert_eq!(message.text, CHINESE, "{label}");
        assert_eq!(
            problems(&message),
            ["other_letters: gb18030 (part 1)"],
            "{label}"
        );
        assert!(message.whole());
    }
    for (set, words) in [
        (
            "big5",
            "您好，請確認訂單與發票內容是否正確。附件為本月對帳單，謝謝您的協助。",
        ),
        (
            "shift_jis",
            "お世話になっております。注文書を添付いたします。",
        ),
        ("euc-jp", "お世話になっております。注文書を添付いたします。"),
        (
            "euc-kr",
            "안녕하세요, 주문서를 첨부합니다. 배송 날짜를 확인해 주세요.",
        ),
        (
            "windows-1251",
            "Здравствуйте, прошу подтвердить заказ и адрес доставки.",
        ),
    ] {
        assert_eq!(text("", &coded(set, words)).text, words, "{set}");
    }
    // A true label stays, though the text is odd.
    let message = text(
        "iso-8859-1",
        &coded("windows-1252", "Grüße aus Köln, Ä Ö Ü ß"),
    );
    assert_eq!(message.text, "Grüße aus Köln, Ä Ö Ü ß");
    assert!(message.problems.is_empty());
}

#[test]
fn letters_that_are_spoiled() {
    let mut body = coded("gbk", CHINESE);
    body.insert(8, 0xFF);
    let message = text("gbk", &body);
    assert!(
        message.text.contains("订单已经") || message.text.contains("发票"),
        "{}",
        message.text
    );
    assert_eq!(problems(&message), ["broken_letters (part 1)"]);
    assert!(!message.whole());
    let message = text("utf-8", b"a\0b");
    assert_eq!(message.text, "a\u{FFFD}b");
    assert_eq!(problems(&message), ["broken_letters (part 1)"]);
}

#[test]
fn encoded_words() {
    let subject = |written: &str| {
        bytes(format!("Subject: {written}\r\nFrom: a@example.com\r\n\r\nx").as_bytes()).subject
    };
    // RFC 2047, section 8.
    for (written, meant) in [
        ("=?ISO-8859-1?Q?a?=", "a"),
        ("=?ISO-8859-1?Q?a?= b", "a b"),
        ("=?ISO-8859-1?Q?a?= =?ISO-8859-1?Q?b?=", "ab"),
        ("=?ISO-8859-1?Q?a?=  =?ISO-8859-1?Q?b?=", "ab"),
        ("=?ISO-8859-1?Q?a?=\r\n    =?ISO-8859-1?Q?b?=", "ab"),
        ("=?ISO-8859-1?Q?a_b?=", "a b"),
        ("=?ISO-8859-1?Q?a?= =?ISO-8859-2?Q?_b?=", "a b"),
        (
            "=?ISO-8859-1?B?SWYgeW91IGNhbiByZWFkIHRoaXMgeW8=?=\r\n =?ISO-8859-2?B?dSB1bmRlcnN0YW5kIHRoZSBleGFtcGxlLg==?=",
            "If you can read this you understand the example.",
        ),
        // RFC 2231, 5: with a language.
        ("=?US-ASCII*EN?Q?Keith_Moore?=", "Keith Moore"),
        // A letter cut in two between words: E6 82 A8 is 您.
        ("=?utf-8?B?5g==?= =?utf-8?B?gqg=?=", "您"),
        ("=?gb2312?B?xPq6w6Os?==?gb2312?B?1cXI/Q==?=", "您好，张三"),
        // No words.
        ("=?utf-8?X?a?=", "=?utf-8?X?a?="),
        ("=? ?= 1 =? 2", "=? ?= 1 =? 2"),
        ("=?utf-8?Q?never ends", "=?utf-8?Q?never ends"),
    ] {
        assert_eq!(subject(written), meant, "{written}");
    }
    // One that would begin a field of its own does not.
    assert_eq!(
        subject("=?utf-8?Q?a=0D=0ABcc:_b@example.com?="),
        "a Bcc: b@example.com"
    );
}

#[test]
fn names_in_encoded_words() {
    // A comma or a quote within a word parts nothing: RFC 2047, 6.2.
    let message = bytes(
        b"From: =?utf-8?Q?Doe=2C_Ann_=3Cx=40example=2Eorg=3E?= <ann@example.com>, \"=?gb2312?B?1cXI/Q==?=\" <z@example.com>\r\n\r\nx",
    );
    let all: Vec<_> = message
        .from
        .iter()
        .map(|one| (one.name.as_str(), one.email.as_str()))
        .collect();
    assert_eq!(
        all,
        [
            ("Doe, Ann <x@example.org>", "ann@example.com"),
            ("张三", "z@example.com")
        ]
    );
}

#[test]
fn headers_without_a_label() {
    let mut raw = b"From: \"".to_vec();
    raw.extend(coded("gbk", "张三"));
    raw.extend(b"\" <z@example.com>\r\nSubject: ");
    raw.extend(coded("gbk", "您好，订单已经发出"));
    raw.extend(b"\r\nContent-Type: text/plain; charset=gbk\r\n\r\nx");
    let message = bytes(&raw);
    assert_eq!(
        (message.from[0].name.as_str(), message.subject.as_str()),
        ("张三", "您好，订单已经发出")
    );
    assert_eq!(problems(&message), ["other_letters: header"]);
    let message = bytes("Subject: Grüße 您好\r\n\r\nx".as_bytes());
    assert_eq!(message.subject, "Grüße 您好");
}

#[test]
fn names_of_files_in_all_their_ways() {
    let name = |how: &[u8]| {
        let mut raw = b"From: a@example.com\r\nContent-Type: application/x\r\nContent-Disposition: attachment; ".to_vec();
        raw.extend(how);
        raw.extend(b"\r\n\r\nx");
        bytes(&raw).attachments[0].written.clone()
    };
    for (how, meant) in [
        // RFC 2231, 4.1.
        (
            "filename*0*=us-ascii'en'This%20is%20even%20more%20;\r\n filename*1*=%2A%2A%2Afun%2A%2A%2A%20;\r\n filename*2=\"isn't it!\"",
            "This is even more ***fun*** isn't it!",
        ),
        (
            "filename*=utf-8''%E6%8A%A5%E4%BB%B7%E5%8D%95.pdf",
            "报价单.pdf",
        ),
        ("filename*=GBK''%B1%A8%BC%DB%B5%A5.pdf", "报价单.pdf"),
        (
            "filename=\"x.pdf\"; filename*=utf-8''%E6%8A%A5%E4%BB%B7%E5%8D%95.pdf",
            "报价单.pdf",
        ),
        ("filename*1=\"b.pdf\"; filename*0=\"a\"", "ab.pdf"),
        ("filename=\"=?gb2312?B?sai827WlLnBkZg==?=\"", "报价单.pdf"),
        (
            "filename=\"=?utf-8?B?5oql5Lu3?=\r\n =?utf-8?B?5Y2VLnBkZg==?=\"",
            "报价单.pdf",
        ),
        ("filename=%E6%8A%A5%E4%BB%B7%E5%8D%95.pdf", "报价单.pdf"),
        ("filename=\"报价单.pdf\"", "报价单.pdf"),
        ("filename=\"a;b.pdf\"", "a;b.pdf"),
        ("filename=a b.pdf", "a b.pdf"),
        ("filename=\"100%.pdf\"", "100%.pdf"),
        ("FileName = \"x.pdf\"", "x.pdf"),
    ] {
        assert_eq!(name(how.as_bytes()), meant, "{how}");
    }
    let mut raw = b"filename=\"".to_vec();
    raw.extend(coded("gbk", "报价单.pdf"));
    raw.push(b'"');
    assert_eq!(name(&raw), "报价单.pdf");
}

#[test]
fn html_says_its_own_set() {
    let mut raw = b"From: a@example.com\r\nContent-Type: text/html\r\n\r\n<html><head><meta http-equiv=Content-Type content=\"text/html; charset=windows-1250\"></head>".to_vec();
    raw.extend(coded("windows-1250", "Proszę żółta gęś"));
    let message = bytes(&raw);
    assert_eq!(message.text.trim(), "Proszę żółta gęś");
}

#[test]
fn utf_8_under_the_label_of_two_byte_letters() {
    for words in [
        "Здравствуйте, пришлите пять коробок",
        "שלום, ההזמנה נשלחה",
        "Γεια σας, πέντε κουτιά",
        "مرحبا، تم إرسال الطلب",
        "Proszę potwierdzić zamówienie",
        "Schöne Grüße aus Köln",
        "Đơn hàng của tôi",
    ] {
        for label in ["gb2312", "gb18030", "big5", "euc-kr", "shift_jis"] {
            let message = text(label, words.as_bytes());
            assert_eq!(message.text, words, "{label}");
            assert_eq!(
                problems(&message),
                ["other_letters: UTF-8 (part 1)"],
                "{label}"
            );
        }
    }
    // Few letters, and rightly labelled: by chance they are UTF-8 too.
    let chance = b"\xc4\xa3 \xc4\xa3\xc4\xa3";
    assert!(std::str::from_utf8(chance).is_ok());
    assert_eq!(text("gb2312", chance).text, "模 模模");
}

#[test]
fn japanese_of_seven_bits_under_another_name() {
    let words = "注文書を添付いたします。";
    let raw = coded("iso-2022-jp", words);
    for label in ["us-ascii", "utf-8", "iso-8859-1", ""] {
        let message = text(label, &raw);
        assert_eq!(message.text, words, "{label}");
        assert_eq!(
            problems(&message),
            ["other_letters: ISO-2022-JP (part 1)"],
            "{label}"
        );
    }
    let mut mail = b"From: ".to_vec();
    mail.extend(&raw);
    mail.extend(b" <a@example.com>\r\nSubject: ");
    mail.extend(&raw);
    mail.extend(b"\r\n\r\nx");
    let message = bytes(&mail);
    assert_eq!(
        (message.subject.as_str(), message.from[0].name.as_str()),
        (words, words)
    );
    assert_eq!(message.from[0].email, "a@example.com");
    // An ESC alone is nothing of that sort.
    assert!(!text("us-ascii", b"\x1b[0m plain").text.contains('\u{FFFD}'));
}
