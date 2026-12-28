//! Known work for a later shift, one record each. A draft is worked out enough to become a plan's
//! item; an idea is not yet. Its record has a header and a body: the title as its heading, and
//! below it the lines the item would have.

use std::sync::LazyLock;

use regex::Regex;

use crate::carry::{self, SOURCE};
use crate::decision::{self, tags_of, PRIORITY, TAGS};
use crate::fence::Fences;
use crate::punch::{self, ItemState};
use crate::url_text::percent_decoded;
use crate::{naming, record};

/// The header fields a draft has beside the ones a decision has.
pub const AFTER: &str = "after";
pub const FROM: &str = "from";
pub const PLAN: &str = "plan";
pub const CLOSED: &str = "closed";

/// How far a plan item's lines are indented under its box.
const INDENT: &str = "  ";

/// A line of an item that gives a field of the draft, and no work.
static FIELD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^- (?:\*\*)?(priority|tags):(?:\*\*)? *(.*?) *$").expect("compiles")
});

/// Whether it can be planned as it stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Draft,
    /// Something to work out first.
    Idea,
}

impl Kind {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Idea => "idea",
        }
    }

    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        [Self::Draft, Self::Idea]
            .into_iter()
            .find(|k| k.word() == word)
    }
}

/// How a draft stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Open,
    /// A plan took it.
    Planned,
    Dropped,
}

impl State {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Planned => "planned",
            Self::Dropped => "dropped",
        }
    }

    /// The state a record's `status` names; a word this version does not know is open, so nothing
    /// leaves the list unseen.
    #[must_use]
    pub fn of(status: &str) -> Self {
        [Self::Planned, Self::Dropped]
            .into_iter()
            .find(|s| s.word() == status)
            .unwrap_or_default()
    }
}

/// One draft.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Draft {
    /// The id its file's name ends with; empty until it is written.
    pub id: String,
    pub kind: Kind,
    pub state: State,
    pub title: String,
    /// The Markdown below the title.
    pub body: String,
    /// The key of its priority; empty when none is set.
    pub priority: String,
    pub tags: Vec<String>,
    /// The ids of the drafts it waits for.
    pub after: Vec<String>,
    /// What it came from, as a Markdown link or in words; empty when it was written as it is.
    pub from: String,
    /// What a filed shift's unfinished item is told apart by, when the draft carries it forward
    /// (see [`crate::carry`]).
    pub source: String,
    pub created: String,
    /// The plan that took it, as a Markdown link.
    pub plan: String,
    /// Why it was dropped, with when.
    pub closed: String,
}

impl Draft {
    /// The draft a record file holds; `None` for a file with no header or no id in its name.
    #[must_use]
    pub fn read(name: &str, text: &str) -> Option<Self> {
        let id = decision::file_id(name)?;
        let get = |key: &str| record::get(text, key);
        if get("created").is_empty() && get("status").is_empty() {
            return None;
        }
        let body = record::body(text).replace("\r\n", "\n");
        let body = body.trim_start_matches('\n');
        let (heading, rest) = match body.strip_prefix("# ") {
            Some(after) => after.split_once('\n').unwrap_or((after, "")),
            None => ("", body),
        };
        Some(Self {
            title: if heading.trim().is_empty() {
                id.clone()
            } else {
                heading.trim().to_owned()
            },
            id,
            kind: Kind::parse(&get("kind")).unwrap_or_default(),
            state: State::of(&get("status")),
            body: rest.trim_matches('\n').to_owned(),
            priority: get(PRIORITY),
            tags: tags_of(&get(TAGS)),
            after: tags_of(&get(AFTER)),
            from: get(FROM),
            source: get(SOURCE),
            created: get("created"),
            plan: get(PLAN),
            closed: get(CLOSED),
        })
    }

    /// The list that took it, from the link its record keeps: the name people call it, its file, or
    /// the item's own, as the link says it, and the item's id there.
    #[must_use]
    pub fn taken_by(&self) -> Option<(&str, &str, &str)> {
        let (name, to) = linked(&self.plan)?;
        if let Some((file, id)) = to.split_once('#') {
            return Some((name, file, id));
        }
        // The item's own file, which its id ends the name of.
        let file = to.rsplit('/').next()?.strip_suffix(".md")?;
        decision::file_id(file)?;
        let id = file.rsplit_once('-').map_or(file, |(_, id)| id);
        Some((name, to, id))
    }

    /// The list of the shift that left it unfinished, as its record links it, and the identity its
    /// item was carried under; `None` for a draft no shift left.
    #[must_use]
    pub fn left_by(&self) -> Option<(String, &str)> {
        let identity = carry::identity_in(&self.source)?;
        let (_, to) = linked(&self.from)?;
        let file = to.split('#').next().unwrap_or(to);
        Some((percent_decoded(file)?, identity))
    }

    /// The record as its file holds it.
    #[must_use]
    pub fn text(&self) -> String {
        let (tags, after) = (self.tags.join(", "), self.after.join(", "));
        let mut fields = vec![("kind", self.kind.word()), ("status", self.state.word())];
        for (name, value) in [
            (PRIORITY, &self.priority),
            (TAGS, &tags),
            (AFTER, &after),
            (FROM, &self.from),
            (SOURCE, &self.source),
            ("created", &self.created),
            (PLAN, &self.plan),
            (CLOSED, &self.closed),
        ] {
            if !value.is_empty() {
                fields.push((name, value));
            }
        }
        let mut body = format!("# {}\n", self.title);
        if !self.body.is_empty() {
            body.push('\n');
            body.push_str(&self.body);
            body.push('\n');
        }
        record::write(&fields, &body)
    }

    /// The draft an entry of a list is: a box is a draft, a plain bullet an idea. `None` for a box
    /// that is ticked or stopped, and for an entry with no words.
    #[must_use]
    pub fn of_entry(entry: &str) -> Option<Self> {
        let (first, rest) = entry.split_once('\n').unwrap_or((entry, ""));
        let first = first.trim_end_matches('\r');
        let mut draft = Self::default();
        let mut lead = String::new();
        if let Some(state) = punch::checkbox(first) {
            if state != ItemState::Open {
                return None;
            }
            draft.title = item_title(first);
        } else {
            draft.kind = Kind::Idea;
            let words = first.strip_prefix("- ").unwrap_or(first).trim();
            // A bullet wraps onto the lines under it until one opens a list of its own.
            (draft.title, lead) =
                bold_lead(words).unwrap_or_else(|| (words.to_owned(), String::new()));
        }
        let kept: Vec<String> = dedented(rest)
            .into_iter()
            .filter(|(code, line)| *code || !draft.takes_label(line))
            .map(|(_, line)| line)
            .collect();
        let lines = kept.iter().map(String::as_str);
        let body = if draft.kind == Kind::Idea && lead.is_empty() {
            let whole = std::iter::once(draft.title.as_str())
                .chain(lines)
                .collect::<Vec<_>>()
                .join("\n");
            let (title, body) = titled_by_its_opening(&whole);
            draft.title = title;
            body
        } else {
            lines.fold(lead, |body, line| body + "\n" + line)
        };
        body.trim_matches('\n').clone_into(&mut draft.body);
        (!draft.title.is_empty()).then_some(draft)
    }

    /// Takes in a line that gives the priority or the tags and nothing else.
    fn takes_label(&mut self, line: &str) -> bool {
        let Some(found) = FIELD.captures(line) else {
            return false;
        };
        if found[1].eq_ignore_ascii_case(PRIORITY) {
            found[2].clone_into(&mut self.priority);
        } else {
            self.tags = tags_of(&found[2]);
        }
        true
    }

    /// Text as the lines under an item's box: indented, blank lines left out, and a paragraph made
    /// a line of the item, so a nested box can never open another item.
    #[must_use]
    pub fn under_an_item(text: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut fenced = false;
        let mut listed = false;
        for line in text.lines() {
            if line.trim_start().starts_with("```") {
                fenced = !fenced;
            }
            if line.trim().is_empty() {
                if fenced {
                    out.push(String::new());
                }
                continue;
            }
            let lead = if !fenced && !listed && !line.starts_with(['-', ' ', '`', '|', '#', '>']) {
                listed = true;
                "- "
            } else if !fenced && listed && !line.starts_with(['-', ' ', '`']) {
                INDENT
            } else {
                listed = line.starts_with('-');
                ""
            };
            out.push(format!("{INDENT}{lead}{line}"));
        }
        out
    }

    /// The item a plan holds for this draft: its box with `id`, its lines indented under it, then
    /// `links`, one line each.
    #[must_use]
    pub fn item(&self, id: &str, links: &[String]) -> String {
        let mut out = format!("\n- [ ] **{}** <!-- id: {id} -->\n", ended(&self.title));
        for line in Self::under_an_item(&self.body) {
            out.push_str(&line);
            out.push('\n');
        }
        for link in links {
            out.extend([INDENT, "- ", link, "\n"]);
        }
        out
    }
}

/// The words and the target of a field that is one Markdown link.
fn linked(field: &str) -> Option<(&str, &str)> {
    field.strip_prefix('[')?.strip_suffix(')')?.split_once("](")
}

/// A title as an item's label writes it.
pub(crate) fn ended(title: &str) -> String {
    if title.ends_with(['.', '?', '!', '…', ':']) {
        title.to_owned()
    } else {
        format!("{title}.")
    }
}

/// The words of a box's line: its bold label, or all of it, without its number, its id and the
/// full stop that ends it.
fn item_title(line: &str) -> String {
    let label = line.get(5..).unwrap_or_default();
    let label = label.split("<!--").next().unwrap_or_default().trim();
    let words = match bold_lead(label) {
        Some((lead, rest)) if rest.is_empty() => lead,
        Some((lead, rest)) => format!("{lead}. {rest}"),
        None => label.to_owned(),
    };
    let title = naming::title(&words);
    let title = if title.is_empty() { words } else { title };
    title.trim().trim_end_matches('.').to_owned()
}

/// `text` split at its bold opening: the words in bold without the full stop, and what follows.
fn bold_lead(text: &str) -> Option<(String, String)> {
    let (lead, rest) = text.strip_prefix("**")?.split_once("**")?;
    Some((
        lead.trim().trim_end_matches('.').to_owned(),
        rest.trim().to_owned(),
    ))
}

/// The title and the body of an idea with no bold opening: its first words title it, and its body
/// keeps all of it when the title leaves any of them out.
fn titled_by_its_opening(whole: &str) -> (String, String) {
    let (opening, _) = whole.split_once("\n- ").unwrap_or((whole, ""));
    let words = crate::line_ends::one_line(opening);
    let (title, _) = decision::headline(&words, "");
    let body = if title == words.trim_end_matches('.') {
        &whole[opening.len()..]
    } else {
        whole
    };
    (title, body.to_owned())
}

/// The lines under an entry's first, without the indentation they share with the list, each with
/// whether it is in a code block. A block that stands at the margin keeps its own indentation.
fn dedented(rest: &str) -> Vec<(bool, String)> {
    let lines: Vec<&str> = rest.lines().collect();
    let fences = Fences::of(&lines);
    lines
        .iter()
        .enumerate()
        .map(|(at, line)| {
            let line = line.trim_end_matches('\r');
            let opens = fences.around(at);
            let shares = opens.is_none_or(|start| lines[start].starts_with(INDENT));
            let shown = line.strip_prefix(INDENT).filter(|_| shares).unwrap_or(line);
            (opens.is_some(), shown.to_owned())
        })
        .collect()
}

/// The ids that wait on each other in a circle once `id` waits for `after`, starting and ending at
/// `id`; `None` when nothing does. `waits` gives what a draft waits for now.
#[must_use]
pub fn circle(
    id: &str,
    after: &[String],
    waits: &dyn Fn(&str) -> Vec<String>,
) -> Option<Vec<String>> {
    let mut paths: Vec<Vec<String>> = after
        .iter()
        .map(|a| vec![id.to_owned(), a.clone()])
        .collect();
    let mut seen: Vec<String> = Vec::new();
    while let Some(path) = paths.pop() {
        let last = path.last()?.clone();
        if last == id {
            return Some(path);
        }
        if seen.contains(&last) {
            continue;
        }
        paths.extend(waits(&last).into_iter().map(|next| {
            let mut longer = path.clone();
            longer.push(next);
            longer
        }));
        seen.push(last);
    }
    None
}

/// The draft that holds the decision file `text`: its question as the title, then everything it
/// says up to its first answer, with its priority and tags.
#[must_use]
pub fn of_decision(text: &str) -> Draft {
    let body = record::body(text).replace("\r\n", "\n");
    let body = body.trim_start_matches('\n');
    let (heading, rest) = match body.strip_prefix("# ") {
        Some(after) => after.split_once('\n').unwrap_or((after, "")),
        None => ("", body),
    };
    let asked = rest.split("\n## Answer\n").next().unwrap_or_default();
    let (title, words) = decision::headline(heading, asked.trim());
    Draft {
        title,
        body: words,
        priority: record::get(text, PRIORITY),
        tags: tags_of(&record::get(text, TAGS)),
        ..Draft::default()
    }
}

/// A default as decisions write it: a line of its own, or named inside a sentence and followed by
/// how to undo it.
static DEFAULT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?im)\bdefault(?: applied)?:\s*(.+?)\.?(?:\s+(?:reverse|rollback|undo)\b.*| · .*)?$",
    )
    .expect("compiles")
});

/// The default the decision file `text` says was applied; empty when it names none.
#[must_use]
pub fn default_of(text: &str) -> String {
    let words = record::body(text).replace("**", "");
    let asked = words.split("\n## Answer\n").next().unwrap_or_default();
    DEFAULT
        .captures(asked)
        .map_or_default(|found| found[1].trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ITEM: &str = "- [ ] **1. Native Windows — test or reword.** <!-- id: ab12 -->\n  - One real shift on a Windows machine: a two-item shift, then\n    kill the session.\n  - Priority: high\n  - Verify: a recorded result.\n\n  - Commit: `docs: state coverage`\n";

    #[test]
    fn a_box_is_a_draft_and_keeps_every_line_under_it() {
        let draft = Draft::of_entry(ITEM).unwrap();
        assert_eq!(draft.kind, Kind::Draft);
        assert_eq!(draft.title, "Native Windows — test or reword");
        assert_eq!(draft.priority, "high");
        assert_eq!(
            draft.body,
            "- One real shift on a Windows machine: a two-item shift, then\n  kill the session.\n- Verify: a recorded result.\n\n- Commit: `docs: state coverage`"
        );
        assert!(Draft::of_entry("- [x] **Done.**").is_none());
    }

    #[test]
    fn a_bullet_is_an_idea_titled_by_its_opening() {
        let idea =
            Draft::of_entry("- **A place for ideas.** Give the table a section\n  of its own.")
                .unwrap();
        assert_eq!(idea.kind, Kind::Idea);
        assert_eq!(idea.title, "A place for ideas");
        assert_eq!(idea.body, "Give the table a section\nof its own.");
        let short = Draft::of_entry("- Try a darker theme").unwrap();
        assert_eq!(
            (short.title.as_str(), short.body.as_str()),
            ("Try a darker theme", "")
        );
        let long = format!(
            "- Compare two plans side by side in separate worktrees. Then {}",
            "let the person pick one ".repeat(5)
        );
        let idea = Draft::of_entry(&long).unwrap();
        assert_eq!(
            idea.title,
            "Compare two plans side by side in separate worktrees"
        );
        assert!(idea.body.contains("let the person pick one"));
    }

    #[test]
    fn a_default_is_read_from_its_own_line_or_from_a_sentence() {
        for (said, default) in [
            ("**Default:** keep them.\n**Rollback:** rename later.", "keep them"),
            ("It stops. Default applied: left as it is, because it needs a crate. Reverse by approving one.", "left as it is, because it needs a crate"),
            ("Which? · default applied: the first one · why: it is shorter", "the first one"),
            ("Nothing is named here.", ""),
        ] {
            let text = format!("---\nstatus: open\n---\n# Which?\n\n{said}\n");
            assert_eq!(default_of(&text), default, "{said}");
        }
    }

    #[test]
    fn a_record_reads_back_as_it_was_written() {
        let mut draft = Draft::of_entry(ITEM).unwrap();
        draft.id = "ab12".into();
        draft.tags = vec!["docs".into(), "design".into()];
        draft.after = vec!["cd34".into()];
        draft.created = "2026-12-16 10:00 (UTC+04:00)".into();
        assert_eq!(
            Draft::read("native-windows-ab12.md", &draft.text()),
            Some(draft)
        );
        assert_eq!(Draft::read("notes.md", "# Notes\n"), None);
    }

    #[test]
    fn a_plan_item_holds_one_box_whatever_the_draft_says() {
        let draft = Draft {
            title: "Measure runs".into(),
            body: "What changes for the same agent?\nOn the same task.\n\n- [ ] a nested box\n- Verify: both arms ran\n\n```text\n- [ ] an example\n\nend\n```".into(),
            ..Draft::default()
        };
        let item = draft.item("zz99", &["From: [a decision](../x.md)".to_owned()]);
        assert_eq!(
            item.lines().filter(|l| l.starts_with("- [")).count(),
            1,
            "{item}"
        );
        assert!(item.starts_with("\n- [ ] **Measure runs.** <!-- id: zz99 -->\n  - What changes for the same agent?\n    On the same task.\n"), "{item}");
        assert!(
            item.ends_with("  - From: [a decision](../x.md)\n"),
            "{item}"
        );
        assert_eq!(punch::items(&format!("## Items\n{item}")).len(), 1);
    }

    #[test]
    fn drafts_that_would_wait_for_each_other_are_named_in_order() {
        let waits = |id: &str| match id {
            "b" => vec!["c".to_owned()],
            "c" => vec!["a".to_owned()],
            _ => Vec::new(),
        };
        assert_eq!(
            circle("a", &["b".to_owned()], &waits),
            Some(["a", "b", "c", "a"].map(str::to_owned).to_vec())
        );
        assert_eq!(circle("d", &["b".to_owned()], &waits), None);
        assert!(circle("a", &["a".to_owned()], &waits).is_some());
    }
}
