use mail::{At, Kind, Letters, Mark, Urgency};

use super::letter;

#[test]
fn subjects() {
    for (subject, text, answer, forward) in [
        ("Order 5", "Order 5", false, false),
        ("Re: Order 5", "Order 5", true, false),
        ("RE: AW: Re[2]: Order 5", "Order 5", true, false),
        ("Fwd: Re: Order 5", "Order 5", true, true),
        ("WG: Order", "Order", false, true),
        ("回复：订单", "订单", true, false),
        ("答复: 转发: 订单", "订单", true, true),
        ("轉寄: 訂單", "訂單", false, true),
        ("SV: Beställning", "Beställning", true, false),
        ("Odp: Zamówienie", "Zamówienie", true, false),
        ("Ynt: Sipariş", "Sipariş", true, false),
        ("Note: Re: x", "Note: Re: x", false, false),
        ("Re:", "", true, false),
        ("", "", false, false),
    ] {
        let topic = letter(&format!("Subject: {subject}\n"), "x").topic();
        assert_eq!(
            (topic.text.as_str(), topic.answer, topic.forward),
            (text, answer, forward),
            "{subject}"
        );
    }
}

#[test]
fn conversations() {
    let message = letter(
        "In-Reply-To: <3@x>\nReferences: <1@x> <2@x> <3@x>\nThread-Index: AQHZ0123456789abcdefghijklmnopqrstuvwxyz\n",
        "x",
    );
    let found = message.conversation();
    assert_eq!(found.ids, ["3@x", "2@x", "1@x"]);
    // Python: base64.b64decode(...)[:22].hex()
    assert_eq!(
        found.outlook.as_deref(),
        Some("0101d9d35db7e39ebbf3d69b71d79f8218a39259a7a2")
    );
    let none = letter("", "x").conversation();
    assert!(none.ids.is_empty() && none.outlook.is_none());
}

#[test]
fn marks() {
    let ticket = Mark::new("[#{}]", Letters::Digits).unwrap();
    let order = Mark::new("orders+{}@example.com", Letters::Word).unwrap();
    let id = Mark::new("order.{}@example.com", Letters::Digits).unwrap();
    let message = letter(
        "To: Orders <ORDERS+A-17@Example.com>\nDelivered-To: orders+a_18@example.com\nIn-Reply-To: <order.55@example.com>\n\
         Subject: Re: [#1234] Order\n",
        "x\n> [#1234] [#77] [#] [#x] [# 5]\n",
    );
    let found = message.marks(&[ticket, order, id]);
    let found: Vec<_> = found
        .iter()
        .map(|one| (one.value.as_str(), one.at))
        .collect();
    assert_eq!(
        found,
        [
            ("A-17", At::Address),
            ("a_18", At::Address),
            ("55", At::Id),
            ("1234", At::Subject),
            ("1234", At::Text),
            ("77", At::Text)
        ]
    );
    for bad in ["", "{}", "no value", "{}-{}"] {
        assert_eq!(Mark::new(bad, Letters::Digits), None, "{bad}");
    }
    // Nothing before it: it must begin there. Something of its own sort behind it: the value ends before that.
    let bare = Mark::new("{}-DE", Letters::Digits).unwrap();
    let found = letter("Subject: x123-DE 4567-de\n", "").marks(&[bare]);
    assert_eq!(
        found
            .iter()
            .map(|one| one.value.as_str())
            .collect::<Vec<_>>(),
        ["123", "4567"]
    );
    let word = Mark::new("T-{}-end", Letters::Word).unwrap();
    assert_eq!(
        letter("Subject: T-a-b-end\n", "").marks(&[word])[0].value,
        "a-b"
    );
}

#[test]
fn who_wrote_it() {
    for (head, is, answer) in [
        ("Subject: Order\n", Kind::Person, true),
        ("Subject: Order\nAuto-Submitted: no\n", Kind::Person, true),
        (
            "Subject: Order\nX-Auto-Response-Suppress: All\n",
            Kind::Person,
            false,
        ),
        // RFC 3834, section 5.
        (
            "Subject: Order\nAuto-Submitted: auto-replied\n",
            Kind::Away,
            false,
        ),
        (
            "Subject: Order\nAuto-Submitted: auto-generated (cron)\n",
            Kind::Program,
            false,
        ),
        ("Subject: Automatische Antwort: Order\n", Kind::Away, false),
        ("Subject: 自动回复: 订单\n", Kind::Away, false),
        ("Subject: Out of Office Re: Order\n", Kind::Away, false),
        ("Subject: x\nX-Autoreply: yes\n", Kind::Away, false),
        ("Subject: x\nPrecedence: auto_reply\n", Kind::Away, false),
        ("Subject: x\nPrecedence: bulk\n", Kind::Bulk, false),
        (
            "Subject: x\nList-Unsubscribe: <https://example.com/u>\n",
            Kind::Bulk,
            false,
        ),
        (
            "Subject: x\nList-Id: Friends <friends.example.com>\nList-Unsubscribe: <mailto:x@example.com>\n",
            Kind::List,
            false,
        ),
        ("Subject: x\nReturn-Path: <>\n", Kind::Program, false),
        (
            "Subject: x\nReturn-Path: <ann@example.com>\n",
            Kind::Person,
            true,
        ),
        (
            "Subject: Undelivered Mail Returned to Sender\nReturn-Path: <>\n",
            Kind::Failure,
            false,
        ),
        // A person may write such a subject.
        ("Subject: Undeliverable parcel\n", Kind::Person, true),
    ] {
        let writer = letter(head, "x").writer();
        assert_eq!(
            (writer.is, writer.may_be_answered()),
            (is, answer),
            "{head} {writer:?}"
        );
        assert_eq!(writer.signs.is_empty(), answer, "{head}");
    }
    for from in [
        "no-reply@example.com",
        "noreply.orders@example.com",
        "do_not_reply@example.com",
    ] {
        let writer = super::mail(&format!("From: {from}\n\nx")).writer();
        assert_eq!(
            (writer.is, writer.signs),
            (Kind::Program, vec!["sender"]),
            "{from}"
        );
    }
    let kinds = [
        Kind::Person,
        Kind::Away,
        Kind::Failure,
        Kind::Receipt,
        Kind::Complaint,
        Kind::List,
        Kind::Bulk,
        Kind::Program,
    ];
    let codes = [
        "person",
        "away",
        "failure",
        "receipt",
        "complaint",
        "list",
        "bulk",
        "program",
    ];
    assert_eq!(kinds.map(Kind::code), codes);
}

#[test]
fn urgency_and_arrival() {
    for (head, meant) in [
        ("", Urgency::Normal),
        ("Importance: high\n", Urgency::High),
        ("X-Priority: 1 (Highest)\n", Urgency::High),
        ("X-Priority: 3\nPriority: urgent\n", Urgency::Normal),
        ("X-Priority: 5\n", Urgency::Low),
        ("Priority: non-urgent\n", Urgency::Low),
    ] {
        assert_eq!(letter(head, "").urgency(), meant, "{head}");
    }
    let message = letter(
        "Received: from a.example (a.example [192.0.2.1]) by mx.example.com with ESMTPS id x;\n Tue, 3 Mar 2026 10:00:05 +0800 (CST)\n\
         Received: by a.example; Tue, 3 Mar 2020 10:00:00 +0800\nDate: Fri, 1 Jan 2038 00:00:00 +0000\n",
        "",
    );
    assert_eq!(
        message.arrived().unwrap().timestamp().to_string(),
        "2026-03-03T02:00:05Z"
    );
    assert_eq!(letter("", "").arrived(), None);
}

#[test]
fn an_answer_to_what_a_program_wrote_is_of_a_person() {
    let quote =
        "I need it on Friday.\n\nOn 2 Mar 2026 Orders <orders@example.com> wrote:\n> Thank you.\n";
    for (head, text, is) in [
        (
            "Subject: Re: Automatic reply: Order\nIn-Reply-To: <1@example.com>\n",
            quote,
            Kind::Person,
        ),
        (
            "Subject: AW: Automatische Antwort: Order\n",
            quote,
            Kind::Person,
        ),
        ("Subject: 回复：自动回复：订单\n", quote, Kind::Person),
        (
            "Subject: Fwd: Automatic reply: Order\n",
            quote,
            Kind::Person,
        ),
        // Some programs leave the `Re:` out.
        (
            "Subject: Automatic reply: Order\nIn-Reply-To: <1@example.com>\n",
            quote,
            Kind::Person,
        ),
        (
            "Subject: Out of office on friday - who is in?\n",
            "x",
            Kind::Person,
        ),
        ("Subject: Abwesenheit am Freitag\n", "x", Kind::Person),
        // As programs write it that say nothing in the header.
        (
            "Subject: Automatic reply: Order\nIn-Reply-To: <1@example.com>\n",
            "I am away.",
            Kind::Away,
        ),
        ("Subject: Out of office (back on Monday)\n", "x", Kind::Away),
        ("Subject: 자동 회신: 주문\n", "x", Kind::Away),
        ("Subject: Odpowiedź automatyczna: x\n", "x", Kind::Away),
        // A header says it.
        (
            "Subject: Re: Automatic reply: Order\nAuto-Submitted: auto-replied\n",
            quote,
            Kind::Away,
        ),
        (
            "Subject: Re: Automatic reply: Order\nReturn-Path: <>\n",
            quote,
            Kind::Away,
        ),
    ] {
        let writer = letter(head, text).writer();
        assert_eq!(writer.is, is, "{head} {writer:?}");
        assert!(writer.signs.contains(&"subject"), "{head} {writer:?}");
        assert!(!writer.may_be_answered(), "{head}");
    }
}

#[test]
fn senders_nobody_can_answer() {
    for (from, is, answer) in [
        ("noreplyson@example.com", Kind::Person, true),
        ("arno.reply@example.com", Kind::Person, true),
        ("orders.no-reply+7@example.com", Kind::Program, false),
        ("noreply2@example.com", Kind::Program, false),
        ("<>", Kind::Program, false),
        ("Ann", Kind::Person, false),
    ] {
        let writer = super::mail(&format!("From: {from}\nSubject: x\n\nx")).writer();
        assert_eq!(
            (writer.is, writer.may_be_answered()),
            (is, answer),
            "{from} {writer:?}"
        );
    }
}

#[test]
fn a_mark_is_not_part_of_something_longer() {
    let mark = |pattern: &str| Mark::new(pattern, Letters::Digits).unwrap();
    let to = |address: &str| {
        letter(&format!("Delivered-To: {address}\n"), "x").marks(&[mark("orders+{}@example.com")])
    };
    assert_eq!(to("Orders+77@Example.com").len(), 1);
    assert_eq!(to("<orders+77@example.com>").len(), 1);
    for longer in [
        "notorders+77@example.com",
        "my.orders+77@example.com",
        "x+orders+77@example.com",
        "orders+77@example.com.evil.example",
        "orders+77@example.computer",
        "orders+77@example.com-evil.example",
    ] {
        assert!(to(longer).is_empty(), "{longer}");
    }
    let found = |pattern: &str, text: &str| letter("", text).marks(&[mark(pattern)]).len();
    // The point ends the sentence.
    assert_eq!(
        found("orders+{}@example.com", "Write to orders+77@example.com."),
        1
    );
    assert_eq!(found("order {}", "Order 77, reorder 78"), 1);
    assert_eq!(found("{} pcs", "77 pcs, 78 pcses"), 1);
    assert_eq!(found("[#{}]", "Re[#77]x"), 1);
    assert_eq!(found("订单{}号", "我的订单77号货"), 1);
}

#[test]
fn an_id_in_a_comment_is_none() {
    for (written, ids) in [
        ("(<x@example.org>) <a@example.org>", &["a@example.org"][..]),
        (
            "<a@example.org> (from (Ann) <x@example.org>) <b@example.org>",
            &["b@example.org", "a@example.org"],
        ),
        ("(never ends <a@example.org>", &["a@example.org"]),
    ] {
        let found = letter(&format!("References: {written}\n"), "x").conversation();
        assert_eq!(found.ids, ids, "{written}");
    }
}
