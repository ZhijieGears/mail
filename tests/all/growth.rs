//! Twice the mail, twice the time: every place a stranger can fill is filled with many repeated pieces, and every
//! function has to stay near a straight line.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use mail::{Letters, Limits, Mark, page, read};

/// The small one of the two sizes, in bytes; the large one has `TIMES` as many.
const SMALL: usize = 8_000;
const TIMES: usize = 8;
/// What takes less than this is quick enough, whatever its growth.
const QUICK: Duration = Duration::from_millis(40);
/// A straight line gives 8, a square 64.
const STEEP: f64 = 22.0;
/// Above this it is steep without a doubt. Between the two a third size tells, `MORE` times as large as the large one, for which
/// a straight line gives 4 and a square 16: memory that no longer fits the processor's cache costs some, but only once.
const SURE: f64 = 32.0;
const MORE: usize = 4;
const STEEP_AGAIN: f64 = 8.0;

/// Pieces that open something, close something, or make a search begin.
pub(crate) const PIECES: &[&str] = &[
    "a",
    " ",
    "\t",
    "\n",
    "\r",
    "\r\n",
    "\0",
    ".",
    ",",
    ";",
    ":",
    "=",
    "\"",
    "'",
    "\\",
    "(",
    ")",
    "<",
    ">",
    "[",
    "]",
    "{",
    "}",
    "@",
    "%",
    "&",
    "#",
    "*",
    "-",
    "_",
    "/",
    "|",
    "+",
    "?",
    "~",
    "é",
    "€",
    "您",
    "\u{200b}",
    "\u{202e}",
    "\u{a0}",
    "a ",
    "a,",
    "a;",
    "a:",
    "a=",
    "a\n",
    "a\r",
    "a@",
    "a@b,",
    "<a@b>",
    "<a@b> ",
    "a@b.example ",
    "<a",
    "(a",
    "\"a",
    "\\\"",
    "(\\",
    "a@b (",
    "a:b;",
    "a: b\n",
    "x=1;",
    "x*0*=a;",
    "x*=utf-8''%41;",
    "=?",
    "=?a?q?",
    "=?utf-8?Q?a?=",
    "=?utf-8?Q?a?= ",
    "=?utf-8?B?5b?= ",
    "=?utf-8?Q?a",
    "?=",
    "=E4",
    "=\n",
    "=",
    "==",
    "QQ==",
    "QQ",
    "%E4",
    "&amp",
    "&amp;",
    "&#",
    "&#1",
    "&nbsp;",
    "url(",
    "url(a)",
    "url('",
    "url(\"",
    "url('a')",
    "URL( ",
    "@import ",
    "@import '",
    "@import url(",
    "@media a{",
    "/*",
    "/* a */",
    "*/",
    "a{",
    "a{}",
    ".a{color:red}",
    ".a.b{color:red}",
    ".a",
    "#a",
    "*{color:red}",
    "@media screen{",
    "@media print{",
    "@supports a{",
    "@a;",
    "color:red;",
    "color:rgb(",
    "background:red url() ",
    "font:1px ",
    "clip:rect(",
    "<p class='a b' id=a>x",
    "<base href=http://a/b/>",
    "<img src=x>",
    "\u{E0041}",
    "a,",
    "a>",
    "\\75",
    "\\75 ",
    "\\",
    "data:,",
    "data:image/png,",
    "cid:%",
    "http://a ",
    "http://a/ 1x, ",
    "<!--",
    "-->",
    "<!-- a -->",
    "<![CDATA[",
    "<?",
    "</",
    "</a>",
    "</p>",
    "</div>",
    "<a ",
    "<a href=x>",
    "<a href=x>y",
    "<a href=x>y</a>",
    "<b>",
    "<b><i>",
    "<b></i>",
    "<p>",
    "<p>x",
    "<br>",
    "<br/>x",
    "<hr>",
    "<div>",
    "<div>x",
    "<div>x</div>",
    "<div class=gmail_quote>x",
    "<div class=gmail_quote>x</div>y",
    "<div class=gmail_signature>x",
    "<div id=appendonsend>x",
    "<blockquote>",
    "<blockquote>x",
    "<blockquote type=cite>x",
    "<blockquote type=cite>x</blockquote>y",
    "<table><tr><td>",
    "<table><tr><td>x",
    "<td>x",
    "<tr>",
    "<ul><li>",
    "<ol><li>x",
    "<li>x",
    "<pre>x\n",
    "<style>",
    "<style>a{}</style>",
    "<style>.a{display:none}</style><p class=a>x",
    "<title>",
    "<template>",
    "<svg>",
    "<select><option>x",
    "<img src=http://a/>",
    "<img src=cid:a>",
    "<img srcset='a 1x, b 2x'>",
    "<p style='display:none'>x",
    "<p style='font-size:0'>x",
    "<p style='color:#fff'>x",
    "<p hidden>x</p>y",
    "<font color=white>x",
    "<font size=1>x",
    "> ",
    "> a\n",
    "> a\nb\n",
    ">> a\n> b\n",
    "a \n",
    "> a \n>> b \n",
    "\n\n",
    "x\n\n",
    "-- \n",
    "-- \nx\n",
    "--\nx\n",
    "--",
    "---",
    "___",
    "----- a -----\n",
    "-----Original Message-----\n",
    "-----Original Message-----\nx\n",
    "From: a\n",
    "From: a@b\n",
    "From: a@b\nSent: 1\nTo: c\nSubject: d\n\n",
    "From: a@b\nDate: 1\nx\n",
    "Von: ",
    "发件人：a\n",
    "On ",
    "On 1 ",
    "On 3 March 2026 x\n",
    "On Mon, 2 Mar 2026 a <a@b> wrote:\n",
    "On 2 Mar 2026 a wrote:\n> x\n",
    "wrote:\n",
    "wrote 2026 ",
    "写道：",
    "写道：\n",
    "Best regards,\n",
    "Best regards,\nx\n\n",
    "Thanks\n",
    "PS: x\n",
    "Sent from my iPhone\n",
    "Sent from my iPhone",
    "This e-mail is confidential\n",
    "confidential ",
    "Re: ",
    "Re:",
    "AW: Re: ",
    "回复：",
    "Automatic reply: ",
    "[",
    "[#",
    "[#1",
    "[#1]",
    "[#1] ",
    "[External] ",
    "orders+",
    "orders+1",
    "orders+1@example.com",
    "orders+1@example.com ",
    "550 5.1.1 ",
    "550 5.1.1 a@b\n",
    "<a@b>: 550\n",
    "<a@b>:\n",
    "a@b.example\n",
    "user unknown ",
    "--- Below this line is a copy of the message.\n",
    "Message-ID: <a@b>\n",
    "Message-ID: <a@b>\n\n",
    "Final-Recipient: rfc822; a@b\n",
    "Final-Recipient: rfc822; a@b\nStatus: 5.1.1\n\n",
    "Status: 5.0.0\n",
    "dkim=pass ",
    "dkim=pass header.d=b; ",
    "dkim=pass (a) ",
    "mx.example.com; ",
    "from a by b; ",
    "Tue, 3 Mar 2026 10:00:00 +0800 ",
    "--b",
    "--b\n",
    "--b\n\n",
    "--b\n\nx\n",
    "--b--\n",
    "--c\n",
    "--b\n--c\n",
    "--b\nContent-Type: text/html\n\nx\n",
    "--b\nContent-Type: message/rfc822\n\nFrom: a@b\n\nx\n",
    "Content-Type: multipart/mixed; boundary=b\n\n--b\n",
    "Content-Type: message/rfc822\n\n",
    "--b\nContent-Type: multipart/mixed; boundary=b\n\n",
    "begin 644 a\n",
    "begin 644 a\n#0V%T\n",
    "#0V%T\n",
    "end\n",
    "begin 644 a\n#0V%T\n`\nend\n",
    "\u{1b}$B",
    "\u{1b}(B",
    "~{",
    "~}",
    "+",
    "+AAA-",
    "+AAA",
];

/// Where they are put: what stands before, and what behind.
const PLACES: &[(&str, &str, &str)] = &[
    ("subject", "From: a@b\nSubject: ", "\n\nx"),
    (
        "subject of an answer",
        "From: a@b\nIn-Reply-To: <a@b>\nSubject: Re: ",
        "\n\nx",
    ),
    ("from", "From: ", "\n\nx"),
    ("from, in brackets", "From: a <", ">\n\nx"),
    ("to", "From: a@b\nTo: ", "\n\nx"),
    ("references", "From: a@b\nReferences: ", "\n\nx"),
    ("date", "From: a@b\nDate: ", "\n\nx"),
    ("received", "From: a@b\nReceived: ", "\n\nx"),
    (
        "checks",
        "From: a@b\nAuthentication-Results: mx.example.com; ",
        "\n\nx",
    ),
    ("a field", "From: a@b\nX-A: ", "\n\nx"),
    ("fields", "From: a@b\n", "\n\nx"),
    ("list", "From: a@b\nPrecedence: ", "\n\nx"),
    ("type", "From: a@b\nContent-Type: ", "\n\nx"),
    (
        "parameter",
        "From: a@b\nContent-Type: text/plain; charset=",
        "\n\nx",
    ),
    (
        "disposition",
        "From: a@b\nContent-Disposition: attachment; ",
        "\n\nx",
    ),
    (
        "name of a file",
        "From: a@b\nContent-Disposition: attachment; filename=\"",
        "\"\n\nx",
    ),
    (
        "encoding",
        "From: a@b\nContent-Transfer-Encoding: ",
        "\n\nx",
    ),
    (
        "id of a part",
        "From: a@b\nContent-Type: image/png\nContent-ID: <",
        ">\n\nx",
    ),
    ("text", "From: a@b\n\n", ""),
    (
        "text of an answer",
        "From: a@b\nSubject: Re: x\nIn-Reply-To: <a@b>\nContent-Type: text/plain; charset=utf-8\n\nx\n\n",
        "\nx\n",
    ),
    (
        "text passed on",
        "From: a@b\nSubject: Fwd: x\n\nx\n\n----- Forwarded message -----\n",
        "\nx\n",
    ),
    (
        "a quote",
        "From: a@b\nIn-Reply-To: <a@b>\n\nx\n\nOn 2 Mar 2026 a wrote:\n> ",
        "\nx\n",
    ),
    (
        "flowed text",
        "From: a@b\nContent-Type: text/plain; format=flowed; delsp=yes\n\n",
        "",
    ),
    (
        "quoted-printable",
        "From: a@b\nContent-Transfer-Encoding: quoted-printable\n\n",
        "",
    ),
    (
        "base64",
        "From: a@b\nContent-Transfer-Encoding: base64\n\n",
        "",
    ),
    (
        "uuencode",
        "From: a@b\nContent-Transfer-Encoding: x-uuencode\n\nbegin 644 a\n",
        "",
    ),
    (
        "iso-2022-jp",
        "From: a@b\nContent-Type: text/plain; charset=iso-2022-jp\n\n",
        "",
    ),
    (
        "utf-7",
        "From: a@b\nContent-Type: text/plain; charset=utf-7\n\n",
        "",
    ),
    (
        "hz",
        "From: a@b\nContent-Type: text/plain; charset=hz-gb-2312\n\n",
        "",
    ),
    (
        "parts",
        "From: a@b\nContent-Type: multipart/mixed; boundary=b\n\n--b\n\n",
        "\n--b--",
    ),
    (
        "before the parts",
        "From: a@b\nContent-Type: multipart/mixed; boundary=b\n\n",
        "\n",
    ),
    (
        "a wrong boundary",
        "From: a@b\nContent-Type: multipart/mixed; boundary=zzz\n\n",
        "\n",
    ),
    (
        "a message within",
        "From: a@b\nContent-Type: message/rfc822\n\nFrom: a@b\n",
        "\n",
    ),
    (
        "a failure",
        "From: mailer-daemon@b\nSubject: Undelivered Mail Returned to Sender\n\n",
        "\n",
    ),
    (
        "a failure's fields",
        "From: a@b\nContent-Type: message/delivery-status\n\nReporting-MTA: dns; x\n\nFinal-Recipient: rfc822; ",
        "\n",
    ),
    (
        "the copy in a failure",
        "From: mailer-daemon@b\nSubject: failure notice\n\n<a@b>:\n550\n\n--- Below this line is a copy of the message.\n\n",
        "\n",
    ),
    ("html", "From: a@b\nContent-Type: text/html\n\n", ""),
    (
        "html of an answer",
        "From: a@b\nIn-Reply-To: <a@b>\nContent-Type: text/html\n\n<p>x<div class=gmail_quote>",
        "x</div>y",
    ),
    (
        "html, in a tag",
        "From: a@b\nContent-Type: text/html\n\n<p ",
        ">x",
    ),
    (
        "html, a style",
        "From: a@b\nContent-Type: text/html\n\n<p style='",
        "'>x",
    ),
    (
        "html, a style in double quotes",
        "From: a@b\nContent-Type: text/html\n\n<p style=\"",
        "\">x",
    ),
    (
        "html, a class",
        "From: a@b\nContent-Type: text/html\n\n<style>.a{color:red}</style><p class='",
        "'>x",
    ),
    (
        "html, a picture",
        "From: a@b\nContent-Type: text/html\n\n<img src='",
        "'>x",
    ),
    (
        "html, pictures",
        "From: a@b\nContent-Type: text/html\n\n<img srcset='",
        "'>x",
    ),
    (
        "html, a style sheet",
        "From: a@b\nContent-Type: text/html\n\n<style>",
        "</style><p class=a>x",
    ),
    (
        "html, a rule",
        "From: a@b\nContent-Type: text/html\n\n<style>.a{",
        "}</style><p class=a>x",
    ),
    (
        "html, a comment",
        "From: a@b\nContent-Type: text/html\n\n<!--",
        "-->x",
    ),
];

/// Everything there is to call, each with its time.
pub(crate) fn times(raw: &[u8]) -> Vec<(&'static str, Duration)> {
    let mut all = Vec::new();
    let mut begin = Instant::now();
    let mut done = |what| {
        all.push((what, begin.elapsed()));
        begin = Instant::now();
    };
    let Ok(message) = read(raw, &Limits::default()) else {
        done("read");
        return all;
    };
    done("read");
    message.answer().new_text();
    done("answer");
    message.older();
    done("older");
    message.writer();
    done("writer");
    message.report();
    done("report");
    message.topic();
    done("topic");
    message.conversation();
    done("conversation");
    message.checked("mx.example.com");
    message.checked("");
    done("checked");
    message.marks(&[
        Mark::new("[#{}]", Letters::Word).unwrap(),
        Mark::new("orders+{}@example.com", Letters::Digits).unwrap(),
        Mark::new("aaaaaaaa{}b", Letters::Word).unwrap(),
    ]);
    done("marks");
    message.arrived();
    message.urgency();
    message.whole();
    done("arrived");
    if let Some(html) = &message.html {
        page(html);
        done("page");
    }
    for one in &message.attachments {
        one.about("name");
    }
    drop(message);
    done("drop");
    all
}

/// Checks each on some threads; gives what grew too steeply.
pub(crate) fn growing(count: usize, one: impl Fn(usize) -> Option<String> + Sync) -> Vec<String> {
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        let work = || {
            let mut bad = Vec::new();
            loop {
                let at = next.fetch_add(1, Ordering::Relaxed);
                // Some are enough to see what is wrong.
                if at >= count || bad.len() >= 5 {
                    return bad;
                }
                bad.extend(one(at));
            }
        };
        let all: Vec<_> = (0..4).map(|_| scope.spawn(work)).collect();
        all.into_iter()
            .flat_map(|one| one.join().unwrap())
            .collect()
    })
}

/// `make` gives an input of about that many bytes, `run` its times.
pub(crate) fn steep(
    what: &str,
    make: impl Fn(usize) -> Vec<u8>,
    run: impl Fn(&[u8]) -> Vec<(&'static str, Duration)>,
) -> Option<String> {
    let large = make(SMALL * TIMES);
    let slow = run(&large);
    if slow.iter().all(|one| one.1 < QUICK) {
        return None;
    }
    let small = make(SMALL);
    let (mut quick, mut slow) = (run(&small), slow);
    let long = slow.iter().any(|one| one.1 > Duration::from_secs(1));
    let mut bad = Vec::new();
    // Something else may have held the machine up: it is steep only if it is so in the best of some.
    for again in 0..if long { 1 } else { 12 } {
        if again > 0 {
            for (best, raw) in [(&mut quick, &small), (&mut slow, &large)] {
                for (one, more) in best.iter_mut().zip(run(raw)) {
                    one.1 = one.1.min(more.1);
                }
            }
        }
        bad = slow
            .iter()
            .zip(&quick)
            .map(|(large, small)| {
                let times = large.1.as_secs_f64() / small.1.as_secs_f64().max(0.0005);
                (large, small, times)
            })
            .filter(|(large, _, times)| large.1 > QUICK && *times > STEEP)
            .map(|(large, small, times)| {
                let said = format!("{} {:?} -> {:?}", large.0, small.1, large.1);
                (large.0, large.1, times, said)
            })
            .collect();
        if bad.is_empty() {
            break;
        }
    }
    if bad.iter().any(|one| one.2 <= SURE) {
        let more = make(SMALL * TIMES * MORE);
        let mut most = run(&more);
        for (one, again) in most.iter_mut().zip(run(&more)) {
            one.1 = one.1.min(again.1);
        }
        bad.retain(|(name, large, times, _)| {
            *times > SURE
                || most.iter().any(|one| {
                    one.0 == *name && one.1.as_secs_f64() > STEEP_AGAIN * large.as_secs_f64()
                })
        });
    }
    let said: Vec<_> = bad.into_iter().map(|one| one.3).collect();
    (!said.is_empty()).then(|| format!("{what}: {}", said.join(", ")))
}

#[test]
fn time_grows_with_the_size_and_not_with_its_square() {
    let bad = growing(PLACES.len() * PIECES.len(), |at| {
        let (place, head, tail) = PLACES[at / PIECES.len()];
        let piece = PIECES[at % PIECES.len()];
        steep(
            &format!("{piece:?} in {place}"),
            |size| format!("{head}{}{tail}", piece.repeat(size / piece.len())).into_bytes(),
            times,
        )
    });
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// What the tests of this file go by tells a square from a line.
#[test]
fn a_square_is_told_from_a_line() {
    let told = |time: fn(f64) -> f64| {
        steep(
            "made up",
            |size| vec![0; size],
            |raw| {
                vec![(
                    "it",
                    Duration::from_secs_f64(time(raw.len() as f64 / 8_000.0)),
                )]
            },
        )
        .is_some()
    };
    assert!(told(|n| 0.002 * n * n));
    // Partly a square: 8 times the size takes 25 times as long, and 32 times the size 330 times.
    assert!(told(|n| 0.002 * (0.7 * n + 0.3 * n * n)));
    assert!(!told(|n| 0.002 * n));
    // Three times slower once it no longer fits the cache: 24 times, then 4 times.
    assert!(!told(|n| 0.002 * n * if n > 4.0 { 3.0 } else { 1.0 }));
}

/// First many that open, then many that close.
#[test]
fn time_grows_with_the_size_of_what_opens_and_closes() {
    const PAIRS: &[(&str, &str)] = &[
        ("(", ")"),
        ("a", " =?x?Q?a?="),
        ("a", ":a,"),
        ("a", "=E4 "),
        ("<", ">"),
        ("\"", "a"),
        ("a:", ";"),
        ("=?utf-8?Q?a", "?= "),
        ("<div>", "</div>"),
        ("<b>", "</b>"),
        ("<i>", "</b>"),
        ("<p>", "</div>"),
        ("<blockquote>", "x<br>"),
        ("<blockquote>", "<p>x"),
        ("<ul>", "<li>x"),
        ("<b>", "<li>x"),
        ("<b>", "<td>x"),
        ("<b>", "<a href=x>y"),
        ("<b>", "<div class=gmail_quote>x</div>"),
        ("<div class=gmail_quote>", "</div>x"),
        ("<p class=a>", "x"),
        (".a{display:none}", "</style><p class=a>x"),
        ("url(", ")"),
        ("url(", "'"),
        ("@media a{", "}"),
        ("/*", "*/"),
        ("{", "}"),
        ("> a\n", "b\n"),
        (">", "\n"),
        ("On ", "wrote:\n"),
        ("From: a@b\n", "\nx\n"),
        ("\n", "a"),
        ("x \n", ">\n"),
        ("[#", "]"),
        ("[#", "1"),
        ("--b\n", "x\n"),
        (
            "Content-Type: multipart/mixed; boundary=b\n\n--b\n",
            "--b\nx\n",
        ),
        ("Content-Type: message/rfc822\n\n", "x\n"),
    ];
    let bad = growing(PLACES.len() * PAIRS.len(), |at| {
        let (place, head, tail) = PLACES[at / PAIRS.len()];
        let (open, close) = PAIRS[at % PAIRS.len()];
        steep(
            &format!("{open:?} and {close:?} in {place}"),
            |size| {
                let many = |piece: &str| piece.repeat(size / 2 / piece.len());
                format!("{head}{}{}{tail}", many(open), many(close)).into_bytes()
            },
            times,
        )
    });
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Many different ones, where a search among those before would show.
#[test]
fn time_grows_with_the_number_of_different_ones() {
    type Make = fn(usize) -> String;
    let head = "From: a@b\n";
    let html = "From: a@b\nContent-Type: text/html\n\n";
    let kinds: &[(&str, Make, String, &str)] = &[
        ("fields", |n| format!("X{n}: a\n"), head.into(), "\nx"),
        (
            "parameters",
            |n| format!("; a{n}=b"),
            format!("{head}Content-Type: text/plain"),
            "\n\nx",
        ),
        (
            "pieces of a parameter",
            |n| format!("; filename*{n}=a"),
            format!("{head}Content-Disposition: attachment"),
            "\n\nx",
        ),
        (
            "ids",
            |n| format!("<{n}@x> "),
            format!("{head}References: "),
            "\n\nx",
        ),
        (
            "addresses",
            |n| format!("a{n}@x.example, "),
            format!("{head}To: "),
            "\n\nx",
        ),
        (
            "checks",
            |n| format!("dkim=pass header.d=a{n}.example; "),
            format!("{head}Authentication-Results: mx.example.com; "),
            "\n\nx",
        ),
        (
            "nested parts",
            |n| format!("Content-Type: multipart/mixed; boundary=b{n}\n\n--b{n}\n"),
            head.into(),
            "\nx",
        ),
        (
            "parts of images",
            |n| format!("--b\nContent-Type: image/png\nContent-ID: <{n}@x>\n\nx\n"),
            format!(
                "{head}Content-Type: multipart/related; boundary=b\n\n--b\nContent-Type: text/html\n\n<img src=cid:0@x>\n"
            ),
            "--b--",
        ),
        (
            "attributes",
            |n| format!("a{n}=b "),
            format!("{html}<p "),
            ">x",
        ),
        (
            "rules",
            |n| format!(".a{n}{{display:none}}"),
            format!("{html}<style>"),
            "</style><p class=a1>x",
        ),
        (
            "properties",
            |n| format!("a{n}:b;"),
            format!("{html}<p style='"),
            "'>x",
        ),
        (
            "classes",
            |n| format!("a{n} "),
            format!("{html}<style>.a{{color:red}}</style><p class='"),
            "'>x",
        ),
        (
            "elements with classes",
            |n| format!("<p class=a{n}>x"),
            format!("{html}<style>.a1{{display:none}}</style>"),
            "",
        ),
        (
            "pictures",
            |n| format!("<img src=cid:{n}@x>"),
            html.into(),
            "",
        ),
        (
            "levels of a quote",
            |n| format!("{} a\n", ">".repeat(n % 300)),
            format!("{head}In-Reply-To: <a@b>\n\n"),
            "",
        ),
        (
            "words of a header, with a long character set",
            |n| format!("=?utf-8?B?5b?= {n} "),
            format!("{head}Content-Type: text/plain; charset="),
            "\n\nx",
        ),
        (
            "addresses in a group with a long name",
            |n| format!("{n}@a, "),
            format!("{head}To: {}: ", "a".repeat(50_000)),
            "\n\nx",
        ),
        ("numbers", |n| format!("[#{n}] "), format!("{head}\n"), ""),
        (
            "failures",
            |n| format!("<a{n}@b.example>: 550 5.1.1 unknown\n"),
            "From: mailer-daemon@b\nSubject: Undelivered\n\n".into(),
            "",
        ),
        (
            "recipients",
            |n| format!("Final-Recipient: rfc822; a{n}@b\nStatus: 5.1.1\n\n"),
            format!("{head}Content-Type: message/delivery-status\n\nReporting-MTA: dns; x\n\n"),
            "",
        ),
    ];
    let bad = growing(kinds.len(), |at| {
        let (what, make, head, tail) = &kinds[at];
        steep(
            what,
            |size| {
                let mut raw = head.clone();
                for n in 0.. {
                    if raw.len() >= size {
                        break;
                    }
                    raw.push_str(&make(n));
                }
                (raw + tail).into_bytes()
            },
            times,
        )
    });
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
