//! What programs report about a message: that it could not be delivered, was opened, is called spam.

use crate::message::{Attachment, Message, Place};
use crate::read::{Limits, Room, internet};

/// What a mail program or server reports about a message sent before.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Report {
    /// What became of the delivery, for each address: RFC 3464.
    Delivery {
        /// One for each address.
        recipients: Vec<Recipient>,
        /// The message it is about.
        about: About,
        /// Whether it is in the form that RFC 3464 asks for. If not, it was read from the words of the server, and may
        /// be wrong or lack something.
        formal: bool,
    },
    /// Somebody opened the message, or deleted it without that: RFC 8098.
    Opened {
        /// Who, as an address.
        by: String,
        /// `displayed`, `deleted`, `dispatched`, `processed`, `denied` or `failed`.
        doing: String,
        /// The message it is about.
        about: About,
    },
    /// Somebody called the message spam, or something else is wrong with it: RFC 5965.
    Complaint {
        /// `abuse`, `fraud`, `virus`, `not-spam`, `auth-failure`, `other`.
        kind: String,
        /// Whom the message went to, where it is said: many leave it out.
        to: Vec<String>,
        /// The message it is about.
        about: About,
    },
}

/// The message a report is about, as far as the report says it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct About {
    /// Its message id without `<` and `>`: look for it among those you have sent.
    pub id: Option<String>,
    /// Its subject.
    pub subject: Option<String>,
    /// What the sender gave the mail server to know it again (ENVID).
    pub envelope: Option<String>,
}

/// What became of a message for one address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recipient {
    /// The address that was tried.
    pub email: String,
    /// The address the message was sent to, if it was passed on from there and that is known.
    pub first: Option<String>,
    /// What became of it.
    pub doing: Doing,
    /// The code of RFC 3463, such as `5.1.1`: `5` for good, `4` for now, `2` it was delivered.
    pub status: Option<String>,
    /// What the server said, such as `550 5.1.1 User unknown`.
    pub said: Option<String>,
}

impl Recipient {
    /// Whether it is of no use to send to this address again: it failed for good because of the address itself, not
    /// because of the message or for a full mailbox.
    pub fn is_dead(&self) -> bool {
        self.doing == Doing::Failed
            && self.status.as_deref().is_some_and(|status| {
                // 5.1: the address. 5.2.1: it takes none any more.
                matches!(
                    status,
                    "5.1.1" | "5.1.2" | "5.1.3" | "5.1.6" | "5.1.10" | "5.2.1" | "5.4.4"
                )
            })
    }
}

/// What became of a message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Doing {
    /// It was not delivered and will not be.
    Failed,
    /// It was not delivered yet; the server goes on trying.
    Delayed,
    /// It was delivered.
    Delivered,
    /// It was given to a server that reports nothing more.
    Relayed,
    /// It was given to a list, and goes from there to others.
    Expanded,
}

impl Message {
    /// What this message reports about another, if it is a report. Anybody can write one: believe it only about a
    /// message you have sent, by its id.
    pub fn report(&self) -> Option<Report> {
        let of = |kinds: &[&str]| {
            self.attachments
                .iter()
                .find(|one| kinds.contains(&one.kind.as_str()) && one.place != Place::Alternative)
        };
        let mut about = self.about();
        if let Some(part) = of(&["message/delivery-status", "message/global-delivery-status"]) {
            let blocks = blocks(&part.bytes);
            let first = blocks.first();
            about.envelope = first.and_then(|block| block.get("original-envelope-id"));
            let recipients = blocks.iter().filter_map(recipient).collect();
            return Some(Report::Delivery {
                recipients,
                about,
                formal: true,
            });
        }
        let opened = [
            "message/disposition-notification",
            "message/global-disposition-notification",
        ];
        if let Some(part) = of(&opened) {
            let block = blocks(&part.bytes).into_iter().next()?;
            if let Some(id) = block.get("original-message-id") {
                about.id = Some(bare_id(&id));
            }
            let doing = block.get("disposition").unwrap_or_default();
            let doing = doing.rsplit(';').next().unwrap_or_default();
            let doing = doing
                .split('/')
                .next()
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            let by = block.get("final-recipient").unwrap_or_default();
            return Some(Report::Opened {
                by: untyped(&by),
                doing,
                about,
            });
        }
        if let Some(part) = of(&["message/feedback-report"]) {
            let block = blocks(&part.bytes).into_iter().next()?;
            return Some(Report::Complaint {
                kind: block
                    .get("feedback-type")
                    .unwrap_or_default()
                    .to_ascii_lowercase(),
                to: block
                    .all("original-rcpt-to")
                    .map(|to| bare_id(&to))
                    .collect(),
                about,
            });
        }
        self.informal(about)
    }

    /// The message a report is about: it stands behind the report, whole or only its header.
    fn about(&self) -> About {
        let inner = self
            .attachments
            .iter()
            .find_map(|one: &Attachment| match one.kind.as_str() {
                "message/rfc822" | "message/global" => one.message.as_deref().cloned(),
                "text/rfc822-headers" | "message/global-headers" => {
                    let limits = Limits::default();
                    let mut room = Room {
                        left: limits.decoded,
                        limits,
                    };
                    internet(&one.bytes, &mut room).ok()
                }
                _ => None,
            });
        inner.map_or_else(About::default, |inner| About {
            id: inner.id,
            subject: (!inner.subject.is_empty()).then_some(inner.subject),
            envelope: None,
        })
    }

    /// Servers that write a letter for people only: Exim, qmail and others.
    fn informal(&self, mut about: About) -> Option<Report> {
        let from = self
            .from
            .first()
            .map(|one| one.email.to_lowercase())
            .unwrap_or_default();
        let user = from.split('@').next().unwrap_or_default();
        let post = matches!(
            user,
            "mailer-daemon" | "postmaster" | "mail-daemon" | "mailerdaemon"
        );
        let nobody = self
            .field("Return-Path")
            .is_some_and(|path| path.trim() == "<>");
        let named = self.field("X-Failed-Recipients");
        let subject = self.subject.to_lowercase();
        let says = crate::words::FAILED
            .iter()
            .any(|words| subject.starts_with(words));
        if named.is_none() && !(says && (post || nobody)) {
            return None;
        }
        let mut recipients = Vec::new();
        let mut add = |email: &str, said: &str| {
            let email = email.trim_matches(['<', '>', ':', ',', ';', '"', '\'', '(', ')', '.']);
            let known = recipients
                .iter()
                .any(|one: &Recipient| one.email.eq_ignore_ascii_case(email));
            if known || email.len() > 320 || recipients.len() >= 1000 {
                return;
            }
            let status = status_in(said);
            recipients.push(Recipient {
                email: email.to_owned(),
                first: None,
                doing: if status
                    .as_deref()
                    .is_some_and(|status| status.starts_with('4'))
                {
                    Doing::Delayed
                } else {
                    Doing::Failed
                },
                status,
                said: (!said.is_empty()).then(|| said.to_owned()),
            });
        };
        // What the server says about an address stands in the lines below it, up to an empty one.
        let lines: Vec<&str> = self.text.lines().map(str::trim).take(2000).collect();
        let below = |at: usize| -> String {
            let said = lines.iter().skip(at + 1).skip_while(|line| line.is_empty());
            let said = said.take_while(|line| !line.is_empty()).take(6).copied();
            let said: String = said
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(1000)
                .collect();
            said
        };
        if let Some(named) = named {
            for email in named.split([',', ' ']).filter(|email| email.contains('@')) {
                let at = lines.iter().position(|line| line.contains(email));
                add(email, &at.map(below).unwrap_or_default());
            }
        } else {
            for (at, line) in lines.iter().enumerate() {
                // The message itself follows: its addresses are not those that failed.
                if line.starts_with("---") || line.starts_with("Received:") {
                    break;
                }
                let email = line.split_whitespace().next().unwrap_or_default();
                let alone = email.len() == line.len() || line.starts_with('<');
                if alone && email.contains('@') {
                    add(email, &below(at));
                }
            }
        }
        if about.id.is_none() {
            // qmail and Exim copy the message below: its header is text here.
            let copied = lines.iter().find_map(|line| {
                line.get(..11)
                    .filter(|head| head.eq_ignore_ascii_case("message-id:"))
                    .and(line.get(11..))
            });
            about.id = copied.map(bare_id).filter(|id| id.contains('@'));
        }
        Some(Report::Delivery {
            recipients,
            about,
            formal: false,
        })
    }
}

/// Fields up to an empty line.
struct Block(Vec<(String, String)>);

impl Block {
    fn get(&self, name: &str) -> Option<String> {
        self.0
            .iter()
            .find(|one| one.0 == name)
            .map(|one| one.1.clone())
    }

    fn all(&self, name: &str) -> impl Iterator<Item = String> {
        self.0
            .iter()
            .filter(move |one| one.0 == name)
            .map(|one| one.1.clone())
    }
}

fn blocks(bytes: &[u8]) -> Vec<Block> {
    let text = crate::letters::read(bytes, None, None).text;
    let mut all = Vec::new();
    let mut block: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            if !block.is_empty() {
                all.push(Block(std::mem::take(&mut block)));
            }
            continue;
        }
        if line.starts_with([' ', '\t']) {
            if let Some(last) = block.last_mut() {
                last.1.push(' ');
                last.1.push_str(line.trim());
            }
        } else if let Some((name, value)) = line.split_once(':') {
            block.push((name.trim().to_ascii_lowercase(), value.trim().to_owned()));
        }
    }
    if !block.is_empty() {
        all.push(Block(block));
    }
    all
}

/// `rfc822; ann@example.com` as `ann@example.com`.
fn untyped(text: &str) -> String {
    let value = text.split_once(';').map_or(text, |two| two.1);
    bare_id(value)
}

fn bare_id(text: &str) -> String {
    let text = text.trim();
    let text = text.strip_prefix('<').unwrap_or(text);
    text.strip_suffix('>').unwrap_or(text).trim().to_owned()
}

fn recipient(block: &Block) -> Option<Recipient> {
    let last = block.get("final-recipient").map(|one| untyped(&one));
    let first = block.get("original-recipient").map(|one| untyped(&one));
    let email = last.or_else(|| first.clone())?;
    let status = block.get("status").and_then(|status| status_in(&status));
    let said = block.get("diagnostic-code");
    let said = said.map(|said| {
        said.split_once(';')
            .map_or(said.as_str(), |two| two.1)
            .trim()
            .to_owned()
    });
    let action = block.get("action").unwrap_or_default().to_ascii_lowercase();
    let doing = match action.split([' ', '(', ';']).next().unwrap_or_default() {
        "delayed" => Doing::Delayed,
        "delivered" => Doing::Delivered,
        "relayed" => Doing::Relayed,
        "expanded" => Doing::Expanded,
        "failed" => Doing::Failed,
        // It must be there; the code says it too.
        _ => match status.as_deref().and_then(|status| status.chars().next()) {
            Some('2') => Doing::Delivered,
            Some('4') => Doing::Delayed,
            _ => Doing::Failed,
        },
    };
    Some(Recipient {
        first: first.filter(|first| !first.eq_ignore_ascii_case(&email)),
        email,
        doing,
        // Many servers write 5.0.0 here and the true code into what they say.
        status: match status {
            Some(status) if status.ends_with(".0.0") => {
                let better = said.as_deref().and_then(status_in);
                let same = better.filter(|better| better.chars().next() == status.chars().next());
                same.or(Some(status))
            }
            other => other.or_else(|| said.as_deref().and_then(status_in)),
        },
        said,
    })
}

/// The first code such as `5.1.1` in a text.
fn status_in(text: &str) -> Option<String> {
    text.split(|c: char| !c.is_ascii_digit() && c != '.')
        .find_map(|word| {
            let word = word.trim_matches('.');
            let mut parts = word.split('.');
            let class = parts.next()?;
            let numbers = [parts.next()?, parts.next()?];
            let good = matches!(class, "2" | "4" | "5")
                && parts.next().is_none()
                && numbers.iter().all(|one| (1..=3).contains(&one.len()));
            good.then(|| word.to_owned())
        })
}
