use mail::{Doing, Kind, Report};

use super::mail;

/// RFC 3464, appendix D.1, shortened.
const SIMPLE: &str = "Date: Thu, 7 Jul 1994 17:16:05 -0400
From: Mail Delivery Subsystem <MAILER-DAEMON@MX.EXAMPLE.COM>
Message-Id: <199407072116.RAA14128@MX.EXAMPLE.COM>
Subject: Returned mail: Cannot send message for 5 days
To: <owner-info-mime@mx.example.com>
MIME-Version: 1.0
Content-Type: multipart/report; report-type=delivery-status;
 boundary=\"RAA14128.773615765/MX.EXAMPLE.COM\"

--RAA14128.773615765/MX.EXAMPLE.COM

The original message was received at Sat, 2 Jul 1994 17:10:28 -0400
from root@localhost

----- The following addresses had delivery problems -----
<lee@list.example.org>  (unrecoverable error)

--RAA14128.773615765/MX.EXAMPLE.COM
content-type: message/delivery-status

Reporting-MTA: dns; mx.example.com
Original-Envelope-Id: order-17

Original-Recipient: rfc822;lee@list.example.org
Final-Recipient: rfc822;lee@list.example.org
Action: failed
Status: 4.0.0
Diagnostic-Code: smtp; 426 connection timed out
Last-Attempt-Date: Thu, 7 Jul 1994 17:15:49 -0400

--RAA14128.773615765/MX.EXAMPLE.COM
content-type: message/rfc822

Message-ID: <sent-1@example.com>
Subject: Your order

hello
--RAA14128.773615765/MX.EXAMPLE.COM--
";

#[test]
fn the_example_of_the_standard() {
    let message = mail(SIMPLE);
    let Some(Report::Delivery {
        recipients,
        about,
        formal,
    }) = message.report()
    else {
        panic!()
    };
    assert!(formal);
    assert_eq!(about.id.as_deref(), Some("sent-1@example.com"));
    assert_eq!(about.subject.as_deref(), Some("Your order"));
    assert_eq!(about.envelope.as_deref(), Some("order-17"));
    let [one] = recipients.as_slice() else {
        panic!()
    };
    assert_eq!(
        (one.email.as_str(), one.doing),
        ("lee@list.example.org", Doing::Failed)
    );
    assert_eq!(
        (one.status.as_deref(), one.first.as_deref()),
        (Some("4.0.0"), None)
    );
    assert_eq!(one.said.as_deref(), Some("426 connection timed out"));
    assert!(!one.is_dead());
    assert_eq!(message.writer().is, Kind::Failure);
    assert!(message.text.starts_with("The original message"));
}

fn status(blocks: &str) -> Vec<mail::Recipient> {
    let message = mail(&format!(
        "From: MAILER-DAEMON@example.com\nContent-Type: multipart/report; report-type=delivery-status; boundary=b\n\n--b\n\n\
         x\n--b\nContent-Type: message/delivery-status\n\nReporting-MTA: dns; x\n\n{blocks}\n--b--\n"
    ));
    match message.report() {
        Some(Report::Delivery { recipients, .. }) => recipients,
        other => panic!("{other:?}"),
    }
}

#[test]
fn what_became_of_each() {
    // RFC 3464, D.2: several addresses in one report.
    let all = status(
        "Final-Recipient: rfc822;ara@one.example.net\nAction: failed\nStatus: 5.0.0 (permanent failure)\n\
         Diagnostic-Code: smtp;\n  550 5.1.1 'ara@one.EXAMPLE.NET' is not a\n  registered gateway user\n\n\
         Final-Recipient: rfc822;john@two.example.net\nAction: delayed\nStatus: 4.0.0 (two.example.net: host name lookup failure)\n\n\
         Original-Recipient: rfc822;first@example.com\nFinal-Recipient: rfc822;will@three.example.net\nAction: expanded\nStatus: 2.1.5\n",
    );
    assert_eq!(all.len(), 3);
    assert_eq!(all[0].status.as_deref(), Some("5.1.1"));
    assert_eq!(
        all[0].said.as_deref(),
        Some("550 5.1.1 'ara@one.EXAMPLE.NET' is not a registered gateway user")
    );
    assert!(all[0].is_dead());
    assert_eq!(
        (all[1].doing, all[1].status.as_deref()),
        (Doing::Delayed, Some("4.0.0"))
    );
    assert_eq!(
        (all[2].doing, all[2].first.as_deref()),
        (Doing::Expanded, Some("first@example.com"))
    );
    // A full mailbox is not a dead one.
    let all = status(
        "Final-Recipient: rfc822; a@example.com\nStatus: 5.2.2\n\nFinal-Recipient: rfc822; b@example.com\nAction: relayed\n",
    );
    assert_eq!((all[0].doing, all[0].is_dead()), (Doing::Failed, false));
    assert_eq!(
        (all[1].doing, all[1].status.as_deref()),
        (Doing::Relayed, None)
    );
}

#[test]
fn delivered_is_a_receipt() {
    let message = mail(
        "From: postmaster@example.com\nContent-Type: multipart/report; boundary=b\n\n--b\n\nx\n--b\n\
         Content-Type: message/delivery-status\n\nReporting-MTA: dns; x\n\nFinal-Recipient: rfc822; a@example.com\n\
         Action: delivered\nStatus: 2.0.0\n--b\nContent-Type: text/rfc822-headers\n\nMessage-ID: <7@example.com>\nSubject: s\n--b--\n",
    );
    assert_eq!(message.writer().is, Kind::Receipt);
    let Some(Report::Delivery {
        recipients, about, ..
    }) = message.report()
    else {
        panic!()
    };
    assert_eq!(
        (recipients[0].doing, about.id.as_deref()),
        (Doing::Delivered, Some("7@example.com"))
    );
}

#[test]
fn servers_that_write_only_for_people() {
    // As Exim writes it.
    let exim = mail(
        "Return-Path: <>\nX-Failed-Recipients: bob@example.org\nAuto-Submitted: auto-replied\n\
         From: Mail Delivery System <Mailer-Daemon@mx.example.com>\nSubject: Mail delivery failed: returning message to sender\n\n\
         This message was created automatically by mail delivery software.\n\nThe following address(es) failed:\n\n  bob@example.org\n    \
         host mx.example.org [192.0.2.1]\n    SMTP error from remote mail server after RCPT TO:<bob@example.org>:\n    550 5.1.1 User unknown\n\n\
         ------ This is a copy of the message, including all the headers. ------\n\nMessage-ID: <9@example.com>\nTo: other@example.org\n",
    );
    let Some(Report::Delivery {
        recipients,
        about,
        formal,
    }) = exim.report()
    else {
        panic!()
    };
    assert!(!formal);
    assert_eq!(recipients.len(), 1);
    assert_eq!(
        (
            recipients[0].email.as_str(),
            recipients[0].status.as_deref()
        ),
        ("bob@example.org", Some("5.1.1"))
    );
    assert!(recipients[0].is_dead());
    assert_eq!(about.id.as_deref(), Some("9@example.com"));
    assert_eq!(exim.writer().is, Kind::Failure);
    // As qmail writes it: QSBMF.
    let qmail = mail(
        "Return-Path: <>\nFrom: MAILER-DAEMON@example.com\nSubject: failure notice\n\n\
         Hi. This is the qmail-send program at example.com.\nI'm afraid I wasn't able to deliver your message to the following addresses.\n\n\
         <bob@example.org>:\n192.0.2.1 does not like recipient.\nRemote host said: 452 4.2.2 Mailbox full\n\n--- Below this line is a copy of the message.\n\n\
         Return-Path: <ann@example.com>\nReceived: by x\nMessage-ID: <10@example.com>\n",
    );
    let Some(Report::Delivery {
        recipients, about, ..
    }) = qmail.report()
    else {
        panic!()
    };
    assert_eq!(recipients.len(), 1);
    assert_eq!(
        (recipients[0].email.as_str(), recipients[0].doing),
        ("bob@example.org", Doing::Delayed)
    );
    assert_eq!(about.id.as_deref(), Some("10@example.com"));
}

#[test]
fn opened() {
    // RFC 8098, section 9.
    let message = mail(
        "From: Joe Recipient <Joe_Recipient@example.com>\nSubject: Re: Disposition notification\nMIME-Version: 1.0\n\
         Content-Type: multipart/report; report-type=disposition-notification;\n boundary=\"RAA14128.773615765/example.com\"\n\n\
         --RAA14128.773615765/example.com\n\nThe message was displayed.\n\n--RAA14128.773615765/example.com\n\
         content-type: message/disposition-notification\n\nReporting-UA: joes-pc.cs.example.com; Foomail 97.1\n\
         Original-Recipient: rfc822;Joe_Recipient@example.com\nFinal-Recipient: rfc822;Joe_Recipient@example.com\n\
         Original-Message-ID: <199509192301.23456@example.org>\nDisposition: manual-action/MDN-sent-manually; displayed\n\n\
         --RAA14128.773615765/example.com\ncontent-type: message/rfc822\n\n[original message optionally goes here]\n\n--RAA14128.773615765/example.com--\n",
    );
    let Some(Report::Opened { by, doing, about }) = message.report() else {
        panic!()
    };
    assert_eq!(
        (by.as_str(), doing.as_str()),
        ("Joe_Recipient@example.com", "displayed")
    );
    assert_eq!(about.id.as_deref(), Some("199509192301.23456@example.org"));
    assert_eq!(message.writer().is, Kind::Receipt);
}

#[test]
fn complaints() {
    // RFC 5965, appendix B.2, shortened.
    let message = mail(
        "From: <abusedesk@example.com>\nSubject: FW: Earn money\nMIME-Version: 1.0\n\
         Content-Type: multipart/report; report-type=feedback-report;\n boundary=\"part1_13d.2e68ed54_boundary\"\n\n\
         --part1_13d.2e68ed54_boundary\nContent-Type: text/plain; charset=\"US-ASCII\"\n\nThis is an email abuse report.\n\n\
         --part1_13d.2e68ed54_boundary\nContent-Type: message/feedback-report\n\nFeedback-Type: abuse\nUser-Agent: SomeGenerator/1.0\n\
         Version: 1\nOriginal-Mail-From: <somespammer@example.net>\nOriginal-Rcpt-To: <user@example.com>\n\n\
         --part1_13d.2e68ed54_boundary\nContent-Type: message/rfc822\n\nFrom: <somespammer@example.net>\n\
         Message-ID: 8787KJKJ3K4J3K4J3K4J3.mail@example.net\nSubject: Earn money\n\nSpam\n--part1_13d.2e68ed54_boundary--\n",
    );
    let Some(Report::Complaint { kind, to, about }) = message.report() else {
        panic!()
    };
    assert_eq!(
        (kind.as_str(), to.as_slice()),
        ("abuse", ["user@example.com".to_owned()].as_slice())
    );
    assert_eq!(
        about.id.as_deref(),
        Some("8787KJKJ3K4J3K4J3K4J3.mail@example.net")
    );
    assert_eq!(message.writer().is, Kind::Complaint);
}

#[test]
fn no_report() {
    assert_eq!(
        mail("From: ann@example.com\nSubject: failure notice\n\n<bob@example.org>:\n").report(),
        None
    );
}
