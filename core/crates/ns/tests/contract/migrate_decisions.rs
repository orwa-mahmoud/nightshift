//! `ns migrate-state` gives each decision that a filed shift's list holds as an entry a file of its
//! own, with the day, the shift, the name and the answer it has there, and makes the list the page
//! that leads to them. It names each file before it writes one, puts no question to anyone, and
//! finds nothing left to do the next time; the project's index says the same before and after.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

use nightshift_application::project::site::Site;
use nightshift_application::record::decision_pages::index_page;
use nightshift_domain::decision::{standing, State};
use nightshift_domain::{plan_records, record};
use regex::Regex;

use crate::support::{native, tree, Fixture};

const SHIFT: &str = "archive/2026-01-08-night";
/// The places a filed shift has kept its list: its inbox, and the oldest layout's.
const PLACES: [&str; 2] = ["inbox/parking-lot.md", "parking-lot.md"];

const LIST: &str = "\
# Parking lot

Decisions the shift parked.

---

- 2026-01-05 — Keep the old name? — answered by Ada, 2026-01-06: yes
- Ship the export? yes, this week (answered by Grace)
- Which folder holds the logs?
  Default: one for all

  Answered by Linus: the shift's own
- **Superseded.** The new folder answers it.
- Which colour for the button? · blue or green
  Default: blue
- Keep the tests? · answered by Ada: yes

Read the plan before you answer.
";

/// The entries of the list that have no file: words of each, then how it stands, the day it was
/// asked, the day it was answered and who answered.
const UNFILED: [(&str, State, &str, &str, &str); 5] = [
    (
        "Keep the old name?",
        State::Approved,
        "2026-01-05",
        "2026-01-06",
        "Ada",
    ),
    (
        "Ship the export?",
        State::Approved,
        "2026-01-08",
        "2026-01-08",
        "Grace",
    ),
    (
        "Which folder holds the logs?",
        State::Approved,
        "2026-01-08",
        "2026-01-08",
        "Linus",
    ),
    (
        "The new folder answers it.",
        State::Ignored,
        "2026-01-08",
        "2026-01-08",
        "",
    ),
    (
        "Which colour for the button?",
        State::Open,
        "2026-01-08",
        "",
        "",
    ),
];

/// A project whose owner is asked live, with the shift `night` filed: its list, at `place`, holds
/// six decisions, the last of which has a file as well.
fn site(f: &Fixture, place: &str) {
    f.file("state-version", "4\n");
    f.file("rules.json", "{\"askOwner\": {\"mode\": \"ask\"}}\n");
    f.file(
        &format!("{SHIFT}/punch-list.md"),
        "# Punch List — Night\n\n## Items\n\n- [x] **1. One.** <!-- id: ab12 -->\n",
    );
    f.file(
        &format!("{SHIFT}/README.md"),
        &format!("# Night\n\n[The decisions]({place})\n"),
    );
    f.file(
        &format!("{SHIFT}/inbox/decisions/keep-the-tests-zz99.md"),
        "---\nkind: decision\nshift: night\nstatus: approved\nby: Ada\ncreated: 2026-01-07\nanswered: 2026-01-07 — yes\n---\n\n# Keep the tests?\n",
    );
    f.file(&format!("{SHIFT}/{place}"), LIST);
}

/// Every record of the project, by its place.
fn records(f: &Fixture) -> Vec<(String, String)> {
    let mut all = tree(&f.project.join(".nightshift"), &f.project);
    all.retain(|(rel, _)| !rel.contains("lock"));
    all
}

fn migrate(f: &Fixture, args: &[&str]) -> String {
    let (out, err, code) = native(f, "migrate-state", args);
    assert_eq!(code, 0, "{out}{err}");
    out
}

/// The rows of the project's index, each without the place its title leads to.
fn index(f: &Fixture) -> Vec<String> {
    let link = Regex::new(r"\]\([^)]*\)").expect("compiles");
    let page = std::fs::read_to_string(f.project.join(".nightshift/decisions.md"))
        .expect("the index reads");
    let mut rows: Vec<String> = page
        .lines()
        .filter(|line| line.starts_with("| ["))
        .map(|line| link.replace_all(line, "]").into_owned())
        .collect();
    rows.sort();
    rows
}

#[test]
fn each_decision_of_a_filed_list_gets_a_file_once_and_only_when_applied() {
    for place in PLACES {
        let f = Fixture::new("filed-decisions");
        site(&f, place);
        let before = records(&f);

        let preview = migrate(&f, &[]);
        let named = preview.lines().filter(|l| l.starts_with("  decision  "));
        assert_eq!(named.count(), UNFILED.len(), "{preview}");
        assert_eq!(records(&f), before, "a preview changes nothing");

        let applied = migrate(&f, &["--apply"]);
        let after = records(&f);
        let was: BTreeSet<&String> = before.iter().map(|(rel, _)| rel).collect();
        let of_the_list = [format!("{SHIFT}/contract.md"), format!("{SHIFT}/items/")];
        let (listing, files): (Vec<_>, Vec<_>) = after
            .iter()
            .filter(|(rel, _)| !was.contains(rel))
            .filter(|(rel, _)| !of_the_list.iter().any(|at| rel.starts_with(at)))
            .partition(|(rel, _)| rel == "decisions.md");
        assert_eq!(
            listing.len(),
            1,
            "the project's index lists them: {applied}"
        );
        assert_eq!(files.len(), UNFILED.len(), "{files:#?}");
        let folder = format!("{SHIFT}/inbox/decisions/");
        for (words, state, created, answered, by) in UNFILED {
            let (rel, text) = files
                .iter()
                .find(|(rel, text)| rel.starts_with(&folder) && text.contains(words))
                .unwrap_or_else(|| panic!("no file for {words}: {files:#?}"));
            let field = |name: &str| record::get(text, name);
            assert_eq!(standing(text), state, "{text}");
            assert_eq!(field("shift"), "night", "{text}");
            assert_eq!(field("created"), created, "{text}");
            assert_eq!(field("answered"), answered, "{text}");
            assert_eq!(field("by"), by, "{text}");
            let read = plan_records::decision(rel, text).expect("the app reads the file");
            assert!(read.card.is_none(), "nobody is asked: {text}");
        }

        let again = migrate(&f, &["--apply"]);
        assert!(again.contains("nothing to do"), "{again}");
        assert_eq!(records(&f), after, "a second run changes nothing");
    }
}

#[test]
fn the_list_stays_the_page_its_links_lead_to_and_leads_on_to_each_file() {
    let link = Regex::new(r"\]\(((?:inbox/)?decisions/[^)]*)\)").expect("compiles");
    for place in PLACES {
        let f = Fixture::new("filed-page");
        site(&f, place);
        migrate(&f, &["--apply"]);
        let shift = f.project.join(".nightshift").join(SHIFT);
        let readme = std::fs::read_to_string(shift.join("README.md")).expect("the page reads");
        assert!(readme.contains(&format!("({place})")), "{readme}");
        let list = shift.join(place);
        let page = std::fs::read_to_string(&list).expect("the list reads");
        assert!(page.contains("Read the plan before you answer."), "{page}");
        let led_to: BTreeSet<_> = link
            .captures_iter(&page)
            .map(|found| list.with_file_name(&found[1]))
            .collect();
        assert_eq!(led_to.len(), UNFILED.len() + 1, "{page}");
        for file in led_to {
            assert!(file.is_file(), "{} opens from {page}", file.display());
        }
    }
}

#[test]
fn the_index_says_the_same_of_a_decision_with_a_file_and_without_one() {
    let (listed, filed) = (Fixture::new("index-listed"), Fixture::new("index-filed"));
    for f in [&listed, &filed] {
        site(f, PLACES[0]);
    }
    index_page(&Site::open(&listed.project, None).expect("the project opens"))
        .expect("the index is written");
    migrate(&filed, &["--apply"]);
    let rows = index(&listed);
    assert_eq!(rows.len(), UNFILED.len() + 1, "{rows:#?}");
    assert_eq!(rows, index(&filed));
}

fn git(dir: &Path, args: &[&str]) -> bool {
    Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .status()
        .expect("git runs")
        .success()
}

#[test]
fn the_decisions_of_a_private_list_stay_private() {
    let f = Fixture::new("filed-private");
    site(&f, PLACES[0]);
    f.file(".gitignore", "/archive/*/inbox/parking-lot.md\n");
    assert!(git(&f.project, &["init", "-q"]));
    let out = migrate(&f, &["--apply"]);
    let state = f.project.join(".nightshift");
    let shared: Vec<String> = records(&f)
        .into_iter()
        .map(|(rel, _)| rel)
        .filter(|rel| rel.contains("/inbox/"))
        .filter(|rel| !git(&state, &["check-ignore", "-q", "--no-index", "--", rel]))
        .collect();
    assert_eq!(
        shared,
        [format!("{SHIFT}/inbox/decisions/keep-the-tests-zz99.md")],
        "{out}"
    );
}
