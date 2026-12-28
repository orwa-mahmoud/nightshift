//! The planning records an earlier layout kept outside a plan's folder: the history of a started
//! plan and the notebook's entry about it go with their shift, once and whole, and everything that
//! waits, is shared, is still open or could be more than one shift's stays and is named.

use std::fs;
use std::path::Path;

use nightshift_application::attestation::{self as ops, ActionRequest, Context, Presence, Signer};
use nightshift_application::planning::plan_record::revision;
use nightshift_application::project::site::Site;
use nightshift_application::record::attestation::Vault;
use nightshift_domain::attestation::Role;

use crate::archive_whole::{all, archive, git, links_open, night, ns, read, state, there};
use crate::support::{git_identity, Fixture};

const INCOMPLETE: i32 = 4;
const CHOOSE: i32 = 3;

fn list(title: &str, item: &str, record: &str) -> String {
    let end = if record.is_empty() { "" } else { "\n" };
    let record = record.trim_end();
    format!("# Punch List — {title}\n\n## Gates\n\n## Plan\n\n{record}{end}{end}## Items\n\n- [x] **1. {item}.** <!-- id: aa11 -->\n")
}

/// The plan as it was before Start gave its items their ids.
fn planned(title: &str, item: &str, record: &str) -> String {
    list(title, item, record)
        .replace(" <!-- id: aa11 -->", "")
        .replace("- [x]", "- [ ]")
}

fn act(action: &str, at: &str, rest: &str) -> String {
    format!("- {action} · Mina · 2026-12-01 {at} (UTC+04:00) · revision {rest}\n")
}

const NIGHT: &str = "Record: `staging/plan-record.md` — Night tools\n\n";
/// The notebook: an entry of the plan `night` started from, whose header still reads open, and an
/// open one about something else.
fn book() -> String {
    let at = revision(&planned("Night", "One", NIGHT));
    book_at(&at)
}

fn book_at(at: &str) -> String {
    format!("# Plan Record\n\n> The notebook.\n\n---\n\n\
- **Night tools** · open since 2026-12-01 09:00 (UTC+04:00) · captured: staging/plans/night.md · revision {at}\n  - Decided: wide brushes, see [the record](records/night.md).\n  - Rejected: rollers — they drip.\n\n\
- **Day tools** · open since 2026-12-02 09:00 (UTC+04:00)\n  - Open: which colour?\n")
}

/// A filed shift `night`, with the record of its start and the notebook's entry left in staging,
/// beside a discussion of something else.
fn filed(name: &str) -> Fixture {
    let f = Fixture::new(name);
    f.file("state-version", "5\n");
    f.file("rules.json", "{}\n");
    f.file("archive/night/.shift-id", "abcdef0123456789\n");
    f.file("archive/night/punch-list.md", &list("Night", "One", NIGHT));
    f.file(
        "archive/night/README.md",
        "# Night\n\n- [Plan record](../../staging/records/night.md)\n",
    );
    f.file("staging/records/night.md", &history());
    f.file("staging/plan-record.md", &book());
    f
}

fn history() -> String {
    let at = revision(&planned("Night", "One", NIGHT));
    format!(
        "# Record — Night\n\n{}{}",
        act("approved", "10:00", &format!("{at} · note: go")),
        act("started", "11:00", &format!("{at} · run night"))
    )
}

fn repair(f: &Fixture, rest: &[&str]) -> (String, i32) {
    ns(f, &[&["repair", "archive"], rest].concat())
}

/// The command a line offers for filing a record, as its arguments.
fn offered(said: &str) -> Vec<String> {
    let at = said
        .find("--file")
        .unwrap_or_else(|| panic!("a command: {said}"));
    said[at..]
        .split_whitespace()
        .take(4)
        .map(|w| w.trim_matches('\'').to_owned())
        .collect()
}

#[test]
fn the_history_of_a_filed_shift_joins_it_once_and_the_rest_stays() {
    let f = filed("older-filed");
    let before = all(&f);
    let (doctor, _) = ns(&f, &["doctor"]);
    let (preview, code) = ns(&f, &["migrate-state"]);
    assert_eq!(code, 0, "{preview}");
    let (check, code) = repair(&f, &["--check"]);
    assert_eq!(code, INCOMPLETE, "{check}");
    for said in [&doctor, &preview, &check] {
        assert!(said.contains("staging/records/night.md"), "{said}");
        assert!(said.contains("\"Night tools\""), "{said}");
        assert!(said.contains("archive/night"), "{said}");
        assert!(said.contains("\"Day tools\" stays"), "{said}");
    }
    assert_eq!(all(&f), before, "looking changes nothing");

    let (out, code) = repair(&f, &[]);
    assert_eq!(code, 0, "{out}");
    assert!(!there(&f, "staging/records/night.md"));
    assert_eq!(read(&f, "archive/night/plan-record.md"), history());
    let discussion = read(&f, "archive/night/discussion.md");
    assert!(discussion.contains("- **Night tools** · open since 2026-12-01 09:00"));
    assert!(discussion.contains("  - Rejected: rollers — they drip."));
    let book = read(&f, "staging/plan-record.md");
    assert!(!book.contains("Night tools"), "{book}");
    assert!(book.contains(
        "- **Day tools** · open since 2026-12-02 09:00 (UTC+04:00)\n  - Open: which colour?"
    ));
    for page in [
        "archive/night/README.md",
        "archive/night/discussion.md",
        "staging/plan-record.md",
    ] {
        links_open(&f, page, &[]);
    }

    let after = all(&f);
    let (out, code) = repair(&f, &[]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(all(&f), after, "a second run adds nothing");
}

#[test]
fn a_filing_cut_before_the_original_went_adds_nothing_twice() {
    let f = filed("older-cut");
    // The shift's own record has the start already, and a line of its own.
    let own = history() + &act("reviewed", "23:00", "1.2.3");
    f.file("archive/night/plan-record.md", &own);
    // Its discussion has the entry, one link of it already updated.
    f.file("archive/night/evidence.md", "brushes\n");
    let entry = "- **Night tools** · open since 2026-12-01 09:00 (UTC+04:00) · captured: archive/night/punch-list.md\n  - See [it](LINK).\n";
    let book = |text: &str| format!("# Plan Record\n\n---\n\n{text}");
    f.file(
        "staging/plan-record.md",
        &book(&entry.replace("LINK", "../archive/night/evidence.md")),
    );
    let discussion = book(&entry.replace("LINK", "evidence.md"));
    f.file("archive/night/discussion.md", &discussion);
    let (out, code) = repair(&f, &["--shift", "night"]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(read(&f, "archive/night/plan-record.md"), own);
    assert_eq!(read(&f, "archive/night/discussion.md"), discussion);
    assert!(!there(&f, "staging/records/night.md"));
    assert!(!read(&f, "staging/plan-record.md").contains("Night tools"));
}

#[test]
fn a_plan_that_waits_keeps_its_records_and_a_newer_one_of_the_same_name_is_not_touched() {
    let f = filed("older-waits");
    let newer = planned(
        "Night",
        "Another",
        "Record: `staging/plan-record.md` — Night again\n\n",
    );
    f.file("plans/night/punch-list.md", &newer);
    f.file("plans/night/.plan-id", "id=0011223344556677\n");
    let day = planned(
        "Day",
        "Two",
        "Record: `staging/plan-record.md` — Day tools\n\n",
    );
    f.file("plans/day/punch-list.md", &day);
    let approved = format!(
        "# Record — Day\n\n{}",
        act("approved", "12:00", &revision(&day))
    );
    f.file("staging/records/day.md", &approved);
    let (out, code) = repair(&f, &[]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(read(&f, "archive/night/plan-record.md"), history(), "{out}");
    assert_eq!(read(&f, "plans/night/punch-list.md"), newer);
    assert!(!there(&f, "plans/night/plan-record.md"));
    assert_eq!(read(&f, "staging/records/day.md"), approved);
    assert!(read(&f, "staging/plan-record.md").contains("**Day tools**"));
    let (out, code) = repair(
        &f,
        &["--file", "staging/records/day.md", "--shift", "night"],
    );
    assert_eq!(code, 2, "{out}");
    assert_eq!(read(&f, "staging/records/day.md"), approved);
}

#[test]
fn what_could_be_another_shifts_is_the_owners_to_decide() {
    let at = revision(&planned("Night", "One", NIGHT));
    let other = revision(&planned("Night", "Other", NIGHT));
    let started = |rev: &str| act("started", "11:00", &format!("{rev} · run night"));
    let record = |lines: &str| format!("# Record — Night\n\n{lines}");
    let own = record(&started(&at));
    for (case, staged, filed_record) in [
        (
            "another revision than the shift works from",
            record(&started(&other)),
            None,
        ),
        (
            "a start the shift's own record dates otherwise",
            record(&started(&other)),
            Some(own),
        ),
        (
            "approved again after the shift started",
            record(&(started(&at) + &act("approved", "20:00", &other))),
            None,
        ),
        (
            "a second start that is not here",
            record(&(started(&at) + &act("started", "20:00", &format!("{other} · run dusk")))),
            None,
        ),
        (
            "no start at all",
            record(&act("approved", "09:00", &other)),
            None,
        ),
    ] {
        let f = filed("older-unsure");
        f.file("staging/plan-record.md", "# Plan Record\n\n---\n");
        f.file("staging/records/night.md", &staged);
        if let Some(own) = &filed_record {
            f.file("archive/night/plan-record.md", own);
        }
        let before = all(&f);
        let (out, code) = repair(&f, &[]);
        assert_eq!(code, CHOOSE, "{case}: {out}");
        assert_eq!(all(&f), before, "{case}: nothing is filed unasked");
        let command = offered(&out);
        let args: Vec<&str> = command.iter().map(String::as_str).collect();
        let (out, code) = repair(&f, &args);
        assert_eq!(code, 0, "{case}: {out}");
        assert!(!there(&f, "staging/records/night.md"), "{case}");
        let joined = read(&f, "archive/night/plan-record.md");
        for line in staged
            .lines()
            .chain(filed_record.iter().flat_map(|t| t.lines()))
        {
            assert!(joined.contains(line), "{case}: {line} is kept in {joined}");
        }
    }
}

#[test]
fn an_entry_only_a_name_ties_to_a_shift_is_not_filed_until_the_owner_says_so() {
    let f = filed("older-entry");
    // The shift's list names no entry: the title is all they have in common.
    f.file(
        "archive/night/punch-list.md",
        &list("Night tools", "One", ""),
    );
    let before = read(&f, "staging/plan-record.md");
    let (out, code) = repair(&f, &["--check"]);
    assert_eq!(
        code, INCOMPLETE,
        "the record of its start is still to file: {out}"
    );
    let line = out
        .lines()
        .find(|l| l.contains("\"Night tools\""))
        .expect("the entry is named");
    let command = offered(line);
    let args: Vec<&str> = command.iter().map(String::as_str).collect();
    let (doctor, _) = ns(&f, &["doctor", "--json"]);
    let reports: serde_json::Value = serde_json::from_str(&doctor).expect("JSON");
    let offers = reports[0]["findings"]
        .as_array()
        .and_then(|all| all.iter().find_map(|f| f["choices"].get(0)))
        .expect("a choice");
    let same: Vec<&str> = ["repair", "archive"].iter().chain(&args).copied().collect();
    assert_eq!(offers["fix"], serde_json::json!(same));
    assert_eq!(offers["shift"], "archive/night");
    // An entry edited since it was listed is another entry.
    f.file(
        "staging/plan-record.md",
        &before.replace("they drip", "they spit"),
    );
    let (out, code) = repair(&f, &args);
    assert_eq!(code, 2, "{out}");
    f.file("staging/plan-record.md", &before);
    let (out, code) = repair(&f, &args);
    assert_eq!(code, 0, "{out}");
    assert!(read(&f, "archive/night/discussion.md").contains("they drip"));
    assert!(!read(&f, "staging/plan-record.md").contains("they drip"));
    assert!(read(&f, "staging/plan-record.md").contains("**Day tools**"));
}

#[test]
fn a_state_repository_of_its_own_is_reconciled_and_a_team_s_records_are_left() {
    git_identity();
    let own = filed("older-own-git");
    git(&state(&own), &["init", "-q"]);
    git(&state(&own), &["add", "-A"]);
    git(&state(&own), &["commit", "-q", "-m", "Records"]);
    git(&own.project, &["init", "-q"]);
    let (out, code) = repair(&own, &[]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(read(&own, "archive/night/plan-record.md"), history());
    assert!(!there(&own, "staging/records/night.md"));

    let team = filed("older-team");
    git(&team.project, &["init", "-q"]);
    left_to_the_team(&team, &team.project);

    // The same records are the team's too once the state folder's own repository has a remote.
    let apart = filed("older-team-apart");
    let records = state(&apart);
    git(&records, &["init", "-q"]);
    git(&records, &["remote", "add", "origin", "elsewhere.git"]);
    left_to_the_team(&apart, &records);
}

/// Requires a repair and a migration to leave the older records of `team` where they are, once
/// `repository` holds them, whoever names them.
fn left_to_the_team(team: &Fixture, repository: &Path) {
    git(repository, &["add", "-A"]);
    git(repository, &["commit", "-q", "-m", "Share the plans"]);
    let before = all(team);
    let (out, code) = repair(team, &[]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("staging/records/night.md stays"), "{out}");
    // Not even when somebody names it.
    let entry = format!(
        "staging/plan-record.md#{}",
        &nightshift_domain::digest::sha256_hex(
            nightshift_domain::archive::links(
                book()
                    .split("---\n\n")
                    .nth(1)
                    .and_then(|t| t.split("\n\n").next())
                    .expect("the first entry"),
                |_| String::new(),
            )
            .trim_end()
            .as_bytes()
        )[..8]
    );
    for name in ["staging/records/night.md", entry.as_str()] {
        let (out, code) = repair(team, &["--file", name, "--shift", "night"]);
        assert_eq!(code, 2, "{out}");
        assert!(out.contains("it is the team's"), "{out}");
    }
    let (out, code) = ns(team, &["migrate-state", "--apply"]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(all(team), before, "{out}");
}

#[test]
fn a_record_git_hides_is_not_filed_where_git_would_show_it() {
    let f = filed("older-private");
    git(&f.project, &["init", "-q"]);
    f.file(".gitignore", "/staging/\n");
    let (out, code) = repair(&f, &[]);
    assert_eq!(code, INCOMPLETE, "{out}");
    assert!(there(&f, "staging/records/night.md"), "{out}");
    assert!(!there(&f, "archive/night/plan-record.md"));
}

#[test]
fn a_shift_filed_now_takes_its_older_records_with_it() {
    let f = night("older-now");
    let text = read(&f, "shifts/night/punch-list.md")
        .replace("## Items", &format!("## Plan\n\n{NIGHT}## Items"));
    f.file("shifts/night/punch-list.md", &text);
    let at = revision(&text);
    f.file("staging/plan-record.md", &book_at(&at));
    f.file(
        "shifts/night/plan-record.md",
        &format!(
            "# Record — night\n\n{}",
            act("started", "11:00", &format!("{at} · shift night"))
        ),
    );
    let (out, code) = repair(&f, &["--check"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        !out.contains("Night tools"),
        "its shift has work left: {out}"
    );
    let (out, code) = archive(&f);
    assert_eq!(code, 0, "{out}");
    assert!(
        read(&f, "archive/night/discussion.md").contains("**Night tools**"),
        "{out}"
    );
    assert!(!read(&f, "staging/plan-record.md").contains("**Night tools**"));
    assert!(read(&f, "staging/plan-record.md").contains("**Day tools**"));
}

#[test]
fn filing_closed_entries_takes_only_the_shifts_own() {
    let f = filed("older-closed");
    f.file(
        "plans/export/punch-list.md",
        &planned("Export", "Write", ""),
    );
    let entry = |name: &str, end: &str| {
        format!("- **{name}** · open since 2026-12-01 09:00 (UTC+04:00) · {end}\n")
    };
    let waits = entry("CSV", "captured: staging/plans/export.md");
    let dropped = entry("Fax", "dropped: nobody asked");
    let own = entry("Brushes", "captured: archive/night/punch-list.md");
    f.file(
        "staging/plan-record.md",
        &format!("# Plan Record\n\n---\n\n{waits}{dropped}{own}"),
    );
    let file = || {
        let site = Site::open(&f.project, None).expect("the layout reads");
        let group = state(&f).join("archive/night");
        nightshift_application::filing::archive_files::review_source(
            &site,
            "plan-record",
            &group,
            "night",
        )
        .expect("the notebook is read");
    };
    // A notebook the project shares is its team's.
    git_identity();
    git(&f.project, &["init", "-q"]);
    git(&f.project, &["add", "-f", ".nightshift/staging"]);
    let before = all(&f);
    file();
    assert_eq!(all(&f), before);
    git(
        &f.project,
        &["rm", "-q", "-r", "--cached", ".nightshift/staging"],
    );
    file();
    let book = read(&f, "staging/plan-record.md");
    assert!(book.contains(&waits) && book.contains(&dropped), "{book}");
    assert!(!book.contains("**Brushes**"), "{book}");
    assert!(read(&f, "archive/night/staging/plan-record.md").contains(&own));
}

#[test]
fn an_open_discussion_stays_whatever_it_names_and_a_choice_is_about_one_entry() {
    let f = filed("older-again");
    let (out, code) = repair(&f, &[]);
    assert_eq!(code, 0, "{out}");
    // Then a new discussion is opened under the old name, and one that names the old revision.
    let at = revision(&planned("Night", "One", NIGHT));
    let book = |entries: &str| format!("# Plan Record\n\n---\n\n{entries}");
    for opened in [
        "- **Night tools** · open since 2026-12-18 10:00 (UTC+04:00)\n  - Open: should the second version have rollers?\n".to_owned(),
        format!("- **More tools** · open since 2026-12-19 10:00 (UTC+04:00) · revision {at}\n"),
    ] {
        f.file("staging/plan-record.md", &book(&opened));
        let before = all(&f);
        let (out, code) = repair(&f, &[]);
        assert_eq!(code, CHOOSE, "{out}");
        assert_eq!(all(&f), before, "{out}");
    }
    // Two closed entries of that name: the owner files the first.
    let one = "- **Night tools** · 2026-12-03 · dropped: too dear\n";
    let other = "- **Night tools** · 2026-12-04 · dropped: too slow\n";
    f.file("staging/plan-record.md", &book(&format!("{one}{other}")));
    let (out, code) = repair(&f, &[]);
    assert_eq!(code, CHOOSE, "{out}");
    let command = offered(&out);
    let args: Vec<&str> = command.iter().map(String::as_str).collect();
    let (out, code) = repair(&f, &args);
    assert_eq!(code, 0, "{out}");
    let (out, code) = repair(&f, &[]);
    assert_eq!(code, CHOOSE, "{out}");
    let left = read(&f, "staging/plan-record.md");
    assert!(!left.contains(one) && left.contains(other), "{left}");
}

#[test]
fn a_start_that_names_no_revision_is_not_proof() {
    let f = filed("older-nameless");
    f.file("staging/plan-record.md", "# Plan Record\n\n---\n");
    let own = format!(
        "# Record — Night\n\n{}",
        act("started", "12:00", "9.9.9 · shift night").replace("Mina", "Ali")
    );
    f.file("archive/night/plan-record.md", &own);
    let older = "# Record — Night\n\n- approved · Mina · 2026-11-01 10:00\n- started · Mina · 2026-11-01 11:00 · run night\n";
    f.file("staging/records/night.md", older);
    let (out, code) = repair(&f, &[]);
    assert_eq!(code, CHOOSE, "{out}");
    assert_eq!(read(&f, "archive/night/plan-record.md"), own);
    assert_eq!(read(&f, "staging/records/night.md"), older);
}

#[test]
fn two_reviews_in_the_same_words_are_both_kept() {
    let f = filed("older-reviews");
    let own = history() + "\n## Review by Ali\n\n- Looks right.\n";
    let older = history() + "\n## Review by Omar\n\n- Looks right.\n\n— Omar, 2026-12-02\n";
    f.file("archive/night/plan-record.md", &own);
    f.file("staging/records/night.md", &older);
    let (out, code) = repair(&f, &[]);
    assert_eq!(code, 0, "{out}");
    let both = format!("{own}\n## Review by Omar\n\n- Looks right.\n\n— Omar, 2026-12-02\n");
    assert_eq!(read(&f, "archive/night/plan-record.md"), both);
    assert!(!there(&f, "staging/records/night.md"));
    // As a filing stopped before the original went leaves it.
    f.file("staging/records/night.md", &older);
    let (out, code) = repair(&f, &[]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(read(&f, "archive/night/plan-record.md"), both);
}

#[test]
fn start_takes_the_staged_record_that_is_its_plans_and_leaves_any_other() {
    let site =
        |f: &Fixture| Site::open(&f.project, Some("night".into())).expect("the layout reads");
    let take = |f: &Fixture| {
        nightshift_application::planning::plan_record::take(&site(f), "night")
            .expect("the record is taken");
    };
    let f = night("older-start");
    let at = revision(&read(&f, "shifts/night/punch-list.md"));
    let own = format!(
        "# Record — night\n\n{}\n## Review by Ali\n\n- Looks right.\n",
        act("approved", "10:00", &at)
    );
    f.file("staging/records/night.md", &own);
    take(&f);
    assert_eq!(read(&f, "shifts/night/plan-record.md"), own);
    assert!(!there(&f, "staging/records/night.md"));

    let other = format!("# Record — night\n\n{}", act("approved", "09:00", "1.2.3"));
    f.file("staging/records/night.md", &other);
    take(&f);
    assert_eq!(read(&f, "shifts/night/plan-record.md"), own);
    assert_eq!(read(&f, "staging/records/night.md"), other);

    // The team's copy stays, though it is of this very plan.
    f.file("staging/records/night.md", &own);
    git_identity();
    git(&f.project, &["init", "-q"]);
    git(&f.project, &["add", "-f", ".nightshift/staging/records"]);
    take(&f);
    assert_eq!(read(&f, "staging/records/night.md"), own);
}

#[test]
fn what_a_stopped_filing_left_half_written_is_settled_by_the_next_command() {
    // No process has this id.
    let gone = "999999999";
    let older = "staging/records/night.md";
    let part = format!("archive/night/.plan-record.md.{gone}.part");
    let earlier = format!("archive/night/.contract.md.{gone}");
    let was = format!("staging/records/.night.md.{gone}.was");
    let next = format!("staging/records/.night.md.{gone}.next");
    let stopped = |name: &str| {
        let f = filed(name);
        // The record was set aside to be removed, and a copy never took its place.
        fs::remove_file(state(&f).join(older)).expect("set aside");
        f.file(&was, &history());
        f.file(&next, "");
        f.file(&part, &history()[..20]);
        let contract = state(&f).join("archive/night/contract.md");
        f.file(
            &earlier,
            &fs::read_to_string(contract).expect("the contract"),
        );
        // Named alike, and nobody's copy.
        f.file("inbox/.notes.2024", "mine\n");
        f.file("inbox/.env.2024.part", "mine\n");
        f
    };
    let hidden = [&part, &earlier, &was, &next];

    let f = stopped("older-stopped");
    let before = all(&f);
    let (out, code) = repair(&f, &["--check"]);
    assert_eq!(code, INCOMPLETE, "{out}");
    assert_eq!(all(&f), before, "{out}");
    for left in hidden {
        assert!(out.contains(left.as_str()), "{left}: {out}");
    }
    let (out, code) = repair(&f, &[]);
    assert_eq!(code, 0, "{out}");
    for left in hidden {
        assert!(!there(&f, left), "{left}: {out}");
    }
    assert!(!there(&f, older), "{out}");
    assert_eq!(read(&f, "archive/night/plan-record.md"), history());
    assert!(there(&f, "inbox/.notes.2024"));
    let (out, code) = repair(&f, &["--check"]);
    assert_eq!(code, 0, "{out}");

    let f = stopped("older-cleaned");
    // One whose writer still runs is that writer's.
    let mut writer = crate::support::sleeper();
    let busy = format!("inbox/.snag-log.md.{}.part", writer.id());
    f.file(&busy, "- a");
    let before = all(&f);
    let (out, code) = ns(&f, &["clean"]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(all(&f), before, "{out}");
    let (out, code) = ns(&f, &["clean", "--apply"]);
    writer.kill().expect("the writer ends");
    writer.wait().expect("the writer ended");
    assert_eq!(code, 0, "{out}");
    for left in hidden {
        assert!(!there(&f, left), "{left}: {out}");
    }
    assert_eq!(read(&f, older), history(), "the record is whole again");
    assert!(there(&f, &busy) && there(&f, "inbox/.notes.2024"), "{out}");
}

/// The same leftovers in layout 3: the shift live and ended, or filed inside a dated group.
#[test]
fn a_migration_moves_a_started_plans_record_and_names_the_rest() {
    for home in ["runs/night", "archive/2026-12-01/runs/night"] {
        let f = filed("older-migrate");
        // Layout 3 keeps a list in one file.
        let night = state(&f).join("archive/night");
        let text = read(&f, "archive/night/punch-list.md");
        f.file("state-version", "3\n");
        fs::remove_file(night.join("contract.md")).expect("the contract goes");
        fs::remove_dir_all(night.join("items")).expect("the items go");
        fs::write(night.join("punch-list.md"), text).expect("the one file");
        fs::rename(state(&f).join("archive/night"), state(&f).join("night")).expect("set aside");
        fs::create_dir_all(state(&f).join(home)).expect("a folder");
        fs::remove_dir(state(&f).join(home)).expect("free");
        fs::rename(state(&f).join("night"), state(&f).join(home)).expect("placed");
        // A newer plan of the same name, staged as a file.
        let newer = planned("Night", "Another", "");
        f.file("staging/plans/night.md", &newer);
        let (preview, code) = ns(&f, &["migrate-state"]);
        assert_eq!(code, 0, "{preview}");
        assert!(preview.contains("\"Day tools\" stays"), "{preview}");
        assert!(there(&f, "staging/records/night.md"));
        let (out, code) = ns(&f, &["migrate-state", "--apply"]);
        assert_eq!(code, 0, "{out}");
        let dir = if home.starts_with("runs") {
            "shifts/night".to_owned()
        } else {
            let mut names = fs::read_dir(state(&f).join("archive")).expect("the archive");
            let name = names.find_map(Result::ok).expect("a shift").file_name();
            format!("archive/{}", name.to_string_lossy())
        };
        assert_eq!(
            read(&f, &format!("{dir}/plan-record.md")),
            history(),
            "{out}"
        );
        assert_eq!(read(&f, "plans/night/punch-list.md"), newer);
        assert!(!there(&f, "plans/night/plan-record.md"), "{out}");
        let after = all(&f);
        let (out, code) = ns(&f, &["migrate-state", "--apply"]);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("nothing to do"), "{out}");
        assert_eq!(all(&f), after);
    }
}

/// The command an apply prints for an entry files it afterwards, though the apply itself pointed the
/// entry's link at the new place of the shift's list.
#[test]
fn the_command_a_migration_offers_still_names_the_entry_after_it() {
    let f = Fixture::new("older-offered");
    f.file("state-version", "4\n");
    f.file("rules.json", "{}\n");
    let night = state(&f).join("archive/night");
    fs::create_dir_all(&night).expect("a filed shift");
    fs::write(night.join(".shift-id"), "abcdef0123456789\n").expect("its id");
    fs::write(
        night.join("punch-list.md"),
        "# Punch List — Night\n\n## Items\n\n- [x] **1. One** <!-- id: aa11 -->\n",
    )
    .expect("the one file");
    f.file(
        "staging/plan-record.md",
        "# Plan Record\n\n---\n\n- **Night tools** · merged into [Night](../archive/night/punch-list.md).\n",
    );
    let (out, code) = ns(&f, &["migrate-state", "--apply"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        read(&f, "staging/plan-record.md").contains("(../archive/night/contract.md)"),
        "{out}"
    );
    let line = out
        .lines()
        .find(|l| l.contains("\"Night tools\"") && l.contains("--file"))
        .unwrap_or_else(|| panic!("the entry is named: {out}"));
    let command = offered(line);
    let args: Vec<&str> = command.iter().map(String::as_str).collect();
    let (said, code) = repair(&f, &args);
    assert_eq!(code, 0, "{said}");
    assert!(read(&f, "archive/night/discussion.md").contains("**Night tools**"));
}

/// The last line an apply ends with, on a project where it has no record to move.
fn migration_ends(f: &Fixture) -> String {
    let (out, code) = ns(f, &["migrate-state", "--apply"]);
    assert_eq!(code, 0, "{out}");
    out.lines().last().unwrap_or_default().to_owned()
}

#[test]
fn a_migration_that_moves_nothing_still_says_what_is_left() {
    let f = Fixture::new("older-left");
    f.file("state-version", "5\n");
    f.file("rules.json", "{}\n");
    f.file("archive/night/.shift-id", "abcdef0123456789\n");
    f.file("archive/night/punch-list.md", &list("Night", "One", NIGHT));

    let no_entry = migration_ends(&f);
    assert!(no_entry.contains("Archive skill"), "{no_entry}");

    f.file(
        "archive/history-index.md",
        "# Archived shifts\n\n## night — Night (0.23.0)\n\nevidence: night/receipts/\n",
    );
    let nothing = migration_ends(&f);
    assert!(nothing.contains("complete"), "{nothing}");

    f.file("staging/plan-record.md", &book());
    let a_note = migration_ends(&f);
    assert!(a_note.contains("Archive skill"), "{a_note}");
}

#[test]
fn signed_actions_verify_as_before_once_the_records_are_filed() {
    let f = filed("older-signed");
    // Mina signs while the plan waits; Start then moved it, and its shift is filed.
    f.file("plans/night/punch-list.md", &planned("Night", "One", NIGHT));
    let vault = Vault::files(f.project.join(".home/.config/nightshift"));
    let site = Site::open(&f.project, None).expect("the layout reads");
    let clock = || "2026-12-01T00:00:00Z".to_owned();
    let ctx = Context {
        site: &site,
        vault: &vault,
        writer: "attest-mina".to_owned(),
        clock: &clock,
    };
    ops::register(&ctx, Presence::Confirmed, Some("mina"), "laptop", None).expect("a key");
    let request = ActionRequest {
        action: "plan.approve".into(),
        targets: vec!["plan:night".into()],
        outcome: "approved".into(),
        role: Some(Role::Approved),
        ..ActionRequest::default()
    };
    ops::record(&ctx, Signer::Person(Presence::Confirmed), &request).expect("mina approves");
    fs::remove_dir_all(state(&f).join("plans/night")).expect("the plan waits no more");
    let signed = || -> Vec<(String, String)> {
        let report = ops::verify(&ctx).expect("verify");
        report
            .actions
            .iter()
            .filter(|c| c.payload.action == "plan.approve")
            .map(|c| {
                (
                    c.payload.action_id.clone(),
                    c.verdict.verification.word().to_owned(),
                )
            })
            .collect()
    };
    let before = signed();
    assert_eq!(before.len(), 1);
    let (out, code) = repair(&f, &[]);
    assert_eq!(code, 0, "{out}");
    assert!(!there(&f, "staging/records/night.md"));
    assert_eq!(signed(), before);
}
