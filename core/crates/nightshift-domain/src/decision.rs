//! A parked decision: one parking-lot bullet read into its title, status, who answered, the rest
//! of its prose and its `Default:` and `Rollback:` lines, and the file it is written as.

mod answers;
mod titles;

use std::sync::LazyLock;

use regex::Regex;

use crate::record;
use answers::{given, written_in, Follows, BY, MARKER};
use titles::Labels;

pub use answers::{
    answered_in, answered_parts, answerer, dates_in, last_answer, said_in, settled, standing,
    with_answerer, State, ANSWER_HEADING,
};
pub(crate) use titles::capitalised;
pub use titles::{
    as_written, headline, is_notice_title, is_revival_title, shown_title, tags_of, TAGS,
};

/// The separator between the parts of a parking-lot bullet.
pub const SEPARATOR: &str = " · ";

/// A part that only names the item a bullet is about, as in `Item 25 · <question> · …`.
static ITEM_ONLY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^item [0-9]+:?$").expect("compiles"));

static JOIN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[ \t]*\r?\n[ \t]*").expect("compiles"));

/// A date as records write one, and the time and zone that may follow it.
const DATE: &str = "[0-9]{4}-(?:0[1-9]|1[0-2])-(?:0[1-9]|[12][0-9]|3[01])";

const TIME: &str = r"(?:[ T](?:[01][0-9]|2[0-3]):[0-5][0-9](?::[0-5][0-9])?(?: ?(?:\(UTC[+-][0-9]{2}:[0-9]{2}\)|[+-][0-9]{2}:[0-9]{2}|Z))?)?";

/// The header field that holds a record's priority, and the one that holds its tags.
pub const PRIORITY: &str = "priority";

/// The default a question ships with: a `**Default:**` line of its own, or `· Default:` after the
/// question, as the app reads it.
static DEFAULT_APPLIED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(?:^|\n|·)[ \t]*(?:\*\*)?default(?: applied)?(?:\*\*)?:(?:\*\*)?[ \t]*(\S[^\n]*)",
    )
    .expect("compiles")
});

/// Whether a record with this `kind` and title is a notice, in either form it has been written:
/// `kind: notice`, or the older `[notice]` title, whatever kind and status that record carries.
/// A notice is information: it is never a question, open or answered.
#[must_use]
pub fn is_notice_record(kind: &str, title: &str) -> bool {
    kind.trim() == "notice" || is_notice_title(title)
}

/// A bullet read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bullet {
    pub title: String,
    pub status: String,
    pub by: String,
    pub rest: String,
    pub markers: Vec<String>,
    /// The priority and the tags it names, as written; empty when it names none.
    pub priority: String,
    pub tags: String,
}

/// Whether a line is a `Default:` or `Rollback:` line.
#[must_use]
pub fn is_marker(line: &str) -> bool {
    MARKER.is_match(line)
}

/// The default the decision file `text` applies until it is answered; empty when it names none.
/// Answers under `## Answer` are left out, as the app leaves them out.
#[must_use]
pub fn applied_default(text: &str) -> String {
    let text = text.replace("\r\n", "\n");
    let asked = text.split(ANSWER_HEADING).next().unwrap_or_default();
    DEFAULT_APPLIED
        .captures(asked)
        .and_then(|found| found.get(1))
        .map_or_default(|written| written.as_str().trim().to_owned())
}

/// Read a bullet, or an entry under a heading of its own, which titles it. A line break and the
/// indentation after it read as one space; the last disposition is the one that counts; with none
/// the decision is open.
#[must_use]
pub fn parse(bullet: &str) -> Bullet {
    let bullet = &*crate::inbox::as_bullet(bullet);
    let (mut markers, mut prose_lines) = (Vec::new(), Vec::new());
    let mut labels = Labels::default();
    for line in bullet.split('\n') {
        let line = crate::line_ends::bare(line);
        if is_marker(line) {
            markers.push(line.to_owned());
        } else if !labels.takes(line) {
            prose_lines.push(line);
        }
    }
    let written = prose_lines.join("\n");
    let prose = JOIN.replace_all(&written, " ");
    let prose = prose.strip_prefix("- ").unwrap_or(&prose);
    let prose = prose.trim_start_matches(' ').trim_end_matches(' ');
    let kept = prose
        .split(SEPARATOR)
        .enumerate()
        .filter(|(at, part)| *at == 0 || !labels.takes(part))
        .map(|(_, part)| part)
        .collect::<Vec<_>>()
        .join(SEPARATOR);
    let prose = kept.as_str();
    let (mut title, mut rest) = match prose.find(SEPARATOR) {
        Some(at) => (&prose[..at], &prose[at + SEPARATOR.len()..]),
        None => (prose, ""),
    };
    // The decision's record already names its item; the question is the title.
    if is_item_only(title) && !rest.is_empty() {
        (title, rest) = match rest.find(SEPARATOR) {
            Some(at) => (&rest[..at], &rest[at + SEPARATOR.len()..]),
            None => (rest, ""),
        };
    }
    let mut parsed = Bullet {
        title: title.trim_matches(' ').to_owned(),
        status: "open".to_owned(),
        by: String::new(),
        rest: rest.trim_matches(' ').to_owned(),
        markers,
        priority: labels.priority,
        tags: labels.tags,
    };
    // An answer is read from the lines as written, and may stand at the end of the entry's
    // `Default:` line as well.
    let markers = parsed.markers.join("\n");
    let found = [written.as_str(), markers.as_str()]
        .into_iter()
        .find_map(|words| Some((written_in(words)?, words)));
    if let Some((found, words)) = found {
        found.status.clone_into(&mut parsed.status);
        parsed.by = given(words, &found).by;
    }
    parsed
}

/// A line that is no part of the paragraph above it: a blank one, or one of a list, a quote, a
/// table, a heading or a code block.
static BLOCK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:$|[-*+] |[>|]|#+ |[0-9]+[.)] |```)").expect("compiles"));

fn body(title: &str, rest: &str, markers: &[String]) -> String {
    let mut out = format!("# {title}\n");
    if !rest.is_empty() || !markers.is_empty() {
        out.push('\n');
    }
    if !rest.is_empty() {
        out.push_str(rest);
        out.push('\n');
    }
    if !rest.is_empty() && !markers.is_empty() {
        out.push('\n');
    }
    if !markers.is_empty() {
        out.push_str(&markers.join("\n"));
        out.push('\n');
    }
    out
}

/// Who decided, as the record's header says it.
pub const DECIDED_BY: &str = "decided-by";
/// How it was decided: asked, asked to choose, or nobody asked.
pub const HOW: &str = "how";
/// The agent that wrote the record, by its program and model.
pub const RECORDED_BY: &str = "recorded-by";
/// The person a recorded decision was written down for, or who asked the agent to choose.
pub const FOR: &str = "for";
/// The person who approved a decision an agent made.
pub const CONFIRMED_BY: &str = "confirmed-by";

/// The person decided.
pub const PERSON: &str = "person";
/// An agent decided.
pub const AGENT: &str = "agent";
/// The person was asked, in the app or in a conversation.
pub const ASKED: &str = "asked";
/// The person asked the agent to choose.
pub const ASKED_TO_CHOOSE: &str = "asked-to-choose";
/// The agent chose a default with nobody asked.
pub const NOBODY_ASKED: &str = "nobody-asked";

/// Who made a decision, and who wrote it down. Empty `decided_by` is a record from before this
/// was kept: nothing is guessed for it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Maker {
    pub decided_by: String,
    pub how: String,
    pub recorded_by: String,
    pub for_person: String,
    pub confirmed_by: String,
}

impl Maker {
    /// The maker a record names; `None` when it names none.
    #[must_use]
    pub fn of(text: &str) -> Option<Self> {
        let decided_by = record::get(text, DECIDED_BY);
        (!decided_by.is_empty()).then(|| Self {
            decided_by,
            how: record::get(text, HOW),
            recorded_by: record::get(text, RECORDED_BY),
            for_person: record::get(text, FOR),
            confirmed_by: record::get(text, CONFIRMED_BY),
        })
    }

    /// Whether an agent made it.
    #[must_use]
    pub fn by_agent(&self) -> bool {
        self.decided_by == AGENT
    }

    /// Who answers a decision that an agent made and wrote down; `None` for a person's, or for an agent
    /// nobody could name.
    #[must_use]
    pub fn answerer(&self) -> Option<crate::person::Actor> {
        (self.by_agent() && !self.recorded_by.is_empty())
            .then(|| crate::person::Actor::new(&*self.recorded_by, ""))
    }

    /// Whether the person has not confirmed a default the agent chose with nobody asked.
    #[must_use]
    pub fn unconfirmed(&self) -> bool {
        self.by_agent() && self.how == NOBODY_ASKED && self.confirmed_by.is_empty()
    }
}

/// The agent as a person reads it: the program, the model the host recorded when it named one,
/// and the character the plan gave it.
#[must_use]
pub fn named_agent(program: &str, model: &str, character: &str) -> String {
    if program.is_empty() {
        return String::new();
    }
    let mut name = if model.is_empty() {
        program.to_owned()
    } else {
        format!("{program} ({model})")
    };
    if !character.is_empty() {
        name.push_str(" as ");
        name.push_str(character);
    }
    name
}

/// The header fields of `maker`, in the order a new record writes them.
#[must_use]
pub fn maker_fields(maker: &Maker) -> Vec<(&'static str, &str)> {
    let mut fields = Vec::new();
    if maker.decided_by.is_empty() {
        return fields;
    }
    fields.push((DECIDED_BY, maker.decided_by.as_str()));
    if !maker.how.is_empty() {
        fields.push((HOW, maker.how.as_str()));
    }
    if !maker.recorded_by.is_empty() {
        fields.push((RECORDED_BY, maker.recorded_by.as_str()));
    }
    if !maker.for_person.is_empty() {
        fields.push((FOR, maker.for_person.as_str()));
    }
    if !maker.confirmed_by.is_empty() {
        fields.push((CONFIRMED_BY, maker.confirmed_by.as_str()));
    }
    fields
}

/// `text` with `maker` in its header. A record that named none stays as it is when `maker` is empty.
#[must_use]
pub fn with_maker(text: &str, maker: &Maker) -> Option<String> {
    let mut text = text.to_owned();
    for (key, value) in [
        (DECIDED_BY, maker.decided_by.as_str()),
        (HOW, maker.how.as_str()),
        (RECORDED_BY, maker.recorded_by.as_str()),
        (FOR, maker.for_person.as_str()),
        (CONFIRMED_BY, maker.confirmed_by.as_str()),
    ] {
        if value.is_empty() && record::get(&text, key).is_empty() {
            continue;
        }
        text = record::set(&text, key, value)?;
    }
    Some(text)
}

/// The maker after the person answers. An older record that named none stays without one.
/// Approving a default an agent chose with nobody asked keeps who made it first and names who
/// confirmed it. Putting that default off leaves who made it, still unconfirmed. Any other answer
/// to that default is the person's. A conversation's record keeps who it already names.
#[must_use]
pub fn after_person_answer(text: &str, status: &str, person: &str) -> Option<Maker> {
    let maker = Maker::of(text)?;
    if maker.how == NOBODY_ASKED && maker.by_agent() {
        if status == "approved" {
            return Some(Maker {
                confirmed_by: person.to_owned(),
                ..maker
            });
        }
        if status == crate::ask::PUT_OFF {
            return None;
        }
        return Some(Maker {
            decided_by: PERSON.to_owned(),
            how: ASKED.to_owned(),
            ..Maker::default()
        });
    }
    None
}

/// What a new decision file records about where it was parked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Context {
    pub run: String,
    /// The item as a person reads it, or empty.
    pub item: String,
    pub created: String,
    /// When it was answered; empty for one answered when it was parked.
    pub answered: String,
    /// Who decided; empty on a record migrated from an old list.
    pub maker: Maker,
}

/// A new decision file's text.
#[must_use]
pub fn decision_file(bullet: &Bullet, context: &Context) -> String {
    let open = bullet.status == "open";
    let mut fields: Vec<(&str, &str)> = vec![("kind", "decision"), ("shift", &context.run)];
    if !context.item.is_empty() {
        fields.push(("item", &context.item));
    }
    fields.push(("status", &bullet.status));
    for (name, value) in [(PRIORITY, &bullet.priority), (TAGS, &bullet.tags)] {
        if !value.is_empty() {
            fields.push((name, value));
        }
    }
    if !open && !bullet.by.is_empty() {
        fields.push((BY, &bullet.by));
    }
    fields.extend(maker_fields(&context.maker));
    fields.push(("created", &context.created));
    if !open {
        let answered = Some(&context.answered).filter(|at| !at.is_empty());
        fields.push(("answered", answered.unwrap_or(&context.created)));
    }
    record::write(&fields, &body(&bullet.title, &bullet.rest, &bullet.markers))
}

/// The header field that says where a decision was made that nobody parked.
pub const MADE: &str = "made";

/// A decision a person made in a conversation, with nothing parked for it before.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Made<'a> {
    pub title: &'a str,
    /// Why they decided so, and what they turned down; each empty when they did not say.
    pub why: &'a str,
    pub rejected: &'a str,
    /// The label of the conversation; empty when nothing names it.
    pub conversation: &'a str,
    /// The shift the conversation worked; empty when it worked none.
    pub shift: &'a str,
    /// Who decided, and who wrote it down.
    pub maker: Maker,
}

/// The record of a decision made in a conversation, before its answer: the reason, what was turned
/// down and how to open the conversation, below its title.
#[must_use]
pub fn made(made: &Made<'_>, priority: &str, tags: &str, created: &str) -> String {
    let opener = Some(made.conversation)
        .filter(|label| !label.is_empty())
        .map_or_default(|label| format!("`{}`", crate::shared_text::opener(label)));
    let rest = [
        ("Why", made.why),
        ("Turned down", made.rejected),
        ("Conversation", &opener),
    ]
    .iter()
    .filter(|(_, said)| !said.is_empty())
    .map(|(name, said)| format!("**{name}:** {said}"))
    .collect::<Vec<_>>()
    .join("\n\n");
    let mut fields = vec![("kind", "decision")];
    if !made.shift.is_empty() {
        fields.push(("shift", made.shift));
    }
    fields.push(("status", "open"));
    for (name, value) in [(PRIORITY, priority), (TAGS, tags)] {
        if !value.is_empty() {
            fields.push((name, value));
        }
    }
    fields.push((MADE, "conversation"));
    fields.extend(maker_fields(&made.maker));
    fields.push(("created", created));
    record::write(&fields, &body(made.title, &rest, &[]))
}

/// A new notice file's text: no status, who or answer, since a notice asks nothing.
#[must_use]
pub fn notice_file(bullet: &Bullet, context: &Context) -> String {
    let mut fields: Vec<(&str, &str)> = vec![("kind", "notice"), ("shift", &context.run)];
    if !context.item.is_empty() {
        fields.push(("during", &context.item));
    }
    fields.push(("created", &context.created));
    record::write(&fields, &body(&bullet.title, &bullet.rest, &bullet.markers))
}

/// A decision file's prose below its title, markers left out, as one line.
#[must_use]
pub fn prose(text: &str) -> String {
    record::body(text)
        .lines()
        .skip(1)
        .filter(|line| !is_marker(line))
        .map(|line| line.trim_end_matches('\r').trim_matches([' ', '\t']))
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// A title that only names the item its decision is about, as in `Item 25`.
#[must_use]
pub fn is_item_only(title: &str) -> bool {
    ITEM_ONLY.is_match(title.trim_matches(' '))
}

/// A decision file's title: the first line of its body without `# `.
#[must_use]
pub fn title(text: &str) -> String {
    let body = record::body(text);
    let first = body
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or_default();
    first.strip_prefix("# ").unwrap_or(first).to_owned()
}

/// The id at the end of a decision file's name: four letters or digits, a letter among them, so that a
/// year is none.
#[must_use]
pub fn file_id(name: &str) -> Option<String> {
    let base = name.strip_suffix(".md").unwrap_or(name);
    let id = base.rsplit_once('-').map_or(base, |(_, id)| id);
    let b = id.as_bytes();
    (b.len() == 4
        && b.iter().any(u8::is_ascii_lowercase)
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()))
    .then(|| id.to_owned())
}

/// Whether a decision file is a notice: `kind: notice`, or an older notice written as a decision.
#[must_use]
pub fn is_notice(text: &str) -> bool {
    if record::get(text, "kind") == "notice" {
        return true;
    }
    let body = record::body(text);
    let first = body.split('\n').next().unwrap_or_default();
    let first = crate::line_ends::bare(first);
    is_notice_title(first.strip_prefix("# ").unwrap_or(first))
}

/// A decision file as the parking-lot bullet a reader expects, with its markers after it; empty
/// for a notice or a file with no title. An answered decision ends with its disposition unless its
/// prose already carries one.
#[must_use]
pub fn bullet(text: &str) -> String {
    if is_notice(text) {
        return String::new();
    }
    let body = record::body(text);
    if body.is_empty() {
        return String::new();
    }
    let (title, prose, markers) = split_body(&body);
    if title.is_empty() {
        return String::new();
    }
    // A word that opens the prose settles an entry only where it opens the entry.
    let suffix = if written_in(&prose).is_some_and(|found| found.follows != Follows::Entry) {
        String::new()
    } else {
        disposition_suffix(
            &record::get(text, "status"),
            &answerer(text).to_string(),
            &record::get(text, "answered"),
        )
    };
    let mut out = format!("- {title}");
    if !prose.is_empty() {
        out.push_str(SEPARATOR);
        out.push_str(&prose);
    }
    out.push_str(&suffix);
    out.push('\n');
    for marker in markers {
        out.push_str(&marker);
        out.push('\n');
    }
    out
}

/// A decision body's title, its prose as one line, and its marker lines.
fn split_body(body: &str) -> (String, String, Vec<String>) {
    let (mut title, mut prose, mut markers) = (String::new(), String::new(), Vec::new());
    for (index, line) in body.split_terminator('\n').enumerate() {
        let line = crate::line_ends::bare(line);
        if index == 0 {
            line.strip_prefix("# ")
                .unwrap_or(line)
                .trim_matches(' ')
                .clone_into(&mut title);
        } else if is_marker(line) {
            markers.push(line.to_owned());
        } else if !line.is_empty() {
            if !prose.is_empty() {
                prose.push(' ');
            }
            prose.push_str(line);
        }
    }
    (title, prose, markers)
}

/// The disposition an answered decision's bullet ends with, from its record's fields.
fn disposition_suffix(status: &str, by: &str, answered: &str) -> String {
    let state = State::of(status);
    let with_answer = |mut s: String| {
        if !answered.is_empty() {
            s.push(' ');
            s.push_str(answered);
        }
        s
    };
    match state {
        State::Approved | State::FollowUp | State::Later | State::Answered => {
            let mut s = format!("{SEPARATOR}answered by");
            if !by.is_empty() {
                s.push(' ');
                s.push_str(by);
            }
            s.push(':');
            with_answer(s)
        }
        State::Rejected => with_answer(format!("{SEPARATOR}rejected-because")),
        State::Ignored => format!("{SEPARATOR}ignored"),
        State::Open => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::answers::{answered_in, answered_parts, dates_in, settled, standing, State};
    use super::titles::{headline, shown_title};
    use super::*;

    #[test]
    fn the_line_of_an_answered_decision_reads_as_settled_and_an_open_one_does_not() {
        let line = |status: &str, answer: &str| {
            bullet(&format!(
                "---\nkind: decision\nstatus: {status}\nby: Ada Lin\nanswered: 2026-12-17 18:10 (UTC+04:00)\n---\n# Keep the name\n\n**Why:** it is known\n{answer}"
            ))
        };
        let answer = "\n## Answer\n\nanswered by Ada Lin\n\nYes, in both places.\n";
        for status in ["answered", "approved", "rejected", "settled-elsewhere"] {
            assert!(settled(&line(status, answer)), "{status}");
        }
        assert!(!settled(&line("open", "")));
    }

    #[test]
    fn a_heading_that_holds_the_question_is_shown_short_and_loses_nothing() {
        let shown = |heading: &str, text: &str| headline(heading, text);
        // The item has a place of its own in the record.
        assert_eq!(
            shown(
                "Item 24: where a turned-off model is flagged",
                "Default: here."
            ),
            (
                "Where a turned-off model is flagged".to_owned(),
                "Default: here.".to_owned()
            )
        );
        let whole =
            "**Releases are now one pull request per component.** Release Please opens three.";
        let (title, text) = shown(whole, "Why not one?");
        assert_eq!(title, "Releases are now one pull request per component");
        assert_eq!(text, format!("{whole}\n\nWhy not one?"));
        let whole = "The health page reads `app.v2 A` twice for item 8. Drafts and once more for the rest. Should both share one read? Default applied: no.";
        let (title, text) = shown(whole, "");
        assert_eq!(
            title,
            "The health page reads `app.v2 A` twice for item 8. Drafts and once more for the rest"
        );
        assert_eq!(text, whole);
        let fits = "Evidence for 8. Park. could not be produced";
        assert_eq!(shown(fits, ""), (fits.to_owned(), String::new()));
        let long = format!(
            "Animation timings are written into each stylesheet: {} and more",
            "seven durations ".repeat(9)
        );
        let (title, text) = shown(&long, "");
        assert_eq!(title, "Animation timings are written into each stylesheet");
        assert_eq!(text, long);
        let joined = "Show how far a filing has come while it copies a large archive, so that nobody closes the window halfway through and has to begin again";
        assert_eq!(
            shown(joined, ""),
            (
                "Show how far a filing has come while it copies a large archive".to_owned(),
                joined.to_owned()
            )
        );
        let unbroken = "word ".repeat(40);
        assert!(shown(&unbroken, "").0.ends_with('…'));
        let shortened = "Keep the raw files, e.g. `x.log`, vs. The Other Way. Then ask the person who wrote them what else they read back.";
        assert_eq!(
            shown(shortened, "").0,
            "Keep the raw files, e.g. `x.log`, vs. The Other Way"
        );
    }

    #[test]
    fn a_record_is_titled_by_its_first_heading_wherever_it_stands() {
        let titled = |body: &str| shown_title(&format!("---\nstatus: open\n---\n{body}"));
        assert_eq!(titled("# Keep it\n\nWhy?\n"), "Keep it");
        assert_eq!(titled("\n\r\n# Keep it\r\n"), "Keep it");
        assert_eq!(titled("No heading here.\n"), "");
    }

    #[test]
    fn a_heading_that_names_only_its_item_gives_way_to_the_question() {
        let text = "does deleting a chat delete its files? · yes · nothing else can reach them";
        assert_eq!(
            headline("Item 25", text),
            (
                "Does deleting a chat delete its files?".to_owned(),
                text.to_owned()
            )
        );
    }

    #[test]
    fn a_default_is_read_after_the_question_or_on_a_line_of_its_own() {
        let read =
            |said: &str| applied_default(&format!("---\nstatus: open\n---\n# Which?\n\n{said}\n"));
        assert_eq!(
            read("Keep it? · Default: the first one, because it is shorter"),
            "the first one, because it is shorter"
        );
        assert_eq!(read("**Default:** keep them."), "keep them.");
        assert_eq!(read("Default: left as it is"), "left as it is");
        assert_eq!(
            read("It stops. · default applied: only from Git"),
            "only from Git"
        );
        assert_eq!(read("Nothing is named here."), "");
        assert_eq!(read("Default taken: keep it"), "");
        let answered =
            "---\nstatus: approved\n---\n# Which?\n\nKeep it?\n\n## Answer\n\nDefault: too late\n";
        assert_eq!(applied_default(answered), "");
    }

    #[test]
    fn a_bullet_gives_its_priority_and_tags_and_keeps_the_rest_as_written() {
        let read = parse("- Keep the name · priority: High · Rename it later? · tags: docs, design\n  Default: keep it");
        assert_eq!(read.title, "Keep the name");
        assert_eq!(read.rest, "Rename it later?");
        assert_eq!(
            (read.priority.as_str(), read.tags.as_str()),
            ("High", "docs, design")
        );
        assert_eq!(read.markers, ["  Default: keep it"]);
        let read = parse("- Set the priority: high or low · which one?\n  Priority: low");
        assert_eq!(read.title, "Set the priority: high or low");
        assert_eq!(read.priority, "low");
    }

    /// Each entry reads as its status and who answered.
    fn reads(entries: &[(&str, &str, &str)]) {
        for (entry, status, by) in entries {
            let read = parse(entry);
            assert_eq!(
                (read.status.as_str(), read.by.as_str()),
                (*status, *by),
                "{entry}"
            );
        }
    }

    #[test]
    fn an_answer_counts_wherever_the_entry_holds_it() {
        reads(&[
            (
                "- Keep the name? · answered: yes · it stays as it is",
                "approved",
                "",
            ),
            (
                "- Keep the name?\n\n· answered by Ada: yes",
                "approved",
                "Ada",
            ),
            (
                "- Keep the name?\n  Default: keep it · answered by Ada: yes",
                "approved",
                "Ada",
            ),
            (
                "- Keep the name? · **answered** by Ada: yes",
                "approved",
                "Ada",
            ),
            ("- Keep the name? — answered by Ada: yes", "approved", "Ada"),
            (
                "- Keep the name? yes, keep it (answered by Ada).",
                "approved",
                "Ada",
            ),
            (
                "- Keep the name?\n  Answered by Ada: yes",
                "approved",
                "Ada",
            ),
            (
                "- Keep the name? · answered by Ada, 2026-01-06: yes",
                "approved",
                "Ada",
            ),
            (
                "- Keep the name? · answered by Ada. It stays.",
                "approved",
                "Ada",
            ),
            (
                "- Keep the name? · Rejected-because it breaks links",
                "rejected",
                "",
            ),
            ("- Keep the name? · resolved: kept", "approved", ""),
            (
                "- Keep the name? · superseded by the new folder",
                "ignored",
                "",
            ),
            ("- [closed] 2026-09-04 — The name stays", "approved", ""),
            ("- Rejected: it breaks links.", "rejected", ""),
            (
                "- **Resolved 2026-09-07 — the name stays.** It is in use.",
                "approved",
                "",
            ),
            (
                "- **Superseded.** The new folder answers it.",
                "ignored",
                "",
            ),
            (
                "- **Accepted tradeoffs.** Two pages say it.",
                "approved",
                "",
            ),
            (
                "### Keep the name?\n\n- one way\n- another way\n\n· answered by Ada: yes",
                "approved",
                "Ada",
            ),
        ]);
    }

    #[test]
    fn a_word_of_the_question_is_no_answer() {
        reads(&[
            (
                "- Move the `· answered` mark? · it is a fixed-width · fixed-width column",
                "open",
                "",
            ),
            ("- **Accepted formats** · which ones?", "open", ""),
            ("- **Accepted for which folder?**", "open", ""),
            (
                "- Which one? · options a, b · rejected: c · default a",
                "open",
                "",
            ),
            (
                "- Was this\n  answered by the new folder already?",
                "open",
                "",
            ),
            ("- Say who (`answered by Ada`) on the page?", "open", ""),
            ("- Which of these?\n```\n- x · fixed\n```", "open", ""),
        ]);
    }

    #[test]
    fn a_disposition_given_by_its_date_settles_the_entry() {
        for entry in [
            "- Keep the name?\n  · decision 2026-09-07 — keep it",
            "- Keep the name?\n  · 2026-09-07\n  · RESOLVED 2026-09-07 — kept",
            "- Keep the name?\n  Resolved 2026-09-07 — kept",
        ] {
            assert!(settled(entry), "{entry}");
        }
        for entry in [
            "- Keep the name?\n  · decision wanted by 2026-09-07",
            "- Keep the name? · 2026-09-07",
            "- Which decision 2026-09-07 made?",
        ] {
            assert!(!settled(entry), "{entry}");
        }
    }

    #[test]
    fn an_entry_gives_the_days_it_was_asked_and_answered() {
        for (entry, asked, answered) in [
            (
                "- 2026-01-05 — Keep it? · answered by Ada, 2026-01-06: yes",
                "2026-01-05",
                "2026-01-06",
            ),
            (
                "- Keep it? · 2026-01-05\n  · answered by Ada on 2026-01-06 14:05: yes",
                "2026-01-05",
                "2026-01-06 14:05",
            ),
            ("- Keep it as it was on 2026-01-05?", "", ""),
            ("- Keep it? · answered by Ada: yes", "", ""),
        ] {
            let read = dates_in(entry);
            assert_eq!(
                (read.0.as_str(), read.1.as_str()),
                (asked, answered),
                "{entry}"
            );
        }
    }

    #[test]
    fn an_answer_given_before_the_name_is_what_was_said() {
        let said = |entry: &str| answered_in(&format!("---\nstatus: open\n---\n{entry}\n"));
        for entry in [
            "# Keep it?\n\nyes, all of it (answered by Ada)",
            "# Keep it?\n\n· answered by Ada (chat): yes, all of it",
            "# Keep it?\n\nAnswered by Ada, 2026-01-06: yes, all of it",
        ] {
            assert_eq!(
                said(entry),
                ("Ada".to_owned(), "yes, all of it".to_owned()),
                "{entry}"
            );
        }
    }

    #[test]
    fn an_open_record_answered_in_its_words_is_answered() {
        let text = "---\nkind: decision\nstatus: open\n---\n# Keep the name?\n\nIt is long.\n\n· answered by Ada: yes, keep it\n";
        assert_eq!(standing(text), State::Approved);
        assert_eq!(
            answered_in(text),
            ("Ada".to_owned(), "yes, keep it".to_owned())
        );
        let open = text.replace("· answered by Ada: yes, keep it\n", "Default: keep it\n");
        assert_eq!(standing(&open), State::Open);
        assert_eq!(answered_in(&open), (String::new(), String::new()));
    }

    #[test]
    fn a_status_names_one_state_and_an_unknown_one_is_still_an_answer() {
        for (status, state) in [
            ("", State::Open),
            ("open", State::Open),
            ("approved", State::Approved),
            ("rejected", State::Rejected),
            ("follow-up", State::FollowUp),
            ("ignored", State::Ignored),
            ("Rejected", State::Rejected),
            ("answered", State::Answered),
            ("settled-elsewhere", State::Answered),
        ] {
            assert_eq!(State::of(status), state, "{status}");
            assert_eq!(State::of(state.word()), state);
        }
    }

    #[test]
    fn a_notice_is_one_in_either_form_whatever_else_its_record_says() {
        assert!(is_notice_record("notice", "The shift was revived"));
        assert!(is_notice_record(
            "decision",
            "[notice] 2026-12-01 03:10 — stopped"
        ));
        assert!(!is_notice_record("decision", "Keep the column name"));
        assert!(!is_notice_record("", "A note about [notice] titles"));
    }

    #[test]
    fn a_bullet_that_opens_with_its_item_alone_is_titled_by_its_question() {
        let read = parse("- Item 25 · Where may a damaged record be recovered from? · default applied: only from Git");
        assert_eq!(read.title, "Where may a damaged record be recovered from?");
        assert_eq!(read.rest, "default applied: only from Git");
        assert_eq!(
            parse("- Item 25 — Which one? · default applied: a").title,
            "Item 25 — Which one?"
        );
    }

    #[test]
    fn an_answer_is_read_with_or_without_its_time_and_keeps_what_follows() {
        assert_eq!(
            answered_parts("2026-12-12 14:06 (UTC+04:00)"),
            ("2026-12-12 14:06 (UTC+04:00)".into(), String::new())
        );
        assert_eq!(
            answered_parts("2026-12-12 14:06 (UTC+04:00) — owner: do all eight in this run"),
            (
                "2026-12-12 14:06 (UTC+04:00)".into(),
                "owner: do all eight in this run".into()
            )
        );
        assert_eq!(
            answered_parts("2026-12-12T14:06:30+04:00 · yes"),
            ("2026-12-12T14:06:30+04:00".into(), "yes".into())
        );
        assert_eq!(
            answered_parts("by the owner, in chat"),
            (String::new(), "by the owner, in chat".into())
        );
        assert_eq!(answered_parts(""), (String::new(), String::new()));
    }

    #[test]
    fn a_record_says_who_decided_and_an_older_one_says_nothing_new() {
        let parked = decision_file(
            &parse("- Which database? · Default: Postgres"),
            &Context {
                run: "night".into(),
                created: "2026-12-12 18:41 (UTC+04:00)".into(),
                maker: Maker {
                    decided_by: AGENT.into(),
                    how: NOBODY_ASKED.into(),
                    recorded_by: named_agent("Claude Code", "Opus 5.6", "Ada"),
                    ..Maker::default()
                },
                ..Context::default()
            },
        );
        let maker = Maker::of(&parked).expect("the parked record names who decided");
        assert_eq!(maker.decided_by, AGENT);
        assert_eq!(maker.how, NOBODY_ASKED);
        assert_eq!(maker.recorded_by, "Claude Code (Opus 5.6) as Ada");
        assert!(maker.unconfirmed());
        let older = "---\nkind: decision\nstatus: open\ncreated: 2026-12-12 18:41 (UTC+04:00)\n---\n# Which database?\n";
        assert_eq!(Maker::of(older), None);
        assert_eq!(
            named_agent("Cursor", "", ""),
            "Cursor",
            "an unknown model names the program alone"
        );
        let confirmed = with_maker(
            &parked,
            &after_person_answer(&parked, "approved", "Ana").expect("a maker"),
        )
        .expect("the header takes it");
        let maker = Maker::of(&confirmed).expect("who made it first stays");
        assert_eq!(maker.decided_by, AGENT);
        assert_eq!(maker.confirmed_by, "Ana");
        assert!(!maker.unconfirmed());
        let rejected = after_person_answer(&parked, "rejected", "Ana").expect("a maker");
        assert_eq!(rejected.decided_by, PERSON);
        assert_eq!(rejected.how, ASKED);
        assert_eq!(
            after_person_answer(&parked, crate::ask::PUT_OFF, "Ana"),
            None,
            "putting a default off leaves who made it"
        );
        assert!(Maker::of(&parked).expect("who decided").unconfirmed());
        assert_eq!(after_person_answer(older, "rejected", "Ana"), None);
        assert_eq!(Maker::of(older), None);
        let recorded = made(
            &Made {
                title: "Where sessions are kept",
                why: "",
                rejected: "",
                conversation: "",
                shift: "",
                maker: Maker {
                    decided_by: PERSON.into(),
                    how: ASKED.into(),
                    recorded_by: named_agent("Claude Code", "Opus 5.6", ""),
                    for_person: "Ana".into(),
                    ..Maker::default()
                },
            },
            "",
            "",
            "2026-12-12 18:41 (UTC+04:00)",
        );
        assert_eq!(
            after_person_answer(&recorded, "answered", "Ana"),
            None,
            "recording a conversation's decision does not rewrite who made it"
        );
        assert_eq!(
            Maker::of(&recorded).expect("who decided").recorded_by,
            "Claude Code (Opus 5.6)"
        );
    }

    #[test]
    fn an_id_may_start_with_a_digit_and_a_year_is_none() {
        assert_eq!(
            super::file_id("2026-10-23-3c99.md").as_deref(),
            Some("3c99")
        );
        assert_eq!(super::file_id("plans-for-2026.md"), None);
    }
}
