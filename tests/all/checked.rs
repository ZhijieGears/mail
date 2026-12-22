use mail::{Checked, Sender};

use super::letter;

fn checked(fields: &str, server: &str) -> Checked {
    letter(fields, "x").checked(server)
}

#[test]
fn examples_of_the_standard() {
    // RFC 8601, appendix B, with the sender this message has.
    let found = checked(
        "Authentication-Results: example.org 1; none\n",
        "example.org",
    );
    assert!(found.checks.is_empty());
    assert_eq!(found.sender, Sender::Unsaid);
    let found = checked(
        "Authentication-Results: example.com;\n auth=pass (cram-md5) smtp.auth=sender@example.com;\n spf=pass smtp.mailfrom=example.com\n",
        "example.com",
    );
    assert_eq!(found.checks.len(), 2);
    assert_eq!(
        (
            found.checks[0].method.as_str(),
            found.checks[0].result.as_str()
        ),
        ("auth", "pass")
    );
    assert_eq!(
        found.checks[0].about("smtp.auth"),
        Some("sender@example.com")
    );
    assert_eq!(found.sender, Sender::True("example.com".to_owned()));
    // B.7: comments wherever they may be.
    let found = checked(
        "Authentication-Results: foo.example.net (foobar) 1 (baz);\n dkim (Because I like it) / 1 (One yay) = (wait for it) fail\n \
         policy (A dot can go here) . (like that) expired\n (this surprised me) = (as I wasn't expecting it) 1362471462\n",
        "foo.example.net",
    );
    assert_eq!(
        (
            found.checks[0].method.as_str(),
            found.checks[0].result.as_str()
        ),
        ("dkim", "fail")
    );
}

#[test]
fn only_the_first_of_your_server() {
    let good = "dmarc=pass header.from=example.com";
    let bad = "dmarc=fail header.from=example.com";
    let field = |server: &str, what: &str| format!("Authentication-Results: {server}; {what}\n");
    let yes = Sender::True("example.com".to_owned());
    assert_eq!(
        checked(&field("mx.example.net", good), "mx.example.net").sender,
        yes
    );
    assert_eq!(
        checked(&field("MX.example.net", good), "mx.example.net.").sender,
        yes
    );
    // One that came with the message, or of another server.
    let found = checked(
        &(field("mx.example.net", bad) + &field("mx.example.net", good)),
        "mx.example.net",
    );
    assert_eq!((found.sender, found.ignored), (Sender::False, 1));
    assert_eq!(
        checked(&field("mx.evil.example", good), "mx.example.net").sender,
        Sender::Unsaid
    );
    assert_eq!(
        checked(
            &field("mx.example.net.evil.example", good),
            "mx.example.net"
        )
        .sender,
        Sender::Unsaid
    );
    // The name within a comment or a value is not the name.
    assert_eq!(
        checked(
            &field("(mx.example.net) evil.example", good),
            "mx.example.net"
        )
        .sender,
        Sender::Unsaid
    );
    assert_eq!(checked("", "mx.example.net"), Checked::default());
    // Microsoft 365 writes no name.
    assert_eq!(
        checked(
            &format!("Authentication-Results: spf=pass smtp.mailfrom=x.test; {good}\n"),
            ""
        )
        .sender,
        yes
    );
    assert_eq!(
        checked(&field("mx.evil.example", good), "").sender,
        Sender::Unsaid
    );
}

#[test]
fn it_must_be_about_the_sender() {
    let sender =
        |what: &str| checked(&format!("Authentication-Results: mx; {what}\n"), "mx").sender;
    let yes = Sender::True("example.com".to_owned());
    for (what, meant) in [
        ("dkim=pass header.d=example.com", &yes),
        ("dkim=pass header.i=@example.com header.s=k1", &yes),
        ("dkim=pass header.d=evil.example", &Sender::Unsaid),
        ("dkim=pass header.d=com", &Sender::Unsaid),
        ("dkim=pass header.d=ample.com", &Sender::Unsaid),
        ("dkim=pass header.d=mail.example.com", &Sender::Unsaid),
        ("dkim=fail header.d=example.com", &Sender::Unsaid),
        ("spf=pass smtp.mailfrom=bounce@example.com", &yes),
        ("spf=pass smtp.mailfrom=evil.example", &Sender::Unsaid),
        ("spf=pass smtp.helo=example.com", &Sender::Unsaid),
        ("dmarc=pass header.from=evil.example", &Sender::Unsaid),
        ("dmarc=pass (p=NONE) header.from=example.com", &yes),
        (
            "dmarc=fail header.from=example.com; dkim=pass header.d=example.com",
            &Sender::False,
        ),
        (
            "dmarc=none header.from=example.com; dkim=pass header.d=example.com",
            &yes,
        ),
        (
            "spf=pass reason=\"dmarc=pass; header.from=example.com\" smtp.mailfrom=evil.example",
            &Sender::Unsaid,
        ),
    ] {
        assert_eq!(&sender(what), meant, "{what}");
    }
}

#[test]
fn two_senders_are_none() {
    let raw = "Authentication-Results: mx; dmarc=pass header.from=example.com\n";
    for from in [
        "From: a@example.com, b@evil.example",
        "From: a@example.com\nFrom: b@evil.example",
        "From: Somebody",
        "To: x@example.com",
    ] {
        let message = super::mail(&format!("{raw}{from}\n\nx"));
        assert_eq!(message.checked("mx").sender, Sender::Unsaid, "{from}");
    }
}

#[test]
fn a_user_named_in_a_signature_is_not_who_signed() {
    let of = |what: &str| {
        checked(
            &format!("Authentication-Results: mx.example.net; dkim=pass {what}\n"),
            "mx.example.net",
        )
        .sender
    };
    assert_eq!(
        of("header.d=evil.example header.i=x@example.com"),
        Sender::Unsaid
    );
    assert_eq!(
        of("header.i=x@example.com"),
        Sender::True("example.com".to_owned())
    );
}
