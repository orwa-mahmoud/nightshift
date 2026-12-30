//! The parking lot of a filed shift whose decisions are entries of the list, with no files of their
//! own: each entry read as the record it stands for, and the list as the page that leads to those
//! records once they are files.

use crate::decision::{self, as_written, dates_in, parse, Bullet, Context};
use crate::inbox::{as_bullet, closed_up, read_lot, PAGE_HEAD};
use crate::layout::LAYOUT_3_SHIFTS_FOLDER;
use crate::punch::id_from_words;

/// The file a shift's list is kept in.
pub const LIST: &str = "parking-lot.md";
/// The folder of a shift that holds its list, in every layout but the oldest.
const INBOX: &str = "/inbox";

/// The shift a list was filed with; each part is empty when its records do not say.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shift {
    /// The name it had while it was live.
    pub name: String,
    /// The day it was filed.
    pub day: String,
}

/// One entry of a list, read as the record it stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The line it starts on.
    pub line: usize,
    /// Its words, as written.
    words: String,
    /// How many entries above it have the same words.
    repeat: usize,
    pub bullet: Bullet,
    context: Context,
}

/// The entries of the list `text`, filed with `shift`, in their order. One with no title is left
/// out: no record can be named after it.
#[must_use]
pub fn entries(text: &str, shift: &Shift) -> Vec<Entry> {
    let text = text.replace("\r\n", "\n");
    let mut out: Vec<Entry> = Vec::new();
    for (line, words) in read_lot(&text).placed() {
        let (bullet, item) = as_written(words);
        if bullet.title.is_empty() {
            continue;
        }
        let (asked, answered) = dates_in(&as_bullet(words));
        let created = [&asked, &answered, &shift.day]
            .into_iter()
            .find(|day| !day.is_empty())
            .cloned()
            .unwrap_or_default();
        out.push(Entry {
            line,
            repeat: out.iter().filter(|e| e.words == words).count(),
            words: words.to_owned(),
            bullet,
            context: Context {
                run: shift.name.clone(),
                item,
                created,
                answered,
                ..Context::default()
            },
        });
    }
    out
}

impl Entry {
    /// The record it stands for, as a file of its own holds it.
    #[must_use]
    pub fn record(&self) -> String {
        if decision::is_notice_title(&self.bullet.title) {
            decision::notice_file(&self.bullet, &self.context)
        } else {
            decision::decision_file(&self.bullet, &self.context)
        }
    }

    /// Whether the decision file titled `title` is this entry's: a bullet that went into a file is
    /// titled as a whole, one read here by its first paragraph.
    #[must_use]
    pub fn is_titled(&self, title: &str) -> bool {
        title == self.bullet.title || title == parse(&self.words).title
    }

    /// The ids the entry of the list at `list` may take, the same ones every time it is read; the
    /// first that is free is its own.
    pub fn ids<'e>(&'e self, list: &'e str) -> impl Iterator<Item = String> + 'e {
        (0_u32..).map(move |turn| {
            id_from_words(&format!("{list}\n{}\n{turn}\n{}", self.repeat, self.words))
        })
    }
}

/// The folder of the filed shift that keeps the list called `name` at `rel`: `<archive>/<shift>`, or
/// `<archive>/<group>/runs/<shift>` for a shift that stays in its group's folder. `None` for any
/// other file. Both paths are relative to the records folder.
#[must_use]
pub fn shift_folder<'r>(rel: &'r str, name: &str, archive: &str) -> Option<&'r str> {
    let folder = rel.strip_suffix(name)?.strip_suffix('/')?;
    let folder = folder.strip_suffix(INBOX).unwrap_or(folder);
    let inside = folder.strip_prefix(archive)?.strip_prefix('/')?;
    let parts: Vec<&str> = inside.split('/').collect();
    matches!(parts.as_slice(), [_] | [_, LAYOUT_3_SHIFTS_FOLDER, _]).then_some(folder)
}

/// `lines` without the headings that nothing stands under any more: the next line is a heading as
/// high, or there is none. The title of the page stays.
fn with_words_under<'l>(lines: &[&'l str]) -> Vec<&'l str> {
    let level = |line: &str| line.len() - line.trim_start_matches('#').len();
    let mut out: Vec<&str> = Vec::new();
    let mut next = Some(0);
    for line in lines.iter().rev() {
        let own = level(line);
        if own > 1 && next.is_some_and(|next| next <= own) {
            continue;
        }
        if !line.trim().is_empty() {
            next = (own > 0).then_some(own);
        }
        out.push(line);
    }
    out.reverse();
    out
}

/// How a list becomes the page that leads to its records.
pub struct PageOf<'p> {
    /// The title of a page that has none.
    pub heading: &'p str,
    /// What the page says above its tables: how a record is answered, and, on a page that takes
    /// entries, what one typed below its rule becomes. A page drawn before is known by the first.
    pub head: &'p str,
    pub below: &'p str,
    pub read: fn(&str) -> crate::inbox::Inbox,
    /// Whether a line above the rule is a person's, and so stays.
    pub is_a_persons: &'p dyn Fn(&&str) -> bool,
}

/// The list `text` as the page that leads to its decisions: what stood above them, `tables`, and
/// below the rule everything else it held, without the entries that start on the lines `filed`.
#[must_use]
pub fn page(text: &str, filed: &[usize], tables: &str) -> String {
    let of = PageOf {
        heading: "# Parking lot",
        head: PAGE_HEAD,
        below: "",
        read: read_lot,
        is_a_persons: &|_| true,
    };
    page_of(text, filed, tables, &of)
}

/// The list `text` as the page `of` says, with `tables` between what stood above its records and
/// everything else it held, without the entries that start on the lines `filed`.
#[must_use]
pub fn page_of(text: &str, filed: &[usize], tables: &str, of: &PageOf<'_>) -> String {
    let text = text.replace("\r\n", "\n");
    let lines: Vec<&str> = text.split_terminator('\n').collect();
    let list = (of.read)(&text);
    let first = list.entries().map(|(start, _)| start).next();
    let edge = list
        .rule
        .or(first)
        .map_or(lines.len(), |line| line.saturating_sub(1));
    // A page drawn before is drawn again from its opening on.
    let above: Vec<&str> = lines[..edge]
        .iter()
        .take_while(|line| !line.starts_with(of.head))
        .filter(|line| (of.is_a_persons)(line))
        .copied()
        .collect();
    let gone = |line: usize| {
        list.placed()
            .filter(|(start, _)| filed.contains(start))
            .any(|(start, words)| (start..start + words.lines().count()).contains(&line))
    };
    let left: Vec<&str> = lines[edge..]
        .iter()
        .enumerate()
        .map(|(at, line)| (edge + at + 1, *line))
        .filter(|(at, _)| list.rule != Some(*at) && !gone(*at))
        .map(|(_, line)| line)
        .collect();
    let left = closed_up(&with_words_under(&left).join("\n"));
    let above = with_words_under(&above).join("\n");
    let above = above.trim_end();
    let heading = if above.lines().any(|line| line.starts_with("# ")) {
        String::new()
    } else {
        format!("{}\n\n", of.heading)
    };
    let gap = if above.is_empty() { "" } else { "\n\n" };
    let below = if left.is_empty() { "" } else { "\n" };
    let head = [of.head, of.below].join(" ");
    let head = head.trim_end();
    format!("{heading}{above}{gap}{head}\n\n{tables}---\n{below}{left}")
}

#[cfg(test)]
mod tests {
    use super::{entries, page, shift_folder, Shift};
    use crate::decision::{answered_in, standing, State};
    use crate::record;

    const OLD: &str = "\
# Parking lot

Decisions the shift parked.

---

## Open

- Which colour for the button? · blue or green
  Default: blue

## Answered

- 2026-01-05 — Keep the old name? — answered by Ada, 2026-01-06: yes
- **Superseded.** The new folder answers it.
- Item 4 · Ship the export? · priority: high
  · answered by Ada: yes

  - the CSV first
  - the PDF later

Read the plan before you answer.
";

    fn night() -> Shift {
        Shift {
            name: "night".to_owned(),
            day: "2026-01-04".to_owned(),
        }
    }

    #[test]
    fn each_entry_is_the_record_of_its_own_day_shift_and_answer() {
        let records: Vec<String> = entries(OLD, &night())
            .iter()
            .map(super::Entry::record)
            .collect();
        let field = |at: usize, name: &str| record::get(&records[at], name);
        let read: Vec<(State, String, String)> = records
            .iter()
            .map(|r| {
                (
                    standing(r),
                    record::get(r, "created"),
                    record::get(r, "answered"),
                )
            })
            .collect();
        let day = |day: &str| day.to_owned();
        assert_eq!(
            read,
            [
                (State::Open, day("2026-01-04"), String::new()),
                (State::Approved, day("2026-01-05"), day("2026-01-06")),
                (State::Ignored, day("2026-01-04"), day("2026-01-04")),
                (State::Approved, day("2026-01-04"), day("2026-01-04")),
            ]
        );
        assert!((0..4).all(|at| field(at, "shift") == "night"));
        let by = ["", "Ada", "", "Ada"];
        assert_eq!([0, 1, 2, 3].map(|at| field(at, "by")), by);
        assert_eq!(answered_in(&records[1]).1, "yes");
        assert_eq!(field(3, "item"), "Item 4");
        assert_eq!(field(3, "priority"), "high");
        assert!(records[3].contains("# Ship the export?\n"));
        assert!(records[3].contains("\n- the CSV first\n- the PDF later\n"));
        assert!(records[0].contains("blue or green\nDefault: blue\n"));
    }

    #[test]
    fn a_date_nothing_gives_stays_empty() {
        let undated = entries("- Keep the name?\n", &Shift::default())[0].record();
        assert_eq!(record::get(&undated, "created"), "");
        assert_eq!(record::get(&undated, "shift"), "");
    }

    #[test]
    fn an_entry_has_the_same_ids_each_time_and_two_alike_have_their_own() {
        let twice = entries("- Keep it?\n- Keep it?\n", &night());
        let id = |at: usize| twice[at].ids("archive/night/parking-lot.md").next();
        assert_eq!(id(0), id(0));
        assert_ne!(id(0), id(1));
    }

    #[test]
    fn the_page_keeps_what_the_list_said_beside_its_entries() {
        let filed: Vec<usize> = entries(OLD, &night()).iter().map(|e| e.line).collect();
        let now = page(OLD, &filed, "| a table |\n\n");
        assert_eq!(
            now,
            "# Parking lot\n\nDecisions the shift parked.\n\nAnswer a decision in its own file, or with `ns decide`.\n\n| a table |\n\n---\n\n## Answered\n\nRead the plan before you answer.\n"
        );
        assert_eq!(entries(&now, &night()), [] as [super::Entry; 0]);
        assert_eq!(page(&now, &[], "| a table |\n\n"), now);
        let part = page(OLD, &filed[1..], "");
        assert!(part.ends_with(
            "---\n\n## Open\n\n- Which colour for the button? · blue or green\n  Default: blue\n\n## Answered\n\nRead the plan before you answer.\n"
        ));
    }

    #[test]
    fn a_filed_list_is_known_by_its_place() {
        for (rel, folder) in [
            ("archive/night/inbox/parking-lot.md", Some("archive/night")),
            ("archive/night/parking-lot.md", Some("archive/night")),
            (
                "archive/2026-01-05/runs/night/inbox/parking-lot.md",
                Some("archive/2026-01-05/runs/night"),
            ),
            (
                "archive/night/agents/builder-ab12/inbox/parking-lot.md",
                None,
            ),
            ("archive/parking-lot.md", None),
            ("shifts/night/inbox/parking-lot.md", None),
            ("archive/night/inbox/snag-log.md", None),
        ] {
            assert_eq!(shift_folder(rel, super::LIST, "archive"), folder, "{rel}");
        }
    }
}
