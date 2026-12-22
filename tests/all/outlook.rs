use std::io::{Cursor, Write};

use mail::{Error, Limits, Message, Place, read};

use super::growth::{growing, steep, times};
use super::{bytes, problems};

const WIDE: u32 = 0x1F;
const NARROW: u32 = 0x1E;
const BYTES: u32 = 0x102;
const LONG: u32 = 3;
const TIME: u32 = 0x40;

enum Value {
    Bytes(u32, Vec<u8>),
    Fixed(u32, [u8; 8]),
}

fn wide(text: &str) -> Value {
    Value::Bytes(
        WIDE,
        text.encode_utf16().flat_map(u16::to_le_bytes).collect(),
    )
}

fn long(number: u32) -> Value {
    let mut value = [0; 8];
    value[..4].copy_from_slice(&number.to_le_bytes());
    Value::Fixed(LONG, value)
}

/// 3 March 2026, 02:00:00 UTC, in steps of 100 nanoseconds since 1601: 1772503200 s since 1970.
fn time() -> Value {
    Value::Fixed(
        TIME,
        ((1_772_503_200_u64 + 11_644_473_600) * 10_000_000).to_le_bytes(),
    )
}

type File = cfb::CompoundFile<Cursor<Vec<u8>>>;

/// Writes a storage as [MS-OXMSG] 2.4 says.
fn storage(file: &mut File, path: &str, head: usize, props: &[(u32, Value)]) {
    if !path.is_empty() {
        file.create_storage(path).unwrap();
    }
    let mut list = vec![0; head];
    for (id, value) in props {
        let (kind, eight) = match value {
            Value::Fixed(kind, eight) => (*kind, *eight),
            Value::Bytes(kind, bytes) => {
                let mut stream = file
                    .create_stream(format!("{path}/__substg1.0_{id:04X}{kind:04X}"))
                    .unwrap();
                stream.write_all(bytes).unwrap();
                let mut eight = [0; 8];
                eight[..4].copy_from_slice(&u32::try_from(bytes.len()).unwrap().to_le_bytes());
                (*kind, eight)
            }
        };
        list.extend((id << 16 | kind).to_le_bytes());
        list.extend([6, 0, 0, 0]);
        list.extend(eight);
    }
    let mut stream = file
        .create_stream(format!("{path}/__properties_version1.0"))
        .unwrap();
    stream.write_all(&list).unwrap();
}

fn msg() -> Vec<u8> {
    let mut file = File::create(Cursor::new(Vec::new())).unwrap();
    storage(
        &mut file,
        "",
        32,
        &[
            (0x37, wide("\u{1}\u{5}Re: 订单")),
            (0x39, time()),
            (0x42, wide("Ann Lee")),
            (0x65, wide("/O=EXAMPLE/CN=ANN")),
            (0x5D02, wide("ann@example.com")),
            (0x0C1A, wide("Desk")),
            (0x0C1F, wide("desk@example.com")),
            (0x1000, wide("您好\r\nAnn")),
            (0x1035, wide("<1@example.com>")),
            (0x1042, wide("<0@example.com>")),
        ],
    );
    storage(
        &mut file,
        "/__recip_version1.0_#00000000",
        8,
        &[
            (0x0C15, long(1)),
            (0x3001, wide("Bob")),
            (0x39FE, wide("bob@example.org")),
        ],
    );
    storage(
        &mut file,
        "/__recip_version1.0_#00000001",
        8,
        &[
            (0x0C15, long(2)),
            (0x3001, wide("c@example.org")),
            (0x3003, wide("c@example.org")),
        ],
    );
    storage(
        &mut file,
        "/__attach_version1.0_#00000000",
        8,
        &[
            (0x3705, long(1)),
            (0x3707, wide("../报价单.pdf")),
            (0x3704, wide("offer.pdf")),
            (0x370E, wide("application/pdf")),
            (0x3701, Value::Bytes(BYTES, b"%PDF-".to_vec())),
        ],
    );
    storage(
        &mut file,
        "/__attach_version1.0_#00000001",
        8,
        &[(0x3705, long(5)), (0x3001, wide("Inner"))],
    );
    storage(
        &mut file,
        "/__attach_version1.0_#00000001/__substg1.0_3701000D",
        24,
        &[
            // Narrow letters, in the code page the message names.
            (0x3FFD, long(936)),
            (0x37, Value::Bytes(NARROW, b"\xC4\xFA\xBA\xC3".to_vec())),
            (0x1013, Value::Bytes(BYTES, b"<p>inner</p>".to_vec())),
        ],
    );
    file.flush().unwrap();
    file.into_inner().into_inner()
}

fn check_msg(message: &Message) {
    assert_eq!(message.subject, "Re: 订单");
    assert_eq!(
        (
            message.from[0].name.as_str(),
            message.from[0].email.as_str()
        ),
        ("Ann Lee", "ann@example.com")
    );
    assert_eq!(message.sender.as_ref().unwrap().email, "desk@example.com");
    assert_eq!(
        (message.to[0].name.as_str(), message.to[0].email.as_str()),
        ("Bob", "bob@example.org")
    );
    assert_eq!(
        (message.cc[0].name.as_str(), message.cc[0].email.as_str()),
        ("", "c@example.org")
    );
    assert_eq!(
        message.date.as_ref().unwrap().timestamp().to_string(),
        "2026-03-03T02:00:00Z"
    );
    assert_eq!(
        (message.id.as_deref(), message.in_reply_to.as_slice()),
        (
            Some("1@example.com"),
            ["0@example.com".to_owned()].as_slice()
        )
    );
    assert_eq!(message.text, "您好\nAnn");
    assert!(message.problems.is_empty(), "{:?}", message.problems);
}

#[test]
fn a_msg_file() {
    let message = bytes(&msg());
    check_msg(&message);
    let [offer, inner] = message.attachments.as_slice() else {
        panic!()
    };
    assert_eq!(
        (offer.name.as_str(), offer.written.as_str()),
        ("报价单.pdf", "../报价单.pdf")
    );
    assert_eq!(
        (offer.kind.as_str(), offer.bytes.as_slice(), offer.place),
        ("application/pdf", b"%PDF-".as_slice(), Place::File)
    );
    let inner = inner.message.as_ref().unwrap();
    assert_eq!(
        (inner.subject.as_str(), inner.text.trim()),
        ("您好", "inner")
    );
    assert_eq!(inner.html.as_deref(), Some("<p>inner</p>"));
    assert!(message.topic().answer);
}

/// An attribute of [MS-OXTNEF] 2.1.3.
fn attribute(level: u8, id: u32, data: &[u8]) -> Vec<u8> {
    let mut out = vec![level];
    out.extend(id.to_le_bytes());
    out.extend(u32::try_from(data.len()).unwrap().to_le_bytes());
    out.extend(data);
    out.extend(
        data.iter()
            .fold(0_u16, |sum, byte| sum.wrapping_add(u16::from(*byte)))
            .to_le_bytes(),
    );
    out
}

fn list(props: &[(u32, u32, &[u8])]) -> Vec<u8> {
    let mut out = u32::try_from(props.len()).unwrap().to_le_bytes().to_vec();
    for (id, kind, value) in props {
        out.extend((id << 16 | kind).to_le_bytes());
        if *id >= 0x8000 {
            out.extend([0; 16]);
            out.extend(1_u32.to_le_bytes());
            out.extend(6_u32.to_le_bytes());
            out.extend(b"a\0b\0\0\0\0\0");
        }
        if matches!(*kind, 0x1E | 0x1F | 0x102 | 0xD) {
            out.extend(1_u32.to_le_bytes());
            out.extend(u32::try_from(value.len()).unwrap().to_le_bytes());
        }
        out.extend(*value);
        out.extend(vec![0; (4 - value.len() % 4) % 4]);
    }
    out
}

/// The RTF of [MS-OXRTFCP] 3.1.1, packed: `{\rtf1\ansi\ansicpg1252\pard hello world}`.
const HELLO: &[u8] = b"\x2d\0\0\0\x2b\0\0\0LZFu\xf1\xc5\xc7\xa7\x03\0\x0a\0rcpg125\x422\x0a\xf3 hel\x09\0 bw\x05\xb0ld}\x0a\x80\x0f\xa0";

fn tnef() -> Vec<u8> {
    let mut out = b"\x78\x9F\x3E\x22\x01\0".to_vec();
    out.extend(attribute(1, 0x0006_9007, &[0xA8, 3, 0, 0, 0, 0, 0, 0])); // 936
    out.extend(attribute(1, 0x0001_8004, b"\xB6\xA9\xB5\xA5\0"));
    out.extend(attribute(
        1,
        0x0006_9003,
        &list(&[(0x8001, 3, &[1, 0, 0, 0]), (0x1009, BYTES, HELLO)]),
    ));
    out.extend(attribute(2, 0x0006_9002, &[0; 14]));
    out.extend(attribute(2, 0x0001_8010, b"short.txt\0"));
    out.extend(attribute(2, 0x0006_800F, b"one"));
    out.extend(attribute(
        2,
        0x0006_9005,
        &list(&[(0x3707, NARROW, b"\xB1\xA8\xBC\xDB.txt\0")]),
    ));
    out.extend(attribute(2, 0x0006_9002, &[0; 14]));
    out.extend(attribute(2, 0x0001_8010, b"two.txt\0"));
    out.extend(attribute(2, 0x0006_800F, b"two"));
    out
}

#[test]
fn what_is_no_letter() {
    let of = |class: &str| {
        let mut file = File::create(Cursor::new(Vec::new())).unwrap();
        storage(
            &mut file,
            "",
            32,
            &[(0x1A, wide(class)), (0x37, wide("x")), (0x17, long(2))],
        );
        file.flush().unwrap();
        bytes(&file.into_inner().into_inner())
    };
    assert!(of("IPM.Note").problems.is_empty());
    assert_eq!(of("IPM.Note").urgency(), mail::Urgency::High);
    assert_eq!(
        problems(&of("IPM.Appointment")),
        ["other_item: IPM.Appointment"]
    );
    assert_eq!(problems(&of("IPM.Note.SMIME")), ["encrypted"]);
    // [MS-OXOMSG] 2.2.2.1 and [MS-OXORULE] 2.2.2.
    for (class, is) in [
        ("REPORT.IPM.Note.NDR", mail::Kind::Failure),
        ("REPORT.IPM.Note.DR", mail::Kind::Receipt),
        ("REPORT.IPM.Note.IPNRN", mail::Kind::Receipt),
        ("IPM.Note.Rules.OofTemplate.Microsoft", mail::Kind::Away),
        (
            "IPM.Note.Rules.ReplyTemplate.Microsoft",
            mail::Kind::Program,
        ),
    ] {
        let message = of(class);
        assert_eq!(
            (message.writer().is, message.problems.len()),
            (is, 0),
            "{class}"
        );
    }
    assert_eq!(problems(&of("IPM.Note.SMIME.MultipartSigned")), ["sealed"]);
}

#[test]
fn a_winmail_dat() {
    let message = bytes(&tnef());
    assert_eq!(
        (message.subject.as_str(), message.text.trim()),
        ("订单", "hello world")
    );
    let all: Vec<_> = message
        .attachments
        .iter()
        .map(|one| (one.name.as_str(), one.bytes.as_slice()))
        .collect();
    assert_eq!(all, [("报价.txt", b"one".as_slice()), ("two.txt", b"two")]);
    assert!(message.problems.is_empty(), "{:?}", message.problems);
}

/// `tnef` as Outlook sends it, in hexadecimal digits of base64.
fn sent(tnef: &[u8]) -> Message {
    let mut raw = b"From: a@example.com\r\nSubject: outer\r\nContent-Type: multipart/mixed; boundary=b\r\n\r\n--b\r\n\r\n \r\n--b\r\n\
                    Content-Type: application/ms-tnef; name=winmail.dat\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\n"
        .to_vec();
    for (at, byte) in tnef.iter().enumerate() {
        raw.extend(format!("={byte:02X}").bytes());
        if at % 20 == 19 {
            raw.extend(b"=\r\n");
        }
    }
    raw.extend(b"\r\n--b--\r\n");
    bytes(&raw)
}

#[test]
fn a_winmail_dat_within_a_message() {
    let message = sent(&tnef());
    assert_eq!(
        (message.subject.as_str(), message.text.trim()),
        ("outer", "hello world")
    );
    let all: Vec<_> = message
        .attachments
        .iter()
        .map(|one| (one.part.as_str(), one.name.as_str(), one.place))
        .collect();
    assert_eq!(
        all,
        [
            ("2", "winmail.dat", Place::Unpacked),
            ("2/1", "报价.txt", Place::File),
            ("2/2", "two.txt", Place::File)
        ]
    );
    assert!(message.problems.is_empty(), "{:?}", message.problems);
    let message = sent(b"\x78\x9F\x3E\x22");
    assert_eq!(
        (message.attachments.len(), problems(&message)),
        (1, vec!["damaged: winmail.dat (part 2)".to_owned()])
    );
}

fn rtf(text: &[u8]) -> Message {
    bytes(&packed(text))
}

fn packed(text: &[u8]) -> Vec<u8> {
    let mut packed = u32::try_from(text.len() + 12)
        .unwrap()
        .to_le_bytes()
        .to_vec();
    packed.extend(u32::try_from(text.len()).unwrap().to_le_bytes());
    packed.extend(b"MELA\0\0\0\0");
    packed.extend(text);
    let mut out = b"\x78\x9F\x3E\x22\x01\0".to_vec();
    out.extend(attribute(
        1,
        0x0006_9003,
        &list(&[(0x1009, BYTES, &packed)]),
    ));
    out
}

#[test]
fn html_and_text_out_of_rtf() {
    // [MS-OXRTFEX] 4.1, shortened, and letters in the ways RTF writes them.
    let message = rtf(
        b"{\\rtf1\\ANSI\\ansicpg1251\\fromhtml1 \\deff0{\\fonttbl{\\f0\\fmodern Courier New;}{\\f1\\fswiss\\fcharset134 Arial;}}\
          {\\*\\htmltag18 <HTML>}{\\*\\htmltag84 <b>}\\htmlrtf {\\b\\f0 \\htmlrtf0 a\\'e1\\htmlrtf\\f1\\htmlrtf0 \\'c4\\'fa\\u8364?\\{\
          {\\*\\htmltag92 </b>}\\htmlrtf }\\htmlrtf0 {\\*\\htmltag27 </HTML>}}",
    );
    assert_eq!(message.html.as_deref(), Some("<HTML><b>aб您€{</b></HTML>"));
    assert_eq!(message.text.trim(), "aб您€{");
    let message = rtf(b"{\\rtf1\\ansi\\ansicpg1252\\fromtext{\\fonttbl{\\f0 x;}}{\\colortbl;}\\uc2 caf\\'e9\\u20320 ??\\par two\\tab x}");
    assert_eq!(
        (message.html.as_deref(), message.text.as_str()),
        (None, "café你\ntwo\tx")
    );
}

#[test]
fn damaged() {
    let limits = Limits::default();
    for (raw, what) in [
        (
            b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1".as_slice(),
            "compound file",
        ),
        (b"\x78\x9F\x3E\x22", "winmail.dat"),
    ] {
        let error = read(raw, &limits).unwrap_err();
        assert_eq!((error, error.code()), (Error::Damaged(what), "damaged"));
        assert_eq!(error.to_string(), format!("damaged: {what}"));
    }
    // A compound file of another program.
    let mut file = File::create(Cursor::new(Vec::new())).unwrap();
    file.create_stream("/WordDocument").unwrap();
    file.flush().unwrap();
    assert_eq!(
        read(&file.into_inner().into_inner(), &limits).unwrap_err(),
        Error::NotMail
    );
    // A sum that is wrong is told, and the rest read.
    let mut raw = tnef();
    let last = raw.len() - 1;
    raw[last] ^= 1;
    let message = bytes(&raw);
    assert_eq!(problems(&message), ["damaged: checksum"]);
    assert_eq!(message.attachments.len(), 2);
}

#[test]
fn hostile() {
    let mut seed = 0x2545_F491_4F6C_DD1D_u64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        usize::try_from(seed >> 33).unwrap()
    };
    for whole in [msg(), tnef()] {
        for end in (0..whole.len()).step_by(whole.len() / 300 + 1) {
            let _ = read(&whole[..end], &Limits::default());
        }
        for _ in 0..3000 {
            let mut raw = whole.clone();
            for _ in 0..1 + next() % 6 {
                let at = next() % raw.len();
                raw[at] = if next() % 2 == 0 {
                    0xFF
                } else {
                    u8::try_from(next() % 256).unwrap()
                };
            }
            let _ = read(&raw, &Limits::default());
        }
    }
    // Objects within objects.
    let mut raw = tnef();
    for _ in 0..200 {
        let mut object = vec![0; 16];
        object.extend(&raw);
        let mut outer = b"\x78\x9F\x3E\x22\x01\0".to_vec();
        outer.extend(attribute(1, 0x0001_8004, b"x\0"));
        outer.extend(attribute(2, 0x0006_9002, &[0; 14]));
        outer.extend(attribute(2, 0x0006_9005, &list(&[(0x3701, 0xD, &object)])));
        raw = outer;
    }
    let mut message = Some(bytes(&raw));
    let mut depth = 0;
    let mut told = false;
    while let Some(one) = message {
        depth += 1;
        told |= problems(&one).iter().any(|one| one.starts_with("too_deep"));
        message = one
            .attachments
            .first()
            .and_then(|one| one.message.as_deref().cloned());
    }
    assert!(told && depth <= 30, "{depth}");
    // Deep RTF, and one that says it is very large.
    let _ = rtf("{".repeat(500_000).as_bytes());
    let mut large = HELLO.to_vec();
    large[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
    let mut out = b"\x78\x9F\x3E\x22\x01\0".to_vec();
    out.extend(attribute(1, 0x0006_9003, &list(&[(0x1009, BYTES, &large)])));
    assert_eq!(bytes(&out).text.trim(), "hello world");
}

#[test]
fn time_grows_with_the_size_of_rtf() {
    const RTF: &[&str] = &[
        "{",
        "}",
        "{}",
        "\\",
        "\\a",
        "\\par ",
        "\\'e9",
        "\\u1 ?",
        "\\uc9 ",
        "\\f1 ",
        "{\\f1 x;}",
        "{\\*\\a x}",
        "{\\*\\htmltag1 <b>}",
        "\\htmlrtf ",
        "\\htmlrtf0 ",
        "\\bin9 ",
        "\\ansicpg932 ",
        "{\\b x}",
        "x",
        "\n",
        "{\\fonttbl{\\f1 x;}}",
    ];
    let heads = [
        "{\\rtf1\\ansi\\fromhtml1 {\\*\\htmltag1 <p>}",
        "{\\rtf1\\ansi\\fromtext ",
        "{\\rtf1\\ansi\\fromhtml1{\\fonttbl",
    ];
    let bad = growing(heads.len() * RTF.len(), |at| {
        let (head, piece) = (heads[at / RTF.len()], RTF[at % RTF.len()]);
        let make = |size: usize| {
            packed(format!("{head}{}}}", piece.repeat(size / piece.len())).as_bytes())
        };
        steep(&format!("{piece:?} in {head}"), make, times)
    });
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
