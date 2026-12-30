//! A shift's gate checks and its review summary, as the app shows them: every check the punch list
//! names and every check the event log recorded, per item, with each attempt in order; then what
//! finished, what failed, what waits for a decision, what no check covered, and where review
//! starts. A check with no recorded attempt is pending or not verified, never passed.

use std::sync::LazyLock;

use regex::Regex;

use crate::events::{Event, Kind};
use crate::morning_read::gate_commands;
use crate::observed::Outcome;
use crate::punch::{self, ItemState};
use crate::shift_records::ShiftItem;

/// The exit statuses a shell gives a command it could not run: not runnable, and not found.
const NOT_RUNNABLE: [i64; 2] = [126, 127];
/// The morning page's section that records where review starts.
const REVIEW_HEADING: &str = "## Review first";
/// The receipt's section that names what no check ran against.
const NOT_VERIFIED_HEADING: &str = "## Not verified";
/// How the shipped receipt template opens that section when every change is covered.
const ALL_COVERED: &str = "nothing";

static RECEIPT_LINK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\]\(\./([^)/\s]+)\.md\)").expect("compiles"));
static COMMENT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<!--.*?-->").expect("compiles"));

/// How one check stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckResult {
    Passed,
    Failed,
    /// Recorded as left out on purpose.
    Skipped,
    /// Its item is still open and no attempt is recorded.
    Pending,
    /// It was tried and could not run.
    Unavailable,
    /// Its item is closed and no attempt is recorded.
    NotVerified,
}

impl CheckResult {
    /// The key the app's contract names this result by.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::Skipped => "skipped",
            Self::Pending => "pending",
            Self::Unavailable => "unavailable",
            Self::NotVerified => "notVerified",
        }
    }

    fn recorded(word: &str) -> Option<Self> {
        match word {
            "passed" => Some(Self::Passed),
            "failed" => Some(Self::Failed),
            "skipped" => Some(Self::Skipped),
            "unavailable" => Some(Self::Unavailable),
            _ => None,
        }
    }
}

/// One recorded run of a check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attempt {
    /// UNIX seconds.
    pub at: i64,
    pub result: CheckResult,
    pub exit: Option<i64>,
    /// Why it ran, as the writer recorded it.
    pub reason: String,
}

/// One check of one item, or of the shift as a whole when it names no item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub command: String,
    pub item_id: Option<String>,
    /// Oldest first.
    pub attempts: Vec<Attempt>,
    pub result: CheckResult,
}

fn attempt(event: &Event) -> Attempt {
    let exit = event.data.get("exit").and_then(serde_json::Value::as_i64);
    let recorded = event
        .data
        .get("result")
        .and_then(serde_json::Value::as_str)
        .and_then(CheckResult::recorded);
    let result = recorded.unwrap_or(match exit {
        Some(0) => CheckResult::Passed,
        Some(code) if NOT_RUNNABLE.contains(&code) => CheckResult::Unavailable,
        Some(_) => CheckResult::Failed,
        None => CheckResult::Unavailable,
    });
    Attempt {
        at: event.at,
        result,
        exit,
        reason: event.reason.clone(),
    }
}

/// The item an event names: by its label, its id or its number.
fn item_of(label: &str, punch_items: &[punch::Item], items: &[ShiftItem]) -> Option<String> {
    if label.is_empty() {
        return None;
    }
    let by_label = punch_items
        .iter()
        .find(|i| i.label == label && !i.id.is_empty())
        .map(|i| i.id.clone());
    by_label
        .or_else(|| items.iter().find(|i| i.id == label).map(|i| i.id.clone()))
        .or_else(|| {
            let number = punch::item_number(label);
            items
                .iter()
                .find(|i| !number.is_empty() && i.number.to_string() == number)
                .map(|i| i.id.clone())
        })
}

/// The checks asked of one item: the plan's gates, then the commands its own Verify line names.
fn asked_of(item: &ShiftItem, gates: &[String]) -> Vec<String> {
    let mut asked = gates.to_vec();
    for command in crate::gates::of_item(&item.body) {
        if !asked.contains(&command) {
            asked.push(command);
        }
    }
    asked
}

/// Every check the punch list asks for, plan gates and item Verify lines together.
fn asked_all(punch: &str, items: &[ShiftItem], gates: &[String]) -> Vec<String> {
    let mut asked = crate::gates::asked(punch);
    if asked.is_empty() {
        asked = gates.to_vec();
        for item in items {
            for command in crate::gates::of_item(&item.body) {
                if !asked.contains(&command) {
                    asked.push(command);
                }
            }
        }
    }
    asked
}

/// Every check of the shift: the shift's own first, then each item's in list order, the gate
/// commands the punch list names before any other the log recorded for that item.
#[must_use]
pub fn checks(punch_list: Option<&str>, items: &[ShiftItem], events: &[Event]) -> Vec<Check> {
    let punch_text = punch_list.unwrap_or("");
    let punch_items = punch::items(punch_text);
    let gates = gate_commands(punch_text);
    let asked = asked_all(punch_text, items, &gates);
    let mut recorded = recorded_checks(events, &asked, &punch_items, items);
    cover_earlier_items(&gates, events, &punch_items, items, &mut recorded);
    let mut out = Vec::new();
    item_checks(None, &gates, &recorded, &mut out);
    for item in items {
        item_checks(Some(item), &asked_of(item, &gates), &recorded, &mut out);
    }
    out
}

/// One command's attempts the log recorded for an item, `None` for the shift's own.
type Recorded = (Option<String>, String, Vec<Attempt>);

/// The check events grouped by item and command, in the order the log first records each.
fn recorded_checks(
    events: &[Event],
    gates: &[String],
    punch_items: &[punch::Item],
    items: &[ShiftItem],
) -> Vec<Recorded> {
    let mut recorded: Vec<Recorded> = Vec::new();
    let mut put = |item: Option<String>, command: &str, attempt: Attempt| {
        let slot = recorded
            .iter()
            .position(|(i, c, _)| *i == item && c == command);
        match slot {
            Some(at) => recorded[at].2.push(attempt),
            None => recorded.push((item, command.to_owned(), vec![attempt])),
        }
    };
    for event in events.iter().filter(|e| e.kind == Kind::Check) {
        let Some(command) = event
            .data
            .get("command")
            .and_then(serde_json::Value::as_str)
        else {
            continue;
        };
        // A check that names an item the list does not hold stays with the shift.
        put(
            item_of(&event.item, punch_items, items),
            command,
            attempt(event),
        );
    }
    // A gate an agent typed itself is a check like any other.
    for ran in crate::shift_choices::gate_runs(events, gates) {
        let result = match ran.outcome {
            Outcome::Passed => CheckResult::Passed,
            Outcome::Failed => CheckResult::Failed,
            _ => CheckResult::Unavailable,
        };
        put(
            item_of(&ran.item, punch_items, items),
            &ran.gate,
            Attempt {
                at: ran.at,
                result,
                exit: ran.exit,
                reason: String::new(),
            },
        );
    }
    for (_, _, attempts) in &mut recorded {
        attempts.sort_by_key(|a| a.at);
    }
    recorded
}

/// A finished item no gate ran for by name is checked by the next time it ran: the work it checked
/// held that item too. The attempt says which item was in hand.
fn cover_earlier_items(
    gates: &[String],
    events: &[Event],
    punch_items: &[punch::Item],
    items: &[ShiftItem],
    recorded: &mut Vec<Recorded>,
) {
    let mut covered: Vec<Recorded> = Vec::new();
    for item in items.iter().filter(|i| i.state == ItemState::Ticked) {
        let Some(worked) = events
            .iter()
            .filter(|e| item_of(&e.item, punch_items, items).as_ref() == Some(&item.id))
            .map(|e| e.at)
            .max()
        else {
            continue;
        };
        for gate in gates {
            let mine = Some(item.id.clone());
            if recorded.iter().any(|(i, c, _)| *i == mine && c == gate) {
                continue;
            }
            let next = recorded
                .iter()
                .filter(|(_, c, _)| c == gate)
                .flat_map(|(i, _, attempts)| attempts.iter().map(move |a| (i, a)))
                .filter(|(_, a)| a.at > worked)
                .min_by_key(|(_, a)| a.at);
            if let Some((with, attempt)) = next {
                let number = items
                    .iter()
                    .find(|i| Some(&i.id) == with.as_ref())
                    .map(|i| i.number);
                covered.push((
                    mine,
                    gate.clone(),
                    vec![Attempt {
                        reason: number.map_or_default(|n| format!("with item {n}")),
                        ..attempt.clone()
                    }],
                ));
            }
        }
    }
    recorded.extend(covered);
}

/// The checks of one item, or of the shift for `None`: an item's gate commands first, then the
/// other commands the log recorded for it.
fn item_checks(
    item: Option<&ShiftItem>,
    gates: &[String],
    recorded: &[Recorded],
    out: &mut Vec<Check>,
) {
    let id = item.map(|i| i.id.clone());
    let mut commands: Vec<String> = if item.is_some() {
        gates.to_vec()
    } else {
        Vec::new()
    };
    for (i, c, _) in recorded {
        if *i == id && !commands.contains(c) {
            commands.push(c.clone());
        }
    }
    for command in commands {
        let attempts = recorded
            .iter()
            .find(|(i, c, _)| *i == id && *c == command)
            .map_or_else(Vec::new, |(_, _, a)| a.clone());
        let result = attempts.last().map_or_else(
            || match item.map(|i| i.state) {
                Some(ItemState::Open) => CheckResult::Pending,
                _ => CheckResult::NotVerified,
            },
            |a| a.result,
        );
        out.push(Check {
            command,
            item_id: id.clone(),
            attempts,
            result,
        });
    }
}

/// What a finding says about its item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FindingKind {
    Finished,
    Failed,
    NeedsDecision,
    Unverified,
}

impl FindingKind {
    /// The key the app's contract names this kind by.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Finished => "finished",
            Self::Failed => "failed",
            Self::NeedsDecision => "needsDecision",
            Self::Unverified => "unverified",
        }
    }
}

/// One thing the summary says, and the record it links to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub kind: FindingKind,
    pub item_id: Option<String>,
    pub receipt_id: Option<String>,
    pub decision_id: Option<String>,
    /// The item's or the decision's title.
    pub title: String,
    /// What the record says about it, as written: a failed command, the receipt's own line.
    pub note: Option<String>,
}

/// An open decision of the shift.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenDecision {
    pub id: String,
    pub title: String,
    /// The item it was parked for, by id; empty for none.
    pub item: String,
}

/// A shift's review summary.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Review {
    pub findings: Vec<Finding>,
    /// The receipts to read, first to last.
    pub first: Vec<String>,
    /// Whether that order is the shift's own, from its morning page.
    pub recorded_order: bool,
}

/// The time a morning page says its shift ended or stopped at.
static ENDED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^- (?:Ended|Stopped): ([0-9]{4}-[0-9]{2}-[0-9]{2}[ T][0-9:]{5,8})")
        .expect("compiles")
});

/// The page written at the shift's last stop: each stop leaves one of its own, and an earlier one
/// says where to start on the work as it stood then.
fn last_morning(mornings: &[String]) -> Option<&String> {
    mornings
        .iter()
        .max_by_key(|page| ENDED.captures(page).map(|at| at[1].replace('T', " ")))
}

/// The receipts the last morning page's review section links, in order, each once.
fn recorded_order(mornings: &[String], receipt_ids: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut inside = false;
    for line in last_morning(mornings).into_iter().flat_map(|p| p.lines()) {
        if line.starts_with("## ") {
            inside = line.trim_end() == REVIEW_HEADING;
        } else if inside {
            push_linked(line, receipt_ids, &mut out);
        }
    }
    out
}

/// Adds the receipts `line` links that the shift holds, each once.
fn push_linked(line: &str, receipt_ids: &[String], out: &mut Vec<String>) {
    for link in RECEIPT_LINK.captures_iter(line) {
        let id = &link[1];
        if receipt_ids.iter().any(|r| r == id) && !out.iter().any(|o| o == id) {
            out.push(id.to_owned());
        }
    }
}

/// True when `line` opens a new list entry: a bullet or a numbered step.
fn opens_entry(line: &str) -> bool {
    let line = line.trim_start();
    line.starts_with("- ")
        || line.starts_with("* ")
        || line
            .split_once(". ")
            .is_some_and(|(number, _)| crate::words::is_digits(number))
}

/// The first entry of a section's lines: its first line without a list mark, joined with the
/// lines that wrap it, up to a blank line or the next entry.
fn first_entry<'a>(mut lines: impl Iterator<Item = &'a str>) -> Option<String> {
    let first = lines.by_ref().map(str::trim).find(|l| !l.is_empty())?;
    let mut entry = first
        .trim_start_matches(['-', '*', ' ', '\t'])
        .trim()
        .to_owned();
    for line in lines.take_while(|l| !l.trim().is_empty() && !opens_entry(l)) {
        entry.push(' ');
        entry.push_str(line.trim());
    }
    (!entry.is_empty()).then_some(entry)
}

/// The first entry a receipt writes under its not-verified heading, wrapped lines joined, unless
/// the section is absent, empty, or says every change is covered.
#[must_use]
pub fn not_verified(receipt: &str) -> Option<String> {
    let visible = COMMENT.replace_all(receipt, "");
    let mut lines = visible.lines().map(str::trim_end);
    lines.find(|l| *l == NOT_VERIFIED_HEADING)?;
    let first = first_entry(lines.take_while(|l| !l.starts_with("## ")))?;
    (!first.to_lowercase().starts_with(ALL_COVERED)).then_some(first)
}

/// A finding about `item`.
fn of_item(item: &ShiftItem, kind: FindingKind, note: Option<String>) -> Finding {
    Finding {
        kind,
        item_id: Some(item.id.clone()),
        receipt_id: item.receipt_id.clone(),
        decision_id: None,
        title: item.title.clone(),
        note,
    }
}

/// What the summary says about one item: failed, finished, and unverified when an asked check
/// never ran, or when the item has no receipt. What the receipt writes under Not verified stays
/// on the receipt.
fn item_findings(item: &ShiftItem, checks: &[Check], findings: &mut Vec<Finding>) {
    let own: Vec<&Check> = checks
        .iter()
        .filter(|c| c.item_id.as_deref() == Some(item.id.as_str()))
        .collect();
    let commands = |want: CheckResult| -> Option<String> {
        let named: Vec<&str> = own
            .iter()
            .filter(|c| c.result == want)
            .map(|c| c.command.as_str())
            .collect();
        (!named.is_empty()).then(|| named.join(" · "))
    };
    let failed = commands(CheckResult::Failed);
    if item.state == ItemState::Stopped || failed.is_some() {
        findings.push(of_item(item, FindingKind::Failed, failed));
    }
    if item.state == ItemState::Ticked {
        findings.push(of_item(item, FindingKind::Finished, None));
    }
    if item.state == ItemState::Open {
        return;
    }
    let unrun = commands(CheckResult::NotVerified);
    if let Some(note) = unrun {
        findings.push(of_item(item, FindingKind::Unverified, Some(note)));
    } else if item.receipt_id.is_none() {
        findings.push(of_item(item, FindingKind::Unverified, None));
    }
}

/// The summary of a shift from its items, its receipts `(id, text)`, its checks, its open
/// decisions and its morning pages.
#[must_use]
pub fn review(
    items: &[ShiftItem],
    receipts: &[(String, String)],
    checks: &[Check],
    decisions: &[OpenDecision],
    mornings: &[String],
) -> Review {
    let mut findings = Vec::new();
    for item in items {
        item_findings(item, checks, &mut findings);
    }
    for decision in decisions {
        let item = items.iter().find(|i| i.id == decision.item);
        findings.push(Finding {
            kind: FindingKind::NeedsDecision,
            item_id: item.map(|i| i.id.clone()),
            receipt_id: item.and_then(|i| i.receipt_id.clone()),
            decision_id: Some(decision.id.clone()),
            title: decision.title.clone(),
            note: None,
        });
    }
    let receipt_ids: Vec<String> = receipts.iter().map(|(id, _)| id.clone()).collect();
    let recorded = recorded_order(mornings, &receipt_ids);
    if !recorded.is_empty() {
        return Review {
            findings,
            first: recorded,
            recorded_order: true,
        };
    }
    // Without a recorded order: what failed, what waits for a decision, what no check covered,
    // then the rest, each in list order.
    let mut first: Vec<String> = Vec::new();
    for kind in [
        FindingKind::Failed,
        FindingKind::NeedsDecision,
        FindingKind::Unverified,
        FindingKind::Finished,
    ] {
        for item in items {
            let Some(receipt) = &item.receipt_id else {
                continue;
            };
            let named = findings
                .iter()
                .any(|f| f.kind == kind && f.item_id.as_deref() == Some(item.id.as_str()));
            if named && !first.contains(receipt) {
                first.push(receipt.clone());
            }
        }
    }
    Review {
        findings,
        first,
        recorded_order: false,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        checks, not_verified, recorded_order, review, CheckResult, FindingKind, OpenDecision,
    };
    use crate::events::Event;
    use crate::punch::ItemState;
    use crate::shift_records::items;

    const PUNCH: &str = "# Punch List — Export\n\n## Gates\n\nItem gate: `npm run lint` and `npm test`\n\n## Items\n\n- [x] **1. Write the export.** <!-- id: w1ex -->\n- [x] **2. Keep the heading.** <!-- id: n2co -->\n- [ ] **3. Name the file.** <!-- id: f3na -->\n- [-] **4. Sort the rows.** <!-- id: s4ro -->\n";

    fn check(id: &str, at: i64, item: &str, command: &str, exit: i64) -> Event {
        Event::parse(&format!(
            r#"{{"id":"{id}","at":{at},"kind":"check","item":"{item}","data":{{"command":"{command}","exit":{exit}}}}}"#
        ))
        .expect("an event")
    }

    #[test]
    fn a_gate_an_agent_typed_checks_its_item_and_the_finished_ones_before_it() {
        let list = items(Some(PUNCH));
        let typed = |id: &str, at: i64, item: &str, gates: &str, outcome: &str| {
            Event::parse(&format!(
                r#"{{"id":"{id}","at":{at},"kind":"command","item":"{item}","data":{{"shown":"cd app (+2 lines)","outcome":"{outcome}","gates":[{gates}]}}}}"#
            ))
            .expect("an event")
        };
        let log = [
            typed("c1", 10, "1. Write the export.", "", "passed"),
            typed("c2", 20, "2. Keep the heading.", r#""npm test""#, "passed"),
        ];
        let all = checks(Some(PUNCH), &list, &log);
        let of = |item: &str, command: &str| {
            all.iter()
                .find(|c| c.item_id.as_deref() == Some(item) && c.command == command)
                .expect("the check is there")
        };
        assert_eq!(of("n2co", "npm test").result, CheckResult::Passed);
        let covered = of("w1ex", "npm test");
        assert_eq!(covered.result, CheckResult::Passed);
        assert_eq!(covered.attempts[0].reason, "with item 2");
        assert_eq!(of("w1ex", "npm run lint").result, CheckResult::NotVerified);
        assert_eq!(of("f3na", "npm test").result, CheckResult::Pending);
    }

    #[test]
    fn a_check_that_never_ran_is_pending_or_not_verified_never_passed() {
        let list = items(Some(PUNCH));
        let all = checks(Some(PUNCH), &list, &[]);
        assert_eq!(all.len(), 8);
        for c in &all {
            let state = list
                .iter()
                .find(|i| Some(&i.id) == c.item_id.as_ref())
                .map(|i| i.state);
            let expected = if state == Some(ItemState::Open) {
                CheckResult::Pending
            } else {
                CheckResult::NotVerified
            };
            assert_eq!(c.result, expected, "{} of {:?}", c.command, c.item_id);
            assert_eq!(c.attempts.len(), 0, "{} of {:?}", c.command, c.item_id);
        }
    }

    #[test]
    fn every_attempt_is_kept_in_order_and_the_last_one_decides() {
        let list = items(Some(PUNCH));
        let events = [
            check("a", 10, "", "npm test", 0),
            check("b", 20, "1. Write the export.", "npm test", 1),
            check("c", 30, "w1ex", "npm test", 0),
            check("d", 40, "2", "npm run lint", 127),
            check("e", 50, "1. Write the export.", "cargo deny check", 2),
        ];
        let all = checks(Some(PUNCH), &list, &events);
        let of = |item: Option<&str>, command: &str| {
            all.iter()
                .find(|c| c.item_id.as_deref() == item && c.command == command)
                .expect("the check")
        };
        assert_eq!(all[0].item_id, None);
        assert_eq!(of(None, "npm test").result, CheckResult::Passed);
        let test = of(Some("w1ex"), "npm test");
        assert_eq!(
            test.attempts.iter().map(|a| a.result).collect::<Vec<_>>(),
            [CheckResult::Failed, CheckResult::Passed]
        );
        assert_eq!(test.result, CheckResult::Passed);
        assert_eq!(
            of(Some("w1ex"), "npm run lint").result,
            CheckResult::NotVerified
        );
        assert_eq!(
            of(Some("w1ex"), "cargo deny check").result,
            CheckResult::Failed
        );
        assert_eq!(
            of(Some("n2co"), "npm run lint").result,
            CheckResult::Unavailable
        );
    }

    #[test]
    fn a_recorded_word_outranks_the_exit_status() {
        let list = items(Some(PUNCH));
        let skipped = Event::parse(
            r#"{"id":"s","at":5,"kind":"check","item":"n2co","data":{"command":"npm test","exit":0,"result":"skipped"}}"#,
        )
        .expect("an event");
        let all = checks(Some(PUNCH), &list, &[skipped]);
        let found = all
            .iter()
            .find(|c| c.item_id.as_deref() == Some("n2co") && c.command == "npm test")
            .expect("the check");
        assert_eq!(found.result, CheckResult::Skipped);
    }

    #[test]
    fn the_not_verified_line_is_the_receipts_own_and_absent_when_covered() {
        assert_eq!(
            not_verified("# 1\n\n## Not verified\n\n<!-- hint -->\n- The Windows path, no runner here.\n\n## Evidence\n"),
            Some("The Windows path, no runner here.".to_owned())
        );
        assert_eq!(
            not_verified(
                "## Not verified\n\nNothing, every change is covered by the checks above.\n"
            ),
            None
        );
        assert_eq!(not_verified("## Not verified\n\n## Evidence\nshot\n"), None);
        assert_eq!(not_verified("## Evidence\nshot\n"), None);
    }

    #[test]
    fn a_not_verified_entry_wrapped_over_lines_is_read_whole() {
        assert_eq!(
            not_verified("## Not verified\n\n- The screen did not cover the\n  remaining kits.\n- Native Windows.\n"),
            Some("The screen did not cover the remaining kits.".to_owned())
        );
        assert_eq!(
            not_verified(
                "## Not verified\n\nThe full suite has not run\non these changes.\n\nMore later.\n"
            ),
            Some("The full suite has not run on these changes.".to_owned())
        );
    }

    #[test]
    fn the_summary_links_each_finding_to_its_record() {
        let mut list = items(Some(PUNCH));
        list[0].receipt_id = Some("01-write-the-export-w1ex".into());
        list[1].receipt_id = Some("02-keep-the-heading-n2co".into());
        let receipts = [
            (
                "01-write-the-export-w1ex".to_owned(),
                "## Not verified\n\n- The empty folder case.\n".to_owned(),
            ),
            (
                "02-keep-the-heading-n2co".to_owned(),
                "## Not verified\n\nNothing, every change is covered by the checks above.\n"
                    .to_owned(),
            ),
        ];
        let events = [
            check("a", 1, "w1ex", "npm run lint", 0),
            check("b", 2, "w1ex", "npm test", 0),
            check("c", 3, "n2co", "npm run lint", 0),
            check("d", 4, "n2co", "npm test", 3),
        ];
        let all = checks(Some(PUNCH), &list, &events);
        let decisions = [OpenDecision {
            id: "k3ep".into(),
            title: "Keep the column name".into(),
            item: "n2co".into(),
        }];
        let r = review(&list, &receipts, &all, &decisions, &[]);
        let kinds = |item: &str| -> Vec<FindingKind> {
            r.findings
                .iter()
                .filter(|f| f.item_id.as_deref() == Some(item))
                .map(|f| f.kind)
                .collect()
        };
        assert_eq!(kinds("w1ex"), [FindingKind::Finished]);
        assert_eq!(
            kinds("n2co"),
            [
                FindingKind::Failed,
                FindingKind::Finished,
                FindingKind::NeedsDecision
            ]
        );
        assert_eq!(kinds("f3na"), []);
        assert_eq!(
            kinds("s4ro"),
            [FindingKind::Failed, FindingKind::Unverified]
        );
        let decision = r
            .findings
            .iter()
            .find(|f| f.kind == FindingKind::NeedsDecision)
            .expect("the decision");
        assert_eq!(decision.decision_id.as_deref(), Some("k3ep"));
        assert_eq!(
            decision.receipt_id.as_deref(),
            Some("02-keep-the-heading-n2co")
        );
        assert!(!r.recorded_order);
        assert_eq!(
            r.first,
            ["02-keep-the-heading-n2co", "01-write-the-export-w1ex"]
        );
        let unverified = r
            .findings
            .iter()
            .find(|f| f.item_id.as_deref() == Some("s4ro") && f.kind == FindingKind::Unverified)
            .expect("the asked checks that never ran");
        assert_eq!(
            unverified.note.as_deref(),
            Some("npm run lint · npm test")
        );
        assert!(r
            .findings
            .iter()
            .all(|f| f.note.as_deref() != Some("The empty folder case.")));
    }

    #[test]
    fn a_receipt_write_that_fails_is_not_the_check_failing() {
        let mut list = items(Some(PUNCH));
        list[0].receipt_id = Some("01-write-the-export-w1ex".into());
        list[1].receipt_id = Some("02-keep-the-heading-n2co".into());
        let receipts = [
            (
                "01-write-the-export-w1ex".to_owned(),
                "## Not verified\n\n- The empty folder case.\n".to_owned(),
            ),
            (
                "02-keep-the-heading-n2co".to_owned(),
                "## Not verified\n\nNothing, every change is covered by the checks above.\n"
                    .to_owned(),
            ),
        ];
        let wrote = Event::parse(
            r#"{"id":"w","at":30,"kind":"command","item":"1. Write the export.","data":{"shown":"python3 - <<'EOF' (+14 lines)","outcome":"failed","exit":1,"gates":["npm run lint"]}}"#,
        )
        .expect("an event");
        let ran = [
            check("a", 20, "w1ex", "npm run lint", 0),
            check("b", 21, "w1ex", "npm test", 0),
            check("c", 22, "n2co", "npm run lint", 0),
            check("d", 23, "n2co", "npm test", 0),
        ];
        let mut events = vec![wrote];
        events.extend(ran);
        let all = checks(Some(PUNCH), &list, &events);
        let lint = all
            .iter()
            .find(|c| c.item_id.as_deref() == Some("w1ex") && c.command == "npm run lint")
            .expect("the check");
        assert_eq!(lint.result, CheckResult::Passed);
        let r = review(&list, &receipts, &all, &[], &[]);
        assert!(r.findings.iter().all(|f| f.kind != FindingKind::Failed));
        assert!(r
            .findings
            .iter()
            .all(|f| f.kind != FindingKind::Unverified || f.item_id.as_deref() == Some("s4ro")));
    }

    #[test]
    fn an_asked_check_that_never_ran_is_named_on_its_item() {
        const ASKED: &str = "# Punch List — Export\n\n## Gates\n\n_None configured._\n\n## Items\n\n- [x] **1. Write the export.** <!-- id: w1ex -->\n  - Verify: `npm test`\n";
        let mut list = items(Some(ASKED));
        list[0].receipt_id = Some("01-write-the-export-w1ex".into());
        let receipts = [(
            "01-write-the-export-w1ex".to_owned(),
            "## Not verified\n\nNothing, every change is covered by the checks above.\n".to_owned(),
        )];
        let all = checks(Some(ASKED), &list, &[]);
        let named = all
            .iter()
            .find(|c| c.item_id.as_deref() == Some("w1ex") && c.command == "npm test")
            .expect("the asked check");
        assert_eq!(named.result, CheckResult::NotVerified);
        let r = review(&list, &receipts, &all, &[], &[]);
        let finding = r
            .findings
            .iter()
            .find(|f| f.kind == FindingKind::Unverified)
            .expect("the check that never ran");
        assert_eq!(finding.item_id.as_deref(), Some("w1ex"));
        assert_eq!(finding.note.as_deref(), Some("npm test"));
    }

    #[test]
    fn the_review_starts_where_the_last_of_several_stops_says() {
        let page = |ended: &str, item: &str| {
            format!("# Morning receipt\n\n## How it ended\n\n- Ended: {ended} (UTC+04:00)\n\n## Review first\n\n- [{item}](./{item}.md) — done\n")
        };
        let ids = ["01-a-w1ex", "02-b-n2co", "03-c-n3co"].map(str::to_owned);
        // The page of the last stop stands first here, as a name's random end may put it.
        let pages = [
            page("2026-12-20 16:22:33", "03-c-n3co"),
            page("2026-12-20 04:10:00", "01-a-w1ex"),
            page("2026-12-19 23:00:00", "02-b-n2co"),
        ];
        assert_eq!(recorded_order(&pages, &ids), ["03-c-n3co"]);
    }

    #[test]
    fn the_runs_own_review_order_is_used_where_its_morning_page_records_one() {
        let mut list = items(Some(PUNCH));
        list[0].receipt_id = Some("01-a-w1ex".into());
        list[1].receipt_id = Some("02-b-n2co".into());
        let receipts = [
            ("01-a-w1ex".to_owned(), String::new()),
            ("02-b-n2co".to_owned(), String::new()),
        ];
        let morning = "# Morning receipt\n\n## Items\n\n- [1](./01-a-w1ex.md)\n\n## Review first\n\n- [2. Keep](./02-b-n2co.md) — 1 snag\n- [1. Write](./01-a-w1ex.md) — done\n- [gone](./09-gone-zzzz.md)\n\n## Next step\n\n- [1](./01-a-w1ex.md)\n".to_owned();
        let r = review(&list, &receipts, &[], &[], &[morning]);
        assert!(r.recorded_order);
        assert_eq!(r.first, ["02-b-n2co", "01-a-w1ex"]);
    }
}
