use jiff::civil::date;
use mail::imap::{
    Ask, Fault, Find, Flag, Limits, Mailbox, Opened, Reply, Secret, Session, Step, What,
};

use super::growth::{growing, steep};

/// A server that says what is written here, and checks what it is told.
struct Talk {
    session: Session,
    number: u32,
}

impl Talk {
    /// Greets, with what it can.
    fn new(can: &str) -> Self {
        let mut session = Session::new(Limits::default());
        assert!(session.send().is_empty());
        let step = session.take(format!("* OK [CAPABILITY IMAP4rev1 {can}] ready\r\n").as_bytes());
        assert_eq!(step, Ok(Step::Done(Reply::Done)));
        Self { session, number: 0 }
    }

    /// Asks, and expects this command; its tag is left out.
    fn ask(&mut self, ask: &Ask, command: &str) {
        self.session.ask(ask).unwrap();
        self.sends(command);
    }

    fn sends(&mut self, command: &str) {
        self.number += 1;
        let sent = String::from_utf8(self.session.send()).unwrap();
        assert_eq!(sent, format!("a{} {command}\r\n", self.number));
    }

    /// Says it with `$` for the tag, once whole and with a copy byte by byte: both give the same.
    fn says(&mut self, text: &str) -> Step {
        let text = text.replace('$', &format!("a{}", self.number));
        let mut last = Step::More;
        let bytes = text.as_bytes();
        for (at, byte) in bytes.iter().enumerate() {
            let step = self.session.take(&[*byte]).unwrap();
            if last != Step::News || step != Step::More {
                last = step; // news may come before the line has ended
            }
            assert!(at + 1 == bytes.len() || !matches!(last, Step::Done(_) | Step::Refused(_)));
        }
        last
    }
}

fn login() -> Ask {
    Ask::Login {
        user: "ann@example.com".to_owned(),
        password: Secret::new("se\"cr\\et"),
    }
}

#[test]
fn login_in_the_ways_there_are() {
    // The plain command; the server says by itself what it can now.
    let mut talk = Talk::new("");
    talk.ask(&login(), "LOGIN \"ann@example.com\" \"se\\\"cr\\\\et\"");
    assert_eq!(
        talk.says("$ OK [CAPABILITY IMAP4rev1 IDLE] in\r\n"),
        Step::Done(Reply::Done)
    );
    assert!(talk.session.can_wait());
    // It does not say it, and wants to know who asks.
    let mut talk = Talk::new("");
    talk.ask(&login(), "LOGIN \"ann@example.com\" \"se\\\"cr\\\\et\"");
    assert_eq!(talk.says("$ OK in\r\n"), Step::Send);
    talk.sends("CAPABILITY");
    assert_eq!(
        talk.says("* CAPABILITY IMAP4rev1 ID MOVE\r\n$ OK\r\n"),
        Step::Send
    );
    talk.sends(concat!(
        "ID (\"name\" \"mail\" \"version\" \"",
        env!("CARGO_PKG_VERSION"),
        "\")"
    ));
    assert_eq!(
        talk.says("* ID NIL\r\n$ BAD what\r\n"),
        Step::Done(Reply::Done)
    );
    // RFC 4616: NUL, name, NUL, password. Python: base64.b64encode(b'\0ann@example.com\0se"cr\\et')
    let mut talk = Talk::new("AUTH=PLAIN SASL-IR LOGINDISABLED");
    talk.ask(
        &login(),
        "AUTHENTICATE PLAIN AGFubkBleGFtcGxlLmNvbQBzZSJjclxldA==",
    );
    // The server asks for it.
    let mut talk = Talk::new("AUTH=PLAIN");
    talk.ask(&login(), "AUTHENTICATE PLAIN");
    assert_eq!(talk.says("+ \r\n"), Step::Send);
    assert_eq!(
        talk.session.send(),
        b"AGFubkBleGFtcGxlLmNvbQBzZSJjclxldA==\r\n"
    );
    // Letters that need a literal.
    let mut talk = Talk::new("");
    let ask = Ask::Login {
        user: "ann".to_owned(),
        password: Secret::new("grün"),
    };
    talk.ask(&ask, "LOGIN \"ann\" {5}");
    assert_eq!(talk.says("+ go on\r\n"), Step::Send);
    assert_eq!(talk.session.send(), "grün\r\n".as_bytes());
}

#[test]
fn refused() {
    let mut talk = Talk::new("");
    talk.ask(&login(), "LOGIN \"ann@example.com\" \"se\\\"cr\\\\et\"");
    let Step::Refused(why) = talk.says("$ NO [AUTHENTICATIONFAILED] Invalid credentials\r\n")
    else {
        panic!()
    };
    assert_eq!(
        (why.code.as_deref(), why.text.as_str()),
        (Some("AUTHENTICATIONFAILED"), "Invalid credentials")
    );
    // The session goes on.
    talk.ask(&Ask::Nothing, "NOOP");
    assert!(matches!(talk.says("$ BAD\r\n"), Step::Refused(_)));
    let mut session = Session::new(Limits::default());
    let _ = session
        .take(b"* OK [CAPABILITY IMAP4rev1 LOGINDISABLED] x\r\n")
        .unwrap();
    assert_eq!(session.ask(&login()), Err(Fault::Missing("LOGIN")));
}

#[test]
fn a_token() {
    let ask = Ask::Token {
        user: "someuser@example.com".to_owned(),
        token: Secret::new("vF9dft4qmTc2Nvb3RlckBhdHRhdmlzdGEuY29tCg=="),
    };
    // The example of Google's page on XOAUTH2.
    let said = "dXNlcj1zb21ldXNlckBleGFtcGxlLmNvbQFhdXRoPUJlYXJlciB2RjlkZnQ0cW1UYzJOdmIzUmxja0JoZEhSaGRtbHpkR0V1WTI5dENnPT0BAQ==";
    let mut talk = Talk::new("AUTH=XOAUTH2 AUTH=PLAIN SASL-IR");
    talk.ask(&ask, &format!("AUTHENTICATE XOAUTH2 {said}"));
    // It is wrong: an empty line is waited for before the refusal.
    assert_eq!(talk.says("+ eyJzdGF0dXMiOiI0MDEifQ==\r\n"), Step::Send);
    assert_eq!(talk.session.send(), b"\r\n");
    assert!(matches!(
        talk.says("$ NO SASL authentication failed\r\n"),
        Step::Refused(_)
    ));
    // RFC 7628, 4.1, in our order and without host and port. Python made the base64.
    let mut talk = Talk::new("AUTH=OAUTHBEARER SASL-IR");
    let short = Ask::Token {
        user: "a,b".to_owned(),
        token: Secret::new("t"),
    };
    talk.ask(
        &short,
        "AUTHENTICATE OAUTHBEARER bixhPWE9MkNiLAFhdXRoPUJlYXJlciB0AQE=",
    );
    let mut talk = Talk::new("AUTH=PLAIN");
    assert_eq!(talk.session.ask(&ask), Err(Fault::Missing("XOAUTH2")));
}

#[test]
fn mailboxes() {
    let mut talk = Talk::new("");
    talk.ask(&Ask::Boxes, "LIST \"\" \"*\"");
    // The names are examples of RFC 3501, 5.1.3, and RFC 6154, 5.1.
    let step = talk.says(
        "* LIST (\\Marked \\HasNoChildren) \"/\" INBOX\r\n* LIST (\\Noselect) \"/\" \"~peter/mail/&U,BTFw-/&ZeVnLIqe-\"\r\n\
         * LIST (\\HasNoChildren \\Sent) NIL {9}\r\nSent \"1\" \r\n* LIST () \".\" \"R&-D\"\r\n$ OK done\r\n",
    );
    let one = |name: &str, parted, opens, is: Option<&str>| Mailbox {
        name: name.to_owned(),
        parted,
        opens,
        is: is.map(str::to_owned),
    };
    assert_eq!(
        step,
        Step::Done(Reply::Boxes(vec![
            one("INBOX", Some('/'), true, None),
            one("~peter/mail/台北/日本語", Some('/'), false, None),
            one("Sent \"1\" ", None, true, Some("sent")),
            one("R&D", Some('.'), true, None),
        ]))
    );
    talk.ask(
        &Ask::Create("~peter/mail/台北/日本語".to_owned()),
        "CREATE \"~peter/mail/&U,BTFw-/&ZeVnLIqe-\"",
    );
    assert_eq!(talk.says("$ OK\r\n"), Step::Done(Reply::Done));
}

#[test]
fn open_and_find() {
    let mut talk = Talk::new("");
    talk.ask(
        &Ask::Open {
            name: "INBOX".to_owned(),
            change: true,
        },
        "SELECT \"INBOX\"",
    );
    // RFC 9051, 6.3.2.
    let step = talk.says(
        "* 172 EXISTS\r\n* OK [UIDVALIDITY 3857529045] UIDs valid\r\n* OK [UIDNEXT 4392] Predicted next UID\r\n\
         * FLAGS (\\Answered \\Flagged \\Deleted \\Seen \\Draft)\r\n* OK [PERMANENTFLAGS (\\Deleted \\Seen \\*)] Limited\r\n\
         * LIST () \"/\" INBOX\r\n$ OK [READ-WRITE] SELECT completed\r\n",
    );
    let opened = Opened {
        count: 172,
        validity: 3_857_529_045,
        next: Some(4392),
        change: true,
    };
    assert_eq!(step, Step::Done(Reply::Opened(opened)));
    assert_eq!(
        (opened.after(3_857_529_045, 17), opened.after(5, 17)),
        (17, 0)
    );
    // `n:*` gives the last message also if it is older.
    talk.ask(
        &Ask::Find(Find {
            after: 4391,
            ..Find::default()
        }),
        "UID SEARCH UID 4392:*",
    );
    assert_eq!(
        talk.says("* SEARCH 4391\r\n$ OK\r\n"),
        Step::Done(Reply::Found(vec![]))
    );
    let find = Find {
        after: 7,
        unread: true,
        since: Some(date(2026, 3, 3)),
        id: Some("1@example.com".to_owned()),
    };
    talk.ask(
        &Ask::Find(find),
        "UID SEARCH UID 8:* UNSEEN SINCE 3-Mar-2026 HEADER Message-ID \"<1@example.com>\"",
    );
    assert_eq!(
        talk.says("* SEARCH 11 9\r\n* SEARCH 10 (MODSEQ 5)\r\n$ OK\r\n"),
        Step::Done(Reply::Found(vec![9, 10, 11]))
    );
    talk.ask(&Ask::Find(Find::default()), "UID SEARCH ALL");
    assert_eq!(
        talk.says("* SEARCH\r\n$ OK\r\n"),
        Step::Done(Reply::Found(vec![]))
    );
    talk.ask(
        &Ask::Open {
            name: "x".to_owned(),
            change: false,
        },
        "EXAMINE \"x\"",
    );
    let Step::Done(Reply::Opened(opened)) = talk.says("* 0 EXISTS\r\n$ OK [READ-ONLY]\r\n") else {
        panic!()
    };
    assert!(!opened.change);
}

#[test]
fn get_messages() {
    let mut talk = Talk::new("");
    let get = |ids: &[u32], what| Ask::Get {
        ids: ids.to_vec(),
        what,
    };
    talk.ask(
        &get(&[7, 5, 6, 9], What::Whole),
        "UID FETCH 5:7,9 (UID FLAGS INTERNALDATE RFC822.SIZE BODY.PEEK[])",
    );
    let step = talk.says(
        "* 3 FETCH (UID 7 RFC822.SIZE 17 INTERNALDATE \"17-Jul-1996 02:44:25 -0700\" FLAGS (\\Seen \\Recent Imported) BODY[] {18}\r\nSubject: a\r\n\r\n)*\r\n)\r\n\
         * 2 FETCH (FLAGS (\\Seen))\r\n* 9 FETCH (UID 8 FLAGS ())\r\n* 1 FETCH (BODY[] \"x\" UID 5)\r\n* 1 FETCH (UID 5 RFC822.SIZE 1)\r\n$ OK\r\n",
    );
    let Step::Done(Reply::Got(all)) = step else {
        panic!("{step:?}")
    };
    assert_eq!(all.iter().map(|one| one.id).collect::<Vec<_>>(), [5, 7]);
    assert_eq!(
        (all[0].bytes.as_deref(), all[0].size),
        (Some(b"x".as_slice()), 1)
    );
    assert_eq!(
        all[1].bytes.as_deref(),
        Some(b"Subject: a\r\n\r\n)*\r\n".as_slice())
    );
    // It said 17, and 18 came.
    assert_eq!((all[0].fits(), all[1].fits()), (true, false));
    assert_eq!(
        all[1].flags,
        [Flag::Seen, Flag::Word("Imported".to_owned())]
    );
    assert_eq!(
        all[1].arrived.as_ref().unwrap().timestamp().to_string(),
        "1996-07-17T09:44:25Z"
    );
    assert!(!format!("{:?}", all[1]).contains("Subject"));
    talk.ask(
        &get(&[1], What::About),
        "UID FETCH 1 (UID FLAGS INTERNALDATE RFC822.SIZE)",
    );
    assert_eq!(talk.says("$ OK\r\n"), Step::Done(Reply::Got(vec![])));
    talk.ask(
        &get(&[1], What::Head),
        "UID FETCH 1 (UID FLAGS INTERNALDATE RFC822.SIZE BODY.PEEK[HEADER])",
    );
    let Step::Done(Reply::Got(all)) =
        talk.says("* 1 FETCH (UID 1 BODY[HEADER] {3}\r\na\r\n)\r\n$ OK\r\n")
    else {
        panic!()
    };
    assert_eq!(all[0].bytes.as_deref(), Some(b"a\r\n".as_slice()));
}

#[test]
fn a_message_that_never_came_is_not_an_empty_one() {
    for (says, bytes) in [
        ("* 1 FETCH (UID 1 FLAGS (\\Seen) RFC822.SIZE 100)\r\n", None),
        ("* 1 FETCH (UID 1 RFC822.SIZE 100 BODY[] NIL)\r\n", None),
        (
            "* 1 FETCH (UID 1 RFC822.SIZE 0 BODY[] {0}\r\n)\r\n",
            Some(vec![]),
        ),
        (
            "* 1 FETCH (UID 1 RFC822.SIZE 0 BODY[] \"\")\r\n",
            Some(vec![]),
        ),
    ] {
        let mut talk = Talk::new("");
        let ask = Ask::Get {
            ids: vec![1],
            what: What::Whole,
        };
        talk.ask(
            &ask,
            "UID FETCH 1 (UID FLAGS INTERNALDATE RFC822.SIZE BODY.PEEK[])",
        );
        let Step::Done(Reply::Got(all)) = talk.says(&format!("{says}$ OK\r\n")) else {
            panic!()
        };
        assert_eq!(all[0].fits(), bytes.is_some(), "{says}");
        assert_eq!(all[0].bytes, bytes, "{says}");
    }
}

#[test]
fn flag_copy_move_delete() {
    let mut talk = Talk::new("MOVE UIDPLUS");
    let ids = vec![3, 4];
    let done = Step::Done(Reply::Done);
    talk.ask(
        &Ask::Flag {
            ids: ids.clone(),
            flag: Flag::Seen,
            set: true,
        },
        "UID STORE 3:4 +FLAGS.SILENT (\\Seen)",
    );
    assert_eq!(talk.says("$ OK\r\n"), done);
    let word = Flag::Word("Imported".to_owned());
    talk.ask(
        &Ask::Flag {
            ids: ids.clone(),
            flag: word,
            set: false,
        },
        "UID STORE 3:4 -FLAGS.SILENT (Imported)",
    );
    assert_eq!(talk.says("$ OK\r\n"), done);
    talk.ask(
        &Ask::Copy {
            ids: ids.clone(),
            to: "a \"b\"".to_owned(),
        },
        "UID COPY 3:4 \"a \\\"b\\\"\"",
    );
    assert_eq!(talk.says("$ OK [COPYUID 1 3:4 9:10]\r\n"), done);
    let to_done = Ask::Move {
        ids: ids.clone(),
        to: "Done".to_owned(),
    };
    talk.ask(&to_done, "UID MOVE 3:4 \"Done\"");
    assert_eq!(
        talk.says("* OK [COPYUID 1 3:4 9:10]\r\n* 1 EXPUNGE\r\n* 1 EXPUNGE\r\n$ OK\r\n"),
        done
    );
    // A server without MOVE.
    let mut talk = Talk::new("UIDPLUS");
    talk.ask(&to_done, "UID COPY 3:4 \"Done\"");
    assert_eq!(talk.says("$ OK\r\n"), Step::Send);
    talk.sends("UID STORE 3:4 +FLAGS.SILENT (\\Deleted)");
    assert_eq!(talk.says("$ OK\r\n"), Step::Send);
    talk.sends("UID EXPUNGE 3:4");
    assert_eq!(talk.says("$ OK\r\n"), done);
    // Not copied: then nothing may be deleted.
    talk.ask(&to_done, "UID COPY 3:4 \"Done\"");
    let Step::Refused(why) = talk.says("$ NO [TRYCREATE] none\r\n") else {
        panic!()
    };
    assert_eq!(why.code.as_deref(), Some("TRYCREATE"));
    assert!(talk.session.send().is_empty());
    // A server that cannot delete single messages.
    let mut talk = Talk::new("");
    talk.ask(
        &Ask::Delete { ids },
        "UID STORE 3:4 +FLAGS.SILENT (\\Deleted)",
    );
    assert_eq!(talk.says("$ OK\r\n"), Step::Done(Reply::Marked));
}

#[test]
fn wait_for_news() {
    let mut talk = Talk::new("IDLE");
    talk.ask(&Ask::Wait, "IDLE");
    assert_eq!(talk.says("+ idling\r\n"), Step::More);
    assert_eq!(talk.session.ask(&Ask::Nothing), Err(Fault::Busy));
    assert_eq!(talk.says("* OK still here\r\n"), Step::More);
    assert_eq!(talk.says("* 5 EXISTS\r\n"), Step::News);
    talk.session.wake();
    talk.session.wake();
    assert_eq!(talk.session.send(), b"DONE\r\n");
    assert_eq!(talk.says("$ OK\r\n"), Step::Done(Reply::Done));
    // Woken before the server waits: DONE goes only then.
    talk.ask(&Ask::Wait, "IDLE");
    talk.session.wake();
    assert!(talk.session.send().is_empty());
    assert_eq!(talk.says("+ \r\n"), Step::Send);
    assert_eq!(talk.session.send(), b"DONE\r\n");
    assert_eq!(talk.says("$ OK\r\n"), Step::Done(Reply::Done));
    let mut talk = Talk::new("");
    assert!(!talk.session.can_wait());
    assert_eq!(talk.session.ask(&Ask::Wait), Err(Fault::Missing("IDLE")));
}

#[test]
fn no_news_is_missed() {
    // A server tells once of a new message, whatever it is just asked.
    let mut talk = Talk::new("IDLE");
    // Before it waits.
    talk.ask(&Ask::Wait, "IDLE");
    assert_eq!(talk.says("* 5 EXISTS\r\n"), Step::News);
    talk.session.wake();
    assert_eq!(talk.says("+ \r\n"), Step::Send);
    assert_eq!(talk.session.send(), b"DONE\r\n");
    // After it was told to stop.
    assert_eq!(talk.says("* 6 EXISTS\r\n$ OK\r\n"), Step::Done(Reply::Done));
    talk.ask(&Ask::Wait, "IDLE");
    assert_eq!(talk.says("+ \r\n"), Step::News);
    assert_eq!(talk.says("* OK still here\r\n"), Step::More);
    talk.session.wake();
    assert_eq!(talk.session.send(), b"DONE\r\n");
    assert_eq!(talk.says("$ OK\r\n"), Step::Done(Reply::Done));
    // While it is asked something else after the search.
    talk.ask(&Ask::Find(Find::default()), "UID SEARCH ALL");
    assert_eq!(
        talk.says("* SEARCH 1\r\n$ OK\r\n"),
        Step::Done(Reply::Found(vec![1]))
    );
    talk.ask(&Ask::Nothing, "NOOP");
    assert_eq!(talk.says("* 7 EXISTS\r\n$ OK\r\n"), Step::Done(Reply::Done));
    talk.ask(&Ask::Wait, "IDLE");
    assert_eq!(talk.says("+ \r\n"), Step::News);
    talk.session.wake();
    let _ = talk.session.send();
    assert_eq!(talk.says("$ OK\r\n"), Step::Done(Reply::Done));
    // A search sees what came before it.
    talk.ask(&Ask::Nothing, "NOOP");
    assert_eq!(talk.says("* 8 EXISTS\r\n$ OK\r\n"), Step::Done(Reply::Done));
    talk.ask(&Ask::Find(Find::default()), "UID SEARCH ALL");
    assert_eq!(
        talk.says("* SEARCH 1\r\n$ OK\r\n"),
        Step::Done(Reply::Found(vec![1]))
    );
    talk.ask(&Ask::Wait, "IDLE");
    assert_eq!(talk.says("+ \r\n"), Step::More);
}

#[test]
fn a_server_of_the_new_kind_only() {
    let mut session = Session::new(Limits::default());
    let _ = session
        .take(b"* OK [CAPABILITY IMAP4rev2] ready\r\n")
        .unwrap();
    let mut talk = Talk { session, number: 0 };
    talk.ask(&Ask::Create("台北 & a".to_owned()), "CREATE \"台北 & a\"");
    assert_eq!(talk.says("$ OK\r\n"), Step::Done(Reply::Done));
    talk.ask(&Ask::Boxes, "LIST \"\" \"*\"");
    let Step::Done(Reply::Boxes(all)) = talk.says("* LIST () \"/\" \"台北 &- a\"\r\n$ OK\r\n")
    else {
        panic!()
    };
    assert_eq!(all[0].name, "台北 &- a");
    let all = Ask::Find(Find {
        after: 2,
        ..Find::default()
    });
    talk.ask(&all, "UID SEARCH UID 3:*");
    // RFC 9051, 7.3.4.
    let step = talk.says("* ESEARCH (TAG \"$\") UID ALL 4:5,9,2:3\r\n$ OK\r\n");
    assert_eq!(step, Step::Done(Reply::Found(vec![3, 4, 5, 9])));
    talk.ask(&all, "UID SEARCH UID 3:*");
    assert_eq!(
        talk.says("* ESEARCH (TAG \"$\") UID\r\n$ OK\r\n"),
        Step::Done(Reply::Found(vec![]))
    );
    talk.ask(&all, "UID SEARCH UID 3:*");
    assert_eq!(
        talk.session.take(b"* ESEARCH UID ALL 1:4294967295\r\n"),
        Err(Fault::TooLarge)
    );
}

#[test]
fn the_beginning_and_the_end() {
    // It does not say what it can: it is asked.
    let mut session = Session::new(Limits::default());
    assert_eq!(session.ask(&Ask::Nothing), Err(Fault::Busy));
    assert_eq!(session.take(b"* PREAUTH hello\r\n"), Ok(Step::Send));
    assert_eq!(session.send(), b"a1 CAPABILITY\r\n");
    assert_eq!(
        session.take(b"* CAPABILITY IMAP4rev1 idle\r\na1 OK\r\n"),
        Ok(Step::Done(Reply::Done))
    );
    assert!(session.can("IDLE") && !session.can("MOVE"));
    session.ask(&Ask::Logout).unwrap();
    assert_eq!(session.send(), b"a2 LOGOUT\r\n");
    assert_eq!(
        session.take(b"* BYE see you\r\na2 OK\r\n"),
        Ok(Step::Done(Reply::Done))
    );
    // It hangs up.
    for text in [
        "* BYE too many connections\r\n",
        "* OK hi\r\n* BYE too many connections\r\n",
    ] {
        let mut session = Session::new(Limits::default());
        let closed = Err(Fault::Closed("too many connections".to_owned()));
        assert_eq!(session.take(text.as_bytes()), closed);
        assert_eq!(session.take(b"* OK\r\n"), closed);
        assert_eq!(
            session.ask(&Ask::Nothing),
            Err(Fault::Closed("too many connections".to_owned()))
        );
    }
}

#[test]
fn what_cannot_be_sent() {
    let mut session = Talk::new("UIDPLUS AUTH=XOAUTH2").session;
    let name = |name: &str| Ask::Create(name.to_owned());
    let ids = |ids: Vec<u32>| Ask::Delete { ids };
    let flag = |word: &str| Ask::Flag {
        ids: vec![1],
        flag: Flag::Word(word.to_owned()),
        set: true,
    };
    let find = |id: &str| {
        Ask::Find(Find {
            id: Some(id.to_owned()),
            ..Find::default()
        })
    };
    for (ask, what) in [
        (name("a\r\na9 DELETE x"), "name"),
        (name(""), "name"),
        (ids(vec![]), "ids"),
        (ids(vec![0]), "ids"),
        (ids((1..=501).collect()), "ids"),
        (flag("a) b"), "flag"),
        (flag("\\Recent"), "flag"),
        (find("a\r\nb"), "id"),
        (
            Ask::Login {
                user: "a\nb".to_owned(),
                password: Secret::new("x"),
            },
            "user",
        ),
        (
            Ask::Login {
                user: "a".to_owned(),
                password: Secret::new("x\0"),
            },
            "password",
        ),
        (
            Ask::Token {
                user: "a".to_owned(),
                token: Secret::new("x\u{1}y"),
            },
            "token",
        ),
    ] {
        assert_eq!(session.ask(&ask), Err(Fault::BadAsk(what)), "{ask:?}");
        assert!(session.send().is_empty());
    }
}

#[test]
fn secrets_are_not_seen() {
    let ask = login();
    assert!(!format!("{ask:?}").contains("secr") && !format!("{ask:?}").contains("cr\\"));
    let mut talk = Talk::new("");
    talk.session.ask(&ask).unwrap();
    assert!(!format!("{:?}", talk.session).contains("cr"));
}

#[test]
fn servers_that_say_nonsense_or_too_much() {
    for text in [
        "hello\r\n",
        "a7 OK\r\n",
        "* LIST (\r\n",
        "* LIST x\r\n",
        "* LIST () \"/\r\n",
        "* LIST () NIL {99999999999999999999}\r\n",
        "+ go on\r\n",
        "$ MAYBE\r\n",
    ] {
        let mut talk = Talk::new("");
        talk.ask(&Ask::Boxes, "LIST \"\" \"*\"");
        let fault = talk
            .session
            .take(text.replace('$', "a1").as_bytes())
            .unwrap_err();
        let meant = if text.contains("999") {
            Fault::TooLarge
        } else {
            Fault::Unreadable
        };
        assert_eq!(fault, meant, "{text}");
        assert_eq!(talk.session.ask(&Ask::Nothing), Err(meant));
    }
    let deep = format!("* LIST {}\r\n", "(".repeat(100_000));
    let mut talk = Talk::new("");
    talk.ask(&Ask::Boxes, "LIST \"\" \"*\"");
    assert_eq!(talk.session.take(deep.as_bytes()), Err(Fault::Unreadable));
    // Limits.
    let limits = Limits {
        message: 1000,
        answer: 5000,
    };
    let mut session = Session::new(limits);
    let _ = session.take(b"* OK [CAPABILITY X] hi\r\n").unwrap();
    session
        .ask(&Ask::Get {
            ids: vec![1, 2],
            what: What::Whole,
        })
        .unwrap();
    assert_eq!(
        session.take(b"* 1 FETCH (UID 1 BODY[] {1001}\r\n"),
        Err(Fault::TooLarge)
    );
    let mut session = Session::new(limits);
    let _ = session.take(b"* OK [CAPABILITY X] hi\r\n").unwrap();
    session.ask(&Ask::Nothing).unwrap();
    assert_eq!(
        session.take("* OK x\r\n".repeat(1000).as_bytes()),
        Err(Fault::TooLarge)
    );
    // A line without end.
    let mut session = Session::new(Limits::default());
    let fault = loop {
        if let Err(fault) = session.take(&[b'x'; 1 << 20]) {
            break fault;
        }
    };
    assert_eq!(fault, Fault::TooLarge);
}

#[test]
fn many_lines_at_once_and_a_large_message_in_small_pieces() {
    let begin = std::time::Instant::now();
    let mut talk = Talk::new("");
    talk.session.ask(&Ask::Nothing).unwrap();
    let mut text = "* 1 EXISTS\r\n".repeat(500_000);
    text.push_str("a1 OK\r\n");
    assert_eq!(
        talk.session.take(text.as_bytes()),
        Ok(Step::Done(Reply::Done))
    );
    talk.session
        .ask(&Ask::Get {
            ids: vec![1],
            what: What::Whole,
        })
        .unwrap();
    let mut text = b"* 1 FETCH (UID 1 BODY[] {20000000}\r\n".to_vec();
    text.resize(text.len() + 20_000_000, b'\n');
    text.extend(b")\r\na2 OK\r\n");
    let mut last = Step::More;
    for piece in text.chunks(1400) {
        last = talk.session.take(piece).unwrap();
    }
    let Step::Done(Reply::Got(all)) = last else {
        panic!()
    };
    assert_eq!(all[0].bytes.as_ref().map(Vec::len), Some(20_000_000));
    assert!(begin.elapsed().as_secs() < 20);
}

#[test]
fn codes() {
    let all = [
        (Fault::Busy, "busy"),
        (Fault::Missing("IDLE"), "missing"),
        (Fault::BadAsk("ids"), "bad_ask"),
        (Fault::Unreadable, "unreadable"),
        (Fault::TooLarge, "too_large"),
        (Fault::Closed("x".to_owned()), "closed"),
    ];
    for (fault, code) in all {
        assert_eq!(fault.code(), code);
        assert!(fault.to_string().starts_with(code));
    }
}

#[test]
fn time_grows_with_the_size_of_what_comes() {
    const PIECES: &[&str] = &[
        "(",
        ")",
        "\"",
        "\"a\" ",
        "\\",
        "a ",
        "a",
        " ",
        "1 ",
        "1:2,",
        "NIL ",
        "{",
        "{1}\r\na ",
        "[",
        "]",
        "BODY[",
        "BODY[] \"\" ",
        "UID 1 ",
        "FLAGS (a) ",
        "(a) ",
        "\\Seen ",
        "&AAA-",
        "&",
        "\r",
        "\n",
        "\r\n",
        "\r\n* 1 FETCH (UID 1 BODY[] \"x\")",
        "\r\n* 1 EXISTS",
        "\r\n* SEARCH 1",
        "\r\n* LIST () \"/\" a",
        "\r\n* OK [UIDNEXT 1] x",
        "\r\n* OK [",
        "\r\n* CAPABILITY IDLE",
        "\r\n* ESEARCH UID ALL 1:3",
    ];
    const PLACES: &[&str] = &[
        "* 1 FETCH (UID 1 BODY[] ",
        "* 1 FETCH (",
        "* LIST (",
        "* LIST () \"/\" ",
        "* SEARCH ",
        "* ESEARCH UID ALL ",
        "* OK [",
        "* CAPABILITY ",
        "* ",
    ];
    let asks = [
        Ask::Get {
            ids: vec![1],
            what: What::Whole,
        },
        Ask::Boxes,
        Ask::Find(Find::default()),
    ];
    let bad = growing(PLACES.len() * PIECES.len(), |at| {
        let (place, piece) = (PLACES[at / PIECES.len()], PIECES[at % PIECES.len()]);
        let make = |size: usize| {
            format!("{place}{}\r\na1 OK\r\n", piece.repeat(size / piece.len())).into_bytes()
        };
        let run = |raw: &[u8]| {
            let ways = asks.iter().flat_map(|ask| [(ask, 1), (ask, 1000)]);
            let time = |(ask, count): (&Ask, usize)| {
                let mut session = Session::new(Limits::default());
                let _ = session
                    .take(b"* PREAUTH [CAPABILITY IMAP4rev1] x\r\n")
                    .unwrap();
                session.ask(ask).unwrap();
                let begin = std::time::Instant::now();
                for part in raw.chunks(raw.len() / count + 1) {
                    if session.take(part).is_err() {
                        break;
                    }
                }
                ("take", begin.elapsed())
            };
            ways.map(time).collect()
        };
        steep(&format!("{piece:?} in {place}"), make, run)
    });
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
