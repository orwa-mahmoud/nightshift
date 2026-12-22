//! An item's review record: what a person said about its receipt, what the agent answered, and
//! whether the item was accepted or sent back. It is a Markdown file beside the receipt, written
//! only as a whole from what it holds, so the finished receipt itself is never touched.

use std::fmt::Write as _;

use crate::person::{Actor, COMPUTER};

/// What a comment is: kept as it is, answered by the agent, or work on the item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Note,
    Question,
    Request,
}

impl Kind {
    pub const WORDS: [&'static str; 3] = ["note", "question", "request"];

    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Note => "note",
            Self::Question => "question",
            Self::Request => "request",
        }
    }

    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "note" => Some(Self::Note),
            "question" => Some(Self::Question),
            "request" => Some(Self::Request),
            _ => None,
        }
    }
}

/// The agent's answer to a comment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub at: String,
    /// The commit that resolved it; empty when none did.
    pub commit: String,
    pub text: String,
}

/// One comment on a receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comment {
    pub id: String,
    pub kind: Kind,
    pub by: Actor,
    pub at: String,
    /// What it is about: the receipt's section, and the line in it when one was picked.
    pub on: String,
    pub text: String,
    pub replies: Vec<Reply>,
}

impl Comment {
    /// Whether it still waits for the agent: a question or a request with no reply. A note waits
    /// for nothing.
    #[must_use]
    pub fn open(&self) -> bool {
        self.kind != Kind::Note && self.replies.is_empty()
    }
}

/// What the person decided about the finished item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Accepted {
        by: Actor,
        at: String,
    },
    SentBack {
        by: Actor,
        at: String,
        reason: String,
        /// Where its revision went, in words: the next shift, a plan by name, the running shift.
        to: String,
        /// The id of the item that revises this one.
        revision: String,
    },
}

/// How an item stands in review, from its last verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    Waiting,
    Reviewed,
    SentBack,
}

impl Standing {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Reviewed => "reviewed",
            Self::SentBack => "sent-back",
        }
    }
}

/// An item's whole review record.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Review {
    pub comments: Vec<Comment>,
    pub verdicts: Vec<Verdict>,
}

impl Review {
    #[must_use]
    pub fn standing(&self) -> Standing {
        match self.verdicts.last() {
            None => Standing::Waiting,
            Some(Verdict::Accepted { .. }) => Standing::Reviewed,
            Some(Verdict::SentBack { .. }) => Standing::SentBack,
        }
    }

    /// How many comments still wait for the agent.
    #[must_use]
    pub fn open(&self) -> usize {
        self.comments.iter().filter(|c| c.open()).count()
    }
}

/// A line of text that would read as a heading or a field is written with a backslash before it.
fn guarded(text: &str) -> String {
    text.trim()
        .lines()
        .map(|line| {
            if line.starts_with('#') || line.starts_with("- ") || line.starts_with('\\') {
                format!("\\{line}")
            } else {
                line.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn unguarded(lines: &[&str]) -> String {
    lines
        .iter()
        .map(|line| line.strip_prefix('\\').unwrap_or(line))
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned()
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The fields that say who wrote a part: the person, and their computer when it has a name.
fn written_by(who: &Actor) -> String {
    let person = format!("- by: {}\n", one_line(&who.person));
    if who.computer.is_empty() {
        return person;
    }
    format!("{person}- {COMPUTER}: {}\n", one_line(&who.computer))
}

/// The record as the Markdown file that holds it, under the item's label.
#[must_use]
pub fn render(label: &str, review: &Review) -> String {
    let mut out = format!("# Review of {label}\n");
    for c in &review.comments {
        put!(
            out,
            "\n## Comment {}\n- kind: {}\n{}- at: {}\n- on: {}\n- state: {}\n\n{}\n",
            c.id,
            c.kind.word(),
            written_by(&c.by),
            c.at,
            one_line(&c.on),
            match (c.kind, c.open()) {
                (Kind::Note, _) => "kept",
                (_, true) => "open",
                (_, false) => "resolved",
            },
            guarded(&c.text)
        );
        for r in &c.replies {
            put!(out, "\n### Reply\n- at: {}\n", r.at);
            if !r.commit.is_empty() {
                let _ = writeln!(out, "- commit: {}", one_line(&r.commit));
            }
            put!(out, "\n{}\n", guarded(&r.text));
        }
    }
    for v in &review.verdicts {
        match v {
            Verdict::Accepted { by, at } => {
                put!(out, "\n## Accepted\n{}- at: {at}\n", written_by(by));
            }
            Verdict::SentBack {
                by,
                at,
                reason,
                to,
                revision,
            } => {
                put!(
                    out,
                    "\n## Sent back\n{}- at: {at}\n- to: {}\n- revision: {revision}\n\n{}\n",
                    written_by(by),
                    one_line(to),
                    guarded(reason)
                );
            }
        }
    }
    out
}

/// One `## ` or `### ` part of the file: its heading, its `- key: value` fields and its text.
struct Part<'a> {
    heading: &'a str,
    fields: Vec<(&'a str, &'a str)>,
    text: Vec<&'a str>,
}

impl Part<'_> {
    fn field(&self, key: &str) -> String {
        self.fields
            .iter()
            .find(|(k, _)| *k == key)
            .map_or_default(|(_, v)| (*v).to_owned())
    }

    fn who(&self) -> Actor {
        Actor::new(self.field("by"), self.field(COMPUTER))
    }
}

fn parts(markdown: &str) -> Vec<Part<'_>> {
    let mut out: Vec<Part<'_>> = Vec::new();
    // Fields come first under a heading; the first other line ends them.
    let mut in_fields = false;
    for line in markdown.lines() {
        if line.starts_with("## ") || line.starts_with("### ") {
            out.push(Part {
                heading: line,
                fields: Vec::new(),
                text: Vec::new(),
            });
            in_fields = true;
            continue;
        }
        let Some(part) = out.last_mut() else {
            continue;
        };
        let field = line
            .strip_prefix("- ")
            .and_then(|rest| rest.split_once(": "))
            .filter(|_| in_fields);
        if let Some((key, value)) = field {
            part.fields.push((key, value.trim()));
        } else {
            in_fields = in_fields && line.trim().is_empty() && part.fields.is_empty();
            part.text.push(line);
        }
    }
    out
}

/// The record a review file holds. Text that is not a record's part is left out; a file that
/// holds none reads as an empty record.
#[must_use]
pub fn parse(markdown: &str) -> Review {
    let mut review = Review::default();
    for part in parts(&markdown.replace("\r\n", "\n")) {
        if let Some(id) = part.heading.strip_prefix("## Comment ") {
            review.comments.push(Comment {
                id: id.trim().to_owned(),
                kind: Kind::parse(&part.field("kind")).unwrap_or(Kind::Note),
                by: part.who(),
                at: part.field("at"),
                on: part.field("on"),
                text: unguarded(&part.text),
                replies: Vec::new(),
            });
        } else if part.heading == "### Reply" {
            if let Some(comment) = review.comments.last_mut() {
                comment.replies.push(Reply {
                    at: part.field("at"),
                    commit: part.field("commit"),
                    text: unguarded(&part.text),
                });
            }
        } else if part.heading == "## Accepted" {
            review.verdicts.push(Verdict::Accepted {
                by: part.who(),
                at: part.field("at"),
            });
        } else if part.heading == "## Sent back" {
            review.verdicts.push(Verdict::SentBack {
                by: part.who(),
                at: part.field("at"),
                reason: unguarded(&part.text),
                to: part.field("to"),
                revision: part.field("revision"),
            });
        }
    }
    review
}

/// The item that revises a finished one: its title, a link back, the reason, and the finished
/// item's criteria with the reason added as one more.
#[must_use]
pub fn revision_item(
    id: &str,
    title: &str,
    origin: &str,
    by: &Actor,
    reason: &str,
    criteria: &[String],
) -> String {
    let reason = one_line(reason);
    let mut out = format!(
        "- [ ] **Revision of {}** <!-- id: {id} -->\n  - Revises {origin}.\n  - Sent back by {}: {reason}\n  - Done when:\n",
        title.trim_end_matches('.'),
        one_line(&by.to_string())
    );
    for (n, criterion) in criteria.iter().chain(std::iter::once(&reason)).enumerate() {
        let _ = writeln!(out, "    {}. {}", n + 1, one_line(criterion));
    }
    out
}

/// What a shift is told about a comment that waits for it.
#[must_use]
pub fn notice(run: &str, label: &str, item: &str, comment: &Comment) -> String {
    let (what, then) = match comment.kind {
        Kind::Request => (
            "asks for work on",
            "Do it as part of this shift, then say what changed",
        ),
        _ => ("asks about", "Answer it"),
    };
    format!(
        "The owner {what} the receipt of '{label}' (shift {run}), on \"{}\": {}\n{then} with `ns review reply --shift {run} --item {item} --comment {} --text \"<your reply>\"`, adding `--commit <sha>` when a commit resolved it.",
        comment.on,
        one_line(&comment.text),
        comment.id
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Review {
        Review {
            comments: vec![
                Comment {
                    id: "k3f9".into(),
                    kind: Kind::Question,
                    by: Actor::new("Mina", "laptop"),
                    at: "2026-12-13 09:10 (UTC+04:00)".into(),
                    on: "Verification — `npm test`".into(),
                    text: "Why did it fail the first time?\n\n## not a heading\n- by: nobody"
                        .into(),
                    replies: vec![Reply {
                        at: "2026-12-13 10:02 (UTC+04:00)".into(),
                        commit: "abc1234".into(),
                        text: "A stale cache.".into(),
                    }],
                },
                Comment {
                    id: "n1ot".into(),
                    kind: Kind::Note,
                    by: Actor::new("Mina", ""),
                    at: "2026-12-13 09:12 (UTC+04:00)".into(),
                    on: "Evidence".into(),
                    text: "Nice picture.".into(),
                    replies: Vec::new(),
                },
                Comment {
                    id: "r2eq".into(),
                    kind: Kind::Request,
                    by: Actor::new("Sam", ""),
                    at: "2026-12-13 09:15 (UTC+04:00)".into(),
                    on: "Not verified".into(),
                    text: "Check it on Windows.".into(),
                    replies: Vec::new(),
                },
            ],
            verdicts: vec![
                Verdict::Accepted {
                    by: Actor::new("Mina", ""),
                    at: "2026-12-13 11:00 (UTC+04:00)".into(),
                },
                Verdict::SentBack {
                    by: Actor::new("Sam", "desk"),
                    at: "2026-12-13 12:00 (UTC+04:00)".into(),
                    reason: "The heading is still wrong\nin the PDF export.".into(),
                    to: "the next shift".into(),
                    revision: "r4k2".into(),
                },
            ],
        }
    }

    #[test]
    fn a_record_reads_back_as_it_was_written() {
        let review = sample();
        let text = render("2. Keep the heading.", &review);
        assert!(text.starts_with("# Review of 2. Keep the heading.\n"));
        assert_eq!(parse(&text), review);
        // What a person wrote cannot pass for a part of the record.
        assert_eq!(text.matches("\n## ").count(), 5, "{text}");
        assert_eq!(parse(""), Review::default());
    }

    #[test]
    fn only_a_question_or_a_request_with_no_reply_waits_for_the_agent() {
        let review = sample();
        assert_eq!(
            review
                .comments
                .iter()
                .map(Comment::open)
                .collect::<Vec<_>>(),
            [false, false, true]
        );
        assert_eq!(review.open(), 1);
        assert_eq!(
            review.standing(),
            Standing::SentBack,
            "the last verdict stands"
        );
        assert_eq!(Review::default().standing(), Standing::Waiting);
    }

    #[test]
    fn a_revision_carries_the_reason_as_one_more_criterion() {
        let item = revision_item(
            "r4k2",
            "2. Keep the heading.",
            "[item aa11](../shifts/night/receipts/02-keep-aa11.md) of shift night",
            &Actor::new("Sam", "desk"),
            "The heading is still wrong\nin the PDF export.",
            &["The export keeps its heading.".into()],
        );
        assert_eq!(
            item,
            "- [ ] **Revision of 2. Keep the heading** <!-- id: r4k2 -->\n  - Revises [item aa11](../shifts/night/receipts/02-keep-aa11.md) of shift night.\n  - Sent back by Sam (desk): The heading is still wrong in the PDF export.\n  - Done when:\n    1. The export keeps its heading.\n    2. The heading is still wrong in the PDF export.\n"
        );
        assert_eq!(
            crate::done_criteria::in_body(&item.lines().skip(1).collect::<Vec<_>>()).len(),
            2
        );
    }
}
