use mail::{Answer, By, Is, Sure};

use super::{letter, mail};

fn answer(text: &str) -> Answer {
    let message = letter("In-Reply-To: <1@example.com>\n", text);
    let answer = message.answer();
    let all: String = answer
        .pieces
        .iter()
        .map(|piece| piece.text.as_str())
        .collect();
    assert_eq!(all, message.text, "nothing may be lost");
    assert!(answer.pieces.iter().all(|piece| !piece.text.is_empty()));
    answer
}

#[test]
fn the_line_above_the_quote_in_many_languages() {
    for line in [
        "On Tue, Mar 3, 2026 at 10:00 AM Ann Lee <ann@example.com> wrote:",
        "On Tue, Mar 3, 2026 at 10:00 AM Ann Lee\n<ann@example.com> wrote:",
        "Am 03.03.26 um 10:00 schrieb Ann Lee:",
        "Am Di., 3. März 2026 um 10:00 Uhr schrieb Ann Lee <\nann@example.com>:",
        "Le mar. 3 mars 2026 à 10:00, Ann Lee <ann@example.com> a écrit :",
        "El mar, 3 mar 2026 a las 10:00, Ann Lee (<ann@example.com>) escribió:",
        "Il giorno mar 3 mar 2026 alle ore 10:00 Ann Lee <ann@example.com> ha scritto:",
        "Em ter., 3 de mar. de 2026 às 10:00, Ann Lee <ann@example.com> escreveu:",
        "Op di 3 mrt 2026 om 10:00 schreef Ann Lee <ann@example.com>:",
        "Den tis 3 mars 2026 kl 10:00 skrev Ann Lee <ann@example.com>:",
        "wt., 3 mar 2026 o 10:00 Ann Lee <ann@example.com> napisał(a):",
        "вт, 3 мар. 2026 г. в 10:00, Ann Lee <ann@example.com>:",
        "3 Mar 2026 Sal 10:00 tarihinde Ann Lee <ann@example.com> şunu yazdı:",
        "Vào Th 3, 3 thg 3, 2026 vào lúc 10:00 Ann Lee <ann@example.com> đã viết:",
        "Ann Lee <ann@example.com> 于2026年3月3日周二 10:00写道：",
        "在 2026-03-03 10:00:00，\"Ann Lee\" <ann@example.com> 写道：",
        "Ann Lee <ann@example.com> 於 2026年3月3日 週二 上午10:00寫道：",
        "2026年3月3日(火) 10:00 Ann Lee <ann@example.com>:",
        "2026년 3월 3일 (화) 오전 10:00, Ann Lee <ann@example.com>님이 작성:",
    ] {
        for quote in ["> Is it done?\n> Ann", "Is it done?\nAnn"] {
            let found = answer(&format!("Yes, it is.\n\n{line}\n\n{quote}\n"));
            assert_eq!(found.new_text(), "Yes, it is.", "{line}");
            assert_eq!(found.quoted(), format!("{line}\n\n{quote}"), "{line}");
            assert_eq!(found.pieces[1].by, By::Wrote, "{line}");
            let sure = if quote.starts_with('>') {
                Sure::High
            } else {
                Sure::Medium
            };
            assert_eq!(found.sure, sure, "{line}");
        }
    }
}

#[test]
fn a_header_or_a_line_above_the_quote() {
    for (above, by) in [
        (
            "-----Original Message-----\nFrom: Ann\nSent: Tuesday\nSubject: x",
            By::Line,
        ),
        ("-----Ursprüngliche Nachricht-----\nVon: Ann", By::Line),
        (
            "------------------ 原始邮件 ------------------\n发件人: \"Ann\" <ann@example.com>;",
            By::Line,
        ),
        (
            "From: Ann Lee <ann@example.com>\nSent: Tuesday, March 3, 2026 10:00\nTo: Bob\nSubject: Order",
            By::Header,
        ),
        (
            "________________________________\nVon: Ann Lee\nGesendet: Dienstag, 3. März 2026 10:00\nAn: Bob\nBetreff: Order",
            By::Header,
        ),
        (
            "*From:* Ann\n*Date:* Tuesday, March 3, 2026 10:00\n*To:* Bob\n*Subject:* Order",
            By::Header,
        ),
        (
            "De : Ann\nEnvoyé : mardi 3 mars 2026 10:00\nÀ : Bob\nObjet : Commande",
            By::Header,
        ),
        (
            "发件人: Ann Lee\n发送时间: 2026年3月3日 10:00\n收件人: Bob\n主题: 订单",
            By::Header,
        ),
        (
            "發件者: x\n寄件者: Ann\n寄件日期: 2026年3月3日 上午 10:00\n收件者: Bob\n主旨: 訂單",
            By::Header,
        ),
        (
            "差出人: Ann\n送信日時: 2026年3月3日 10:00\n宛先: Bob\n件名: 注文",
            By::Header,
        ),
        (
            "보낸 사람: Ann\n보낸 날짜: 2026년 3월 3일 10:00\n받는 사람: Bob\n제목: 주문",
            By::Header,
        ),
        (
            "От: Ann\nОтправлено: 3 марта 2026 г. 10:00\nКому: Bob\nТема: Заказ",
            By::Header,
        ),
    ] {
        let above = above.trim_start_matches("發件者: x\n");
        let found = answer(&format!("Yes, it is.\n\n{above}\n\nIs it done?\n"));
        assert_eq!(found.new_text(), "Yes, it is.", "{above}");
        assert_eq!(found.quoted(), format!("{above}\n\nIs it done?"), "{above}");
        assert_eq!(
            (found.pieces[1].by, found.sure),
            (by, Sure::High),
            "{above}"
        );
    }
}

#[test]
fn an_answer_between_the_lines() {
    let found =
        answer("Ann wrote on 3.3.2026:\n> How many?\nFive.\n> When?\n>\n> Ann\nTomorrow.\n");
    assert_eq!(found.new_text(), "Five.\n\nTomorrow.");
    assert_eq!(
        found.quoted(),
        "Ann wrote on 3.3.2026:\n> How many?\n\n> When?\n>\n> Ann"
    );
    assert_eq!(found.sure, Sure::High);
}

#[test]
fn signatures() {
    for (text, new, signature, by) in [
        (
            "Done.\n-- \nAnn Lee\nExample Ltd.\n",
            "Done.",
            "-- \nAnn Lee\nExample Ltd.",
            By::Dashes,
        ),
        (
            "Done.\n\nSent from my iPhone\n",
            "Done.",
            "Sent from my iPhone",
            By::Device,
        ),
        (
            "好的\n\n发自我的iPhone\n",
            "好的",
            "发自我的iPhone",
            By::Device,
        ),
        (
            "了解しました。\n\niPhoneから送信\n",
            "了解しました。",
            "iPhoneから送信",
            By::Device,
        ),
        (
            "Erledigt.\n\nVon meinem iPhone gesendet\n",
            "Erledigt.",
            "Von meinem iPhone gesendet",
            By::Device,
        ),
        (
            "Done.\n\nBest regards,\nAnn Lee\n+1 555 0100\n",
            "Done.",
            "Best regards,\nAnn Lee\n+1 555 0100",
            By::Closing,
        ),
        (
            "Erledigt.\n\nMit freundlichen Grüßen\nAnn Lee\n",
            "Erledigt.",
            "Mit freundlichen Grüßen\nAnn Lee",
            By::Closing,
        ),
        (
            "已经收到。\n\n此致\n敬礼\n张三\n",
            "已经收到。",
            "此致\n敬礼\n张三",
            By::Closing,
        ),
    ] {
        let message = letter("", text);
        let found = message.answer();
        assert_eq!(
            (found.new_text().as_str(), found.signature().as_str()),
            (new, signature),
            "{text}"
        );
        assert_eq!(found.pieces.last().unwrap().by, by, "{text}");
    }
    // Above a quote too.
    let found = answer("Done.\n\nThanks,\nAnn\n\nOn 3 Mar 2026 Bob wrote:\n> x\n");
    assert_eq!(
        (found.new_text().as_str(), found.signature().as_str()),
        ("Done.", "Thanks,\nAnn")
    );
    assert_eq!(found.sure, Sure::Medium);
}

#[test]
fn what_only_looks_like_it() {
    for text in [
        "Thanks\n\nWe have received the 40 boxes. When do the others come?\n",
        "The customer wrote:\nplease call me\n",
        "From: Hamburg\nplease collect 3 pallets\n",
        "--\n",
        "From: Hamburg\nTo: Rotterdam\nDate: 3 March 2026, 10:00\n40 boxes, please make an offer.\n",
        "Subject to change.\n",
        "On 3 March 2026 we ordered 40 boxes.\nPlease confirm: they are missing.\n",
        "-----\nTable of prices\n-----\n",
    ] {
        let found = letter("", text).answer();
        assert_eq!(found.pieces.len(), 1, "{text}: {found:?}");
        assert_eq!(
            (found.pieces[0].is, found.pieces[0].by, found.sure),
            (Is::New, By::Rest, Sure::High)
        );
    }
    // It answers, but where the older message begins cannot be seen.
    assert_eq!(answer("Yes.\nIs it done?\n").sure, Sure::Low);
    assert!(letter("", "").answer().pieces.is_empty());
}

fn both(text: &str, html: &str) -> mail::Message {
    mail(&format!(
        "From: ann@example.com\nIn-Reply-To: <1@x>\nContent-Type: multipart/alternative; boundary=a\n\n--a\n\
         Content-Type: text/plain; charset=utf-8\n\n{text}\n--a\nContent-Type: text/html; charset=utf-8\n\n{html}\n--a--\n"
    ))
}

#[test]
fn marks_in_the_html() {
    // The plain text says nothing of the quote; the HTML does.
    let message = both(
        "Yes, it is.\n\nIs it done?\nAnn",
        "<div>Yes, it is.</div><div class=\"gmail_quote\"><blockquote>Is it done?<br>Ann</blockquote></div>",
    );
    let found = message.answer();
    assert_eq!(
        (found.new_text().as_str(), found.quoted().as_str()),
        ("Yes, it is.", "Is it done?\nAnn")
    );
    assert_eq!((found.pieces[1].by, found.sure), (By::Html, Sure::High));
    // With HTML only.
    for html in [
        "<div>Yes, it is.</div><div class=\"gmail_quote\">Is it done?</div>",
        "<p>Yes, it is.</p><div id=\"appendonsend\"></div><div id=\"divRplyFwdMsg\">From: Ann</div><p>Is it done?</p>",
        "<p>Yes, it is.</p><blockquote type=\"cite\">Is it done?</blockquote>",
    ] {
        let message = mail(&format!(
            "From: ann@example.com\nIn-Reply-To: <1@x>\nContent-Type: text/html; charset=utf-8\n\n{html}\n"
        ));
        let found = message.answer();
        assert_eq!(found.new_text(), "Yes, it is.", "{html}: {found:?}");
        assert!(found.quoted().ends_with("Is it done?"), "{html}");
    }
}

#[test]
fn codes() {
    let all = [
        By::Rest,
        By::Html,
        By::Marks,
        By::Wrote,
        By::Line,
        By::Header,
        By::Dashes,
        By::Device,
        By::Closing,
    ];
    let codes = [
        "rest", "html", "marks", "wrote", "line", "header", "dashes", "device", "closing",
    ];
    assert_eq!(all.map(By::code), codes);
    assert!(Sure::Low < Sure::Medium && Sure::Medium < Sure::High);
}

#[test]
fn an_answer_that_says_nothing_is_not_believed() {
    let found = answer("Yes. On 3 Mar 2026 Ann <ann@example.com> wrote:\n> Is it done?\n");
    assert_eq!((found.new_text().as_str(), found.sure), ("", Sure::Low));
    let message = letter(
        "Subject: Fwd: x\n",
        "---------- Forwarded message ---------\nFrom: a\n\nx\n",
    );
    assert_eq!(message.answer().sure, Sure::High);
}

#[test]
fn a_line_without_a_colon() {
    let found = answer("Done.\n\n2026/3/3 Ann Lee <ann@example.com>\n\n> Is it?\n");
    assert_eq!(found.new_text(), "Done.");
}

#[test]
fn notices_of_lawyers() {
    let found = letter("", "Please send 5.\n\nBest regards\nAnn\n\nThis e-mail and any attachments are confidential.\nDelete it.\n").answer();
    assert_eq!(found.new_text(), "Please send 5.");
    assert_eq!(
        found.signature(),
        "Best regards\nAnn\n\nThis e-mail and any attachments are confidential.\nDelete it."
    );
    let found = letter(
        "",
        "已收到。\n\n本邮件及其附件含有保密信息，仅限于发送给上面地址中列出的个人。\n",
    )
    .answer();
    assert_eq!(
        (found.new_text().as_str(), found.pieces[1].by),
        ("已收到。", By::Notice)
    );
    // Where it is all there is, it is what somebody wrote.
    assert_eq!(
        letter("", "Disclaimer: I do not know.\n")
            .answer()
            .pieces
            .len(),
        1
    );
}

#[test]
fn whose_the_older_ones_are() {
    let message = letter(
        "Subject: WG: Order\n",
        "Please look at this.\n\n-----Original Message-----\nFrom: Bob Ray [mailto:bob@example.org]\nSent: Tuesday, March 3, 2026 10:00\n\
         To: Orders <orders@example.com>;\n Ann <ann@example.com>\nSubject: Order 17\n\nWhere is it?\n\n\
         On 2 Mar 2026 Orders <orders@example.com> wrote:\n> It is on its way.\n>\n> 发件人: \"王\" <wang@example.net>\n> 发送时间: 2026年3月1日\n> 主题: 订单\n>\n> 请发货\n",
    );
    let older = message.older();
    assert_eq!(older.len(), 3, "{older:?}");
    assert_eq!(
        (older[0].from.name.as_str(), older[0].from.email.as_str()),
        ("Bob Ray", "bob@example.org")
    );
    assert_eq!(
        (older[0].sent.as_str(), older[0].subject.as_str()),
        ("Tuesday, March 3, 2026 10:00", "Order 17")
    );
    assert_eq!(
        older[0].to,
        "Orders <orders@example.com>; Ann <ann@example.com>"
    );
    assert_eq!(
        (older[1].from.name.as_str(), older[1].from.email.as_str()),
        ("", "orders@example.com")
    );
    assert_eq!(
        older[1].above,
        "On 2 Mar 2026 Orders <orders@example.com> wrote:"
    );
    assert_eq!(
        (older[2].from.name.as_str(), older[2].from.email.as_str()),
        ("王", "wang@example.net")
    );
    assert_eq!(older[2].subject, "订单");
    assert!(letter("", "Hello\nFrom: here\n").older().is_empty());
}

/// A message that nothing says is an answer.
fn first(text: &str) -> Answer {
    letter("", text).answer()
}

#[test]
fn what_a_person_writes_in_a_first_message_is_all_there() {
    for text in [
        "Please book a truck:\n\nFrom: Hamburg\nDate: 2 March 2026\nTo: Berlin\nSubject: 5 pallets\n\nCall me when done.",
        "Prices:\n--\n5 boxes at 10\n--\n6 boxes at 9\nPlease confirm the second.",
        "Prices:\n--\n5 boxes at 10, please confirm that.",
        "Rule:\n> 5 boxes: 10% off\n\nPlease confirm.",
        "On Monday 2 March 2026 the customer wrote:\nfive boxes. We need them by Friday.",
        "客户在2026年3月2日写道：\n我们需要五箱。请周五前发货。",
        "Sent from my iPhone the order did not work.\nPlease send five.",
        "This message is confidential: we want five boxes, and please do not tell others.\n\nSend them on Friday.",
        "请按以下地址发货：\n\n收件人：李明\n电话：000\n地址：北京\n\n谢谢，周五前到。",
    ] {
        assert_eq!(first(text).new_text(), text);
        assert_eq!(first(text).sure, Sure::High, "{text}");
    }
    // An older message copied in is told apart, but nobody misses it.
    let older = "On 2 Mar 2026 Li <li@example.org> wrote:\n> five boxes";
    let found = first(&format!("See what he wants.\n\n{older}"));
    assert_eq!(found.new_text(), format!("See what he wants.\n\n{older}"));
    assert_eq!(
        (found.forwarded().as_str(), found.sure),
        (older, Sure::Medium)
    );
}

#[test]
fn an_order_in_an_answer_is_cut_only_with_a_doubt() {
    let found = answer(
        "Please book:\n\nFrom: Hamburg\nDate: 2 March 2026\nTo: Berlin\nSubject: 5 pallets\n",
    );
    assert_eq!(found.sure, Sure::Medium);
    let found = answer("Yes.\n\n> How many?\n");
    assert_eq!(
        (found.new_text().as_str(), found.sure),
        ("Yes.", Sure::Medium)
    );
}

#[test]
fn words_below_a_signature_are_new() {
    let found =
        first("Please send five.\n\nBest regards,\nLi Ming\n\nPS: And two red ones, urgent.");
    assert_eq!(
        found.new_text(),
        "Please send five.\n\nPS: And two red ones, urgent."
    );
    assert_eq!(found.signature(), "Best regards,\nLi Ming");
    let found = first("请发五箱。\n\n谢谢\n李明\n\n又及：红色的两箱。");
    assert_eq!(found.new_text(), "请发五箱。\n\n又及：红色的两箱。");
}

#[test]
fn a_signature_below_two_dashes() {
    let found = first("Please send five.\n\n-- \nLi Ming\nExample Co., Ltd.\n");
    assert_eq!(
        (found.signature().as_str(), found.sure),
        ("-- \nLi Ming\nExample Co., Ltd.", Sure::High)
    );
    // Without the space it is no mark of a program.
    let found = first("Please send five.\n\n--\nLi Ming\nExample Co., Ltd.\n");
    assert_eq!(
        (found.signature().as_str(), found.sure),
        ("--\nLi Ming\nExample Co., Ltd.", Sure::Medium)
    );
}

#[test]
fn what_is_passed_on_is_part_of_what_people_are_shown() {
    let below = "From: Zhang <zhang@customer.example>\nDate: Mon, Mar 2, 2026 at 9:00 AM\nSubject: Boxes\nTo: Li <li@example.org>\n\nI want five boxes.";
    for (head, above) in [
        // Without a word in the subject the line says it.
        (
            "Subject: Fwd: Boxes\n",
            "---------- Forwarded message ---------\n",
        ),
        (
            "Subject: Re: Boxes\n",
            "---------- Forwarded message ---------\n",
        ),
        ("Subject: Re: Boxes\n", "Begin forwarded message:\n\n"),
        (
            "Subject: 转发：Boxes\n",
            "---------- 转发的邮件 ----------\n",
        ),
        // The subject says it: Outlook writes the same line for both.
        (
            "Subject: FW: Re: Boxes\nIn-Reply-To: <a@example.com>\n",
            "-----Original Message-----\n",
        ),
        ("Subject: WG: Boxes\n", ""),
        ("Subject: Boxes\n", ""),
    ] {
        let found = letter(
            head,
            &format!("Please look after this.\n\n{above}{below}\n"),
        )
        .answer();
        assert_eq!(
            found.forwarded(),
            format!("{above}{below}"),
            "{head}{above}"
        );
        assert_eq!(
            found.new_text(),
            format!("Please look after this.\n\n{above}{below}"),
            "{head}{above}"
        );
        assert_eq!(found.quoted(), "", "{head}{above}");
    }
    // The subject of an answer to a message that was passed on.
    let found = letter(
        "Subject: Re: Fwd: Boxes\n",
        &format!("Yes.\n\n-----Original Message-----\n{below}\n"),
    )
    .answer();
    assert_eq!(found.new_text(), "Yes.");
    // The same in HTML.
    for html in [
        "<div>Please look.</div><div class=\"gmail_quote\"><div class=\"gmail_attr\">---------- Forwarded message ---------<br>From: Zhang</div>Five boxes.</div>",
        "<p>Please look.</p><div class=\"moz-forward-container\">-------- Forwarded Message --------<br>Five boxes.</div>",
    ] {
        let found = mail(&format!(
            "From: li@example.org\nSubject: Fwd: x\nContent-Type: text/html\n\n{html}"
        ))
        .answer();
        assert!(
            found.new_text().contains("Five boxes.") && found.quoted().is_empty(),
            "{found:?}"
        );
        assert_eq!(found.sure, Sure::High);
    }
}

#[test]
fn lines_above_a_quote_that_programs_leave_out_of_it() {
    let html = |html: &str| {
        mail(&format!(
            "From: li@example.org\nSubject: Re: x\nContent-Type: text/html\n\n{html}"
        ))
        .answer()
    };
    // NetEase, as mail.163.com writes it.
    let found = html(
        "<p>Five.</p><p>At 2026-03-02 09:00:00, \"Orders\" &lt;orders@example.com&gt; wrote:</p><blockquote id=\"isReplyContent\">How many?</blockquote>",
    );
    assert_eq!(
        (found.new_text().as_str(), found.sure),
        ("Five.", Sure::High)
    );
    // Gmail, when somebody answers between the lines.
    let found = html(
        "<div class=\"gmail_quote\"><div class=\"gmail_attr\">On 2 Mar 2026 Ann wrote:<br></div><blockquote class=\"gmail_quote\">How many?</blockquote><div>Five.</div><blockquote class=\"gmail_quote\">Which colour?</blockquote><div>Red.</div></div>",
    );
    assert_eq!(
        (found.new_text().as_str(), found.sure),
        ("Five.\n\nRed.", Sure::High)
    );
}

#[test]
fn lines_in_more_languages() {
    for above in [
        "\u{202b}בתאריך יום ב׳, 2 במרץ 2026 ב-9:00 מאת \u{202a}Ann\u{202c}\u{200f} <\u{202a}ann@example.com\u{202c}\u{200f}>:\u{202c}",
        "در تاریخ دوشنبه ۲ مارس ۲۰۲۶،\u{200f} ۹:۰۰ Ann <ann@example.com> نوشت:",
        "2026/03/02 9:00、Annさんのメール：",
        "2026-03-02 오전 9:00에 Ann 이(가) 쓴 글:",
        "------------------&nbsp;原始邮件&nbsp;------------------",
    ] {
        let found = answer(&format!("Five.\n\n{above}\n> How many?\n"));
        assert_eq!(
            (found.new_text().as_str(), found.sure),
            ("Five.", Sure::High),
            "{above}"
        );
    }
    let older = letter(
        "",
        "On \u{202a}2 Mar 2026 9:00\u{202c} <\u{202a}ann@example.com\u{202c}> wrote:\n> x",
    )
    .older();
    assert_eq!(older[0].from.email, "ann@example.com");
}

#[test]
fn whose_it_is_without_an_empty_line_or_in_a_table() {
    let older = letter("Subject: Re: x\n", "Five.\n\n发件人： Ann\n发送时间： 2026-03-02 09:00\n收件人： li@example.org\n主题： Your order\nHow many?").older();
    assert_eq!(
        (older[0].from.name.as_str(), older[0].subject.as_str()),
        ("Ann", "Your order")
    );
    let older = mail("From: li@example.org\nSubject: Re: x\nContent-Type: text/html\n\nFive.<table><tr><td>发件人</td><td>Ann&lt;ann@example.com&gt;</td></tr><tr><td>发送日期</td><td>2026年03月02日 09:00</td></tr><tr><td>主题</td><td>Your order</td></tr></table>").older();
    assert_eq!(
        (older[0].from.email.as_str(), older[0].subject.as_str()),
        ("ann@example.com", "Your order")
    );
}

#[test]
fn very_many_pieces_are_not_parted() {
    let text = "> a\nb\n".repeat(50_000);
    let found = answer(&text);
    assert_eq!((found.pieces.len(), found.sure), (10_000, Sure::Low));
    let all: String = found
        .pieces
        .iter()
        .map(|piece| piece.text.as_str())
        .collect();
    assert_eq!(all, text);
}
