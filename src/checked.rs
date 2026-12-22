//! What one's own mail server found out about the sender: `Authentication-Results`, RFC 8601.

use crate::message::Message;

/// What your own mail server wrote about where a message comes from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Checked {
    /// Whether the domain in `from` is the true one.
    pub sender: Sender,
    /// All that the server wrote, in its order.
    pub checks: Vec<Check>,
    /// How many further fields with the name of your server were not read: only the first counts, for the others may
    /// come with the message.
    pub ignored: usize,
}

/// Whether the domain of the sender is the true one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Sender {
    /// Your server found nothing, or has not looked, or its field is missing. Take it for false.
    #[default]
    Unsaid,
    /// Your server found that it does not come from the domain it names.
    False,
    /// It comes from this domain, or was signed by it. It says nothing about who writes there: at `gmail.com` that may
    /// be anybody, and an account may be stolen.
    True(String),
}

/// One thing the server looked at.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Check {
    /// `spf`, `dkim`, `dmarc`, `arc` or another, in small letters.
    pub method: String,
    /// `pass`, `fail`, `none`, `softfail`, `neutral`, `temperror`, `permerror` or another, in small letters.
    pub result: String,
    /// What it looked at, such as `header.from` and `example.com`. Names in small letters.
    pub about: Vec<(String, String)>,
}

impl Check {
    /// What it looked at under this name.
    pub fn about(&self, name: &str) -> Option<&str> {
        self.about
            .iter()
            .find(|one| one.0 == name)
            .map(|one| one.1.as_str())
    }
}

impl Message {
    /// What your own mail server found out about the sender. `server` is the name it writes at the beginning of its
    /// `Authentication-Results`, such as `mx.example.com`; empty for Microsoft 365, which writes none.
    ///
    /// Anybody can write such a field into a message he sends. The server puts its own above all others, and must take
    /// away those that come with its name: send yourself one to see that it does. Fields of other servers do not count.
    pub fn checked(&self, server: &str) -> Checked {
        let mut found = Checked::default();
        let mut first = true;
        for value in self.all_fields("Authentication-Results") {
            let Some(checks) = parse(value, server) else {
                continue;
            };
            if first {
                found.checks = checks;
                first = false;
            } else {
                found.ignored += 1;
            }
        }
        found.sender = self.sender_by(&found.checks);
        found
    }

    fn sender_by(&self, checks: &[Check]) -> Sender {
        // With two addresses, or two fields, another may have been looked at than people are shown.
        let fields = self.all_fields("From").count();
        let [from] = self.from.as_slice() else {
            return Sender::Unsaid;
        };
        let domain = from.domain();
        if domain.is_empty() || fields > 1 {
            return Sender::Unsaid;
        }
        let same = |check: &Check, names: &[&str]| {
            names
                .iter()
                .filter_map(|name| check.about(name))
                .any(|value| {
                    let value = value.rsplit('@').next().unwrap_or_default();
                    let value = value
                        .trim_matches(['"', '<', '>', '.'])
                        .to_ascii_lowercase();
                    // One above it may speak for it, but never one of a single word: nobody owns `com`.
                    value == domain
                        || value.contains('.')
                            && domain
                                .strip_suffix(&value)
                                .is_some_and(|head| head.ends_with('.'))
                })
        };
        let of = |method: &'static str| checks.iter().filter(move |check| check.method == method);
        let mut dmarc = of("dmarc").peekable();
        if dmarc.peek().is_some() {
            let mut good = true;
            let mut bad = false;
            for check in dmarc {
                // Without a name it is about the only one there is.
                let about = check.about("header.from").is_none_or(|value| {
                    let value = value.rsplit('@').next().unwrap_or_default();
                    value
                        .trim_matches(['"', '<', '>', '.'])
                        .eq_ignore_ascii_case(&domain)
                        || same(check, &["header.from"])
                });
                good &= check.result == "pass" && about;
                bad |= check.result == "fail";
            }
            if good {
                return Sender::True(domain);
            }
            if bad {
                return Sender::False;
            }
            // `none`: the domain asks for nothing. Then what follows says it as well.
        }
        // `header.i` names a user, and only the domain in `header.d` has signed it.
        let signed = of("dkim").any(|check| {
            let by = match check.about("header.d") {
                Some(_) => "header.d",
                None => "header.i",
            };
            check.result == "pass" && same(check, &[by])
        });
        let sent = of("spf").any(|check| {
            check.result == "pass" && same(check, &["smtp.mailfrom", "envelope-from"])
        });
        if signed || sent {
            Sender::True(domain)
        } else {
            Sender::Unsaid
        }
    }
}

/// Reads one field, if it is of this server.
fn parse(value: &str, server: &str) -> Option<Vec<Check>> {
    let value = uncomment(value);
    let mut parts = split(&value).into_iter();
    let mut checks = Vec::new();
    let first = parts.next()?;
    if server.trim().is_empty() {
        // The first piece must be a result already: with a name, it is of another server.
        checks.push(check(&first)?);
    } else {
        // Behind the name may stand a version.
        let name = first
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .trim_matches('"');
        let server = server.trim().trim_end_matches('.');
        if !name.trim_end_matches('.').eq_ignore_ascii_case(server) {
            return None;
        }
    }
    checks.extend(parts.filter_map(|part| check(&part)));
    Some(checks)
}

/// Takes the comments out: `(…)`, which may stand in each other and hold anything.
pub(crate) fn uncomment(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let (mut depth, mut quoted, mut escaped) = (0_usize, false, false);
    for letter in value.chars() {
        if escaped {
            escaped = false;
        } else if letter == '\\' && (quoted || depth > 0) {
            escaped = true;
        } else if letter == '"' && depth == 0 {
            quoted = !quoted;
        } else if letter == '(' && !quoted {
            depth += 1;
        } else if letter == ')' && !quoted && depth > 0 {
            depth -= 1;
            if !out.ends_with(' ') {
                out.push(' ');
            }
            continue;
        }
        // Many spaces are one.
        if depth == 0 && !(letter == ' ' && !quoted && out.ends_with(' ')) {
            out.push(letter);
        }
    }
    out
}

/// Parts at `;` that are not within quotes.
fn split(value: &str) -> Vec<String> {
    let mut quoted = false;
    let parts = value.split(|letter: char| {
        quoted ^= letter == '"';
        letter == ';' && !quoted
    });
    parts
        .map(|part| part.trim().to_owned())
        .filter(|part| !part.is_empty())
        .collect()
}

/// `dkim=pass reason="good" header.d=example.com`.
fn check(part: &str) -> Option<Check> {
    // Space may stand around the signs that join a name.
    let part = part.replace(" / ", "/").replace(" . ", ".");
    let mut quoted = false;
    let words = part.split(|letter: char| {
        quoted ^= letter == '"';
        letter.is_whitespace() && !quoted
    });
    // Around `=` may be space.
    let mut pairs: Vec<(String, String)> = Vec::new();
    let mut open = false;
    for word in words.filter(|word| !word.is_empty()) {
        if open {
            if let Some(last) = pairs.last_mut() {
                last.1.push_str(word.trim_matches('"'));
            }
            open = false;
        } else if let Some((name, value)) = word.split_once('=') {
            if name.is_empty() {
                // `name =value`.
                let last = pairs.last_mut()?;
                last.1.push_str(value.trim_matches('"'));
                open = value.is_empty();
            } else {
                pairs.push((
                    name.to_ascii_lowercase(),
                    value.trim_matches('"').to_owned(),
                ));
                open = value.is_empty();
            }
        } else {
            pairs.push((word.to_ascii_lowercase(), String::new()));
        }
    }
    let mut pairs = pairs.into_iter();
    let (method, result) = pairs.next()?;
    if result.is_empty() {
        return None;
    }
    Some(Check {
        // `dkim/1` names a version.
        method: method.split('/').next().unwrap_or_default().to_owned(),
        result: result.to_ascii_lowercase(),
        about: pairs.collect(),
    })
}
