//! `ns tick`, as the worker calls it through the launcher: an open item named by its number, its
//! id or its label is ticked with only its box changed; an item already ticked is said to be and
//! left; a stopped or unknown item, or a name more than one item answers to, is refused with its
//! repair; an item missing its closing records is refused, one reason and its repair for each,
//! and left open; a record that cannot be read as text is not called missing. The tables of those
//! records' cases are the clock-out gate's too.

use std::path::Path;
use std::process::Command;

use crate::support::{execute, Fixture};

/// One reason an item may not close yet, as both callers give it: the refusal's topic, why, and
/// what the worker does about it.
pub struct Owed {
    pub topic: &'static str,
    pub reason: &'static str,
    pub repair: &'static str,
}

/// One way an item's closing records can stand: the rules, the files beside the shift's punch list,
/// and what the item still owes, nothing when it may close.
pub struct Case {
    pub name: &'static str,
    pub rules: &'static str,
    pub files: &'static [(&'static str, &'static str)],
    pub owed: &'static [Owed],
}

const NO_RECEIPT: Owed = Owed {
    topic: "receipt",
    reason: "1. Import the statements. has no receipt at .nightshift/shifts/night/receipts/01-import-the-statements-aa11.md",
    repair: "write the item's receipt at .nightshift/shifts/night/receipts/01-import-the-statements-aa11.md",
};

const RECEIPT_WITHOUT_TEXT: Owed = Owed {
    topic: "receipt",
    reason: "the receipt of 1. Import the statements. at .nightshift/shifts/night/receipts/01-import-the-statements-aa11.md holds nothing you wrote",
    repair: "write the item's receipt in .nightshift/shifts/night/receipts/01-import-the-statements-aa11.md; the lines Nightshift writes there do not count",
};

const NO_PAGE: Owed = Owed {
    topic: "diagram",
    reason: "receipts.evidence.architecture is on and .nightshift/shifts/night/receipts/architecture.md is not there",
    repair: "write the architecture diagram at .nightshift/shifts/night/receipts/architecture.md; the first item ticked writes it, whether or not it changed the structure",
};

const EMPTY_PAGE: Owed = Owed {
    topic: "diagram",
    reason: "receipts.evidence.architecture is on and .nightshift/shifts/night/receipts/architecture.md is empty",
    repair: "write the architecture diagram at .nightshift/shifts/night/receipts/architecture.md; the first item ticked writes it, whether or not it changed the structure",
};

const RECEIPTS_ONLY: &str = r#"{"receipts": {"evidence": {"architecture": "off"}}}"#;
const WITH_DIAGRAM: &str = r#"{"receipts": {"evidence": {"architecture": "on"}}}"#;

const RECEIPT: (&str, &str) = (
    "receipts/01-import-the-statements-aa11.md",
    "# 1. Import the statements.\n\n## What was delivered\n\nThe importer reads the bank's CSV export into the ledger.\n",
);
const PAGE: (&str, &str) = (
    "receipts/architecture.md",
    "```mermaid\ngraph TD; csv[CSV export] --> importer --> ledger\n```\n",
);

/// The table both `ns tick` and the clock-out gate are run through.
pub const CASES: &[Case] = &[
    Case {
        name: "receipt-missing",
        rules: RECEIPTS_ONLY,
        files: &[],
        owed: &[NO_RECEIPT],
    },
    Case {
        name: "receipt-empty",
        rules: RECEIPTS_ONLY,
        files: &[("receipts/01-import-the-statements-aa11.md", "")],
        owed: &[RECEIPT_WITHOUT_TEXT],
    },
    Case {
        name: "receipt-runtime-lines-only",
        rules: RECEIPTS_ONLY,
        files: &[(
            "receipts/01-import-the-statements-aa11.md",
            "# 1. Import the statements.\n\n<!-- item: 1. Import the statements. -->\n**Duration:** 12m\n<!-- nightshift:architecture -->\n**Architecture after this item:** [architecture.md](./01-import-the-statements-aa11/architecture.md)\n<!-- /nightshift:architecture -->\n",
        )],
        owed: &[RECEIPT_WITHOUT_TEXT],
    },
    Case {
        name: "receipt-written",
        rules: RECEIPTS_ONLY,
        files: &[RECEIPT],
        owed: &[],
    },
    Case {
        name: "page-missing",
        rules: WITH_DIAGRAM,
        files: &[RECEIPT],
        owed: &[NO_PAGE],
    },
    Case {
        name: "page-empty",
        rules: WITH_DIAGRAM,
        files: &[RECEIPT, ("receipts/architecture.md", " \n\n")],
        owed: &[EMPTY_PAGE],
    },
    Case {
        name: "receipt-and-page-missing",
        rules: WITH_DIAGRAM,
        files: &[],
        owed: &[NO_RECEIPT, NO_PAGE],
    },
    Case {
        name: "receipt-and-page-written",
        rules: WITH_DIAGRAM,
        files: &[RECEIPT, PAGE],
        owed: &[],
    },
    Case {
        name: "both-settings-off",
        rules: r#"{"receipts": {"enabled": false, "evidence": {"architecture": "off"}}}"#,
        files: &[],
        owed: &[],
    },
    Case {
        name: "receipts-off-diagram-on",
        rules: r#"{"receipts": {"enabled": false, "evidence": {"architecture": "on"}}}"#,
        files: &[],
        owed: &[],
    },
    Case {
        name: "custom-template-without-diagram-line",
        rules: r#"{"receipts": {"templatePath": "receipt-template.md", "evidence": {"architecture": "on"}}}"#,
        files: &[
            (
                "receipts/01-import-the-statements-aa11.md",
                "# Import the statements\n\n## Outcome\n\nShipped.\n\n## How I checked it\n\nRan the import on November's file.\n",
            ),
            PAGE,
        ],
        owed: &[],
    },
];

/// How a record that is there cannot be read as text.
pub enum Unread {
    /// Saved as UTF-16, as Windows PowerShell's `>` writes.
    Utf16,
    /// Saved as Latin-1, a byte for each letter.
    Latin1,
    /// Without read permission.
    Locked,
}

/// A record of `CASES`' "receipt-and-page-written" case that is there but cannot be read as text.
pub struct Unreadable {
    pub name: &'static str,
    pub record: (&'static str, &'static str),
    pub how: Unread,
}

const ACCENTED_RECEIPT: (&str, &str) = (
    "receipts/01-import-the-statements-aa11.md",
    "# 1. Import the statements.\n\n## What was delivered\n\nThe importer reads the bank's relevé export into the ledger.\n",
);

const UNREADABLE: &[Unreadable] = &[
    Unreadable {
        name: "receipt-utf-16",
        record: ACCENTED_RECEIPT,
        how: Unread::Utf16,
    },
    Unreadable {
        name: "receipt-latin-1",
        record: ACCENTED_RECEIPT,
        how: Unread::Latin1,
    },
    Unreadable {
        name: "receipt-locked",
        record: RECEIPT,
        how: Unread::Locked,
    },
    Unreadable {
        name: "page-utf-16",
        record: PAGE,
        how: Unread::Utf16,
    },
    Unreadable {
        name: "page-locked",
        record: PAGE,
        how: Unread::Locked,
    },
];

/// The records that cannot be read as text on this system: read permission is taken off a file only
/// where the tests can do it.
pub fn unreadable() -> impl Iterator<Item = &'static Unreadable> {
    UNREADABLE
        .iter()
        .filter(|u| cfg!(unix) || !matches!(u.how, Unread::Locked))
}

/// The case whose receipt and diagram are both written, which `Unreadable` records stand in.
pub fn written() -> &'static Case {
    CASES
        .iter()
        .find(|c| c.name == "receipt-and-page-written")
        .expect("the case is in the table")
}

/// Writes `u`'s record in the shift laid out in `f` so that it cannot be read as text.
pub fn make_unreadable(f: &Fixture, u: &Unreadable) {
    let (rel, text) = u.record;
    let path = f.project.join(".nightshift/shifts/night").join(rel);
    let bytes: Vec<u8> = match u.how {
        Unread::Utf16 => [0xFF, 0xFE]
            .into_iter()
            .chain(text.encode_utf16().flat_map(u16::to_le_bytes))
            .collect(),
        Unread::Latin1 => text
            .chars()
            .map(|c| u8::try_from(u32::from(c)).expect("a Latin-1 letter"))
            .collect(),
        Unread::Locked => text.as_bytes().to_vec(),
    };
    crate::support::write_record(&path, bytes).expect("the record is written");
    #[cfg(unix)]
    if matches!(u.how, Unread::Locked) {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o200))
            .expect("read permission is taken off");
    }
}

/// The one item every case is about.
pub const ONE_OPEN: &str =
    "# Punch List — night\n\n## Items\n\n- [ ] **1. Import the statements.** <!-- id: aa11 -->\n";

/// A shift laid out as `case` says, its punch list `list`.
pub fn lay_out(f: &Fixture, case: &Case, list: &str) {
    f.file("state-version", "5\n");
    f.file("rules.json", case.rules);
    f.file("receipt-template.md", "## Outcome\n\n## How I checked it\n");
    f.file("shifts/night/punch-list.md", list);
    for (rel, text) in case.files {
        f.file(&format!("shifts/night/{rel}"), text);
    }
}

/// A list with CRLF ends, trailing spaces, a contract line shaped like an item and a sub-bullet
/// naming item 2, so a tick that touches anything but the one box shows.
const LIST: &str = "# Punch List — night\r\n\r\n## Contract\r\n\r\nAn item reads like this:\r\n- [ ] **2. Open two.** <!-- id: bb22 -->\r\n\r\n## Items\r\n\r\n- [x] **1. Done one.** <!-- id: aa11 -->  \r\n- [ ] **2. Open two.** — why it matters   <!-- id: bb22 -->  \r\n  - Verify: `- [ ] **2. Open two.**` stays as it is \r\n  - [ ] a sub-box\r\n- [ ] P03 - Third\r\n- [-] **4. Stopped.** <!-- id: dd44 -->\r\n";

/// A shift whose receipts are off, so nothing but the punch list decides the tick.
fn site(f: &Fixture) {
    f.file("state-version", "5\n");
    f.file("rules.json", "{\"receipts\": {\"enabled\": false}}\n");
    f.file("shifts/night/punch-list.md", LIST);
}

fn tick(f: &Fixture, args: &[&str]) -> (String, String, i32) {
    tick_in(f, Some("night"), args)
}

/// `ns tick` with the shift the surroundings name, or none.
fn tick_in(f: &Fixture, shift: Option<&str>, args: &[&str]) -> (String, String, i32) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .args(["dispatch", "tick"])
        .args(args)
        .current_dir(&f.project)
        .env("HOME", &f.project)
        .env("XDG_CONFIG_HOME", f.project.join(".config"))
        .env_remove("NIGHTSHIFT_SHIFT")
        .envs(shift.map(|name| ("NIGHTSHIFT_SHIFT", name)))
        .env_remove("NIGHTSHIFT_WORKSPACE")
        .env(
            "NIGHTSHIFT_PLUGIN_ROOT",
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift"),
        )
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR")
        .env_remove("CURSOR_PROJECT_DIR");
    execute(command, None)
}

/// The files the list of the shift `night` is kept in, each with its text to the byte.
fn list(f: &Fixture) -> Vec<(String, String)> {
    let contract = f.project.join(".nightshift/shifts/night/contract.md");
    nightshift_application::shift::punch_file::files(&contract)
        .iter()
        .map(|file| {
            let name = file.file_name().expect("a name").to_string_lossy();
            let text = std::fs::read_to_string(file).expect("it reads");
            (name.into_owned(), text)
        })
        .collect()
}

/// Those files with the box of the item `id` ticked: one byte apart.
fn ticked(mut files: Vec<(String, String)>, id: &str) -> Vec<(String, String)> {
    let (_, item) = files
        .iter_mut()
        .find(|(name, _)| name.ends_with(&format!("-{id}.md")))
        .expect("the item's file");
    *item = item.replacen("- [ ] Done", "- [x] Done", 1);
    files
}

/// What the verb said after the dispatcher's `workspace` line.
fn said(out: &str) -> &str {
    out.split_once('\n').map_or(out, |(first, rest)| {
        assert!(first.starts_with("workspace "), "{out}");
        rest
    })
}

#[test]
fn an_open_item_named_by_its_number_its_id_or_its_label_is_ticked_and_nothing_else_changes() {
    for name in ["2", "bb22", "2. Open two."] {
        let f = Fixture::new("tick-open");
        site(&f);
        let before = list(&f);
        let (out, err, code) = tick(&f, &[name]);
        assert_eq!(code, 0, "ns tick {name}: {out}{err}");
        assert_eq!(said(&out), "ticked 2. Open two.\n", "ns tick {name}");
        let after = ticked(before, "bb22");
        assert_eq!(list(&f), after, "ns tick {name} changes only item 2's box");
    }
}

/// The tick replaces the item's file, as the runtime replaces its records, rather than writing into
/// it: another name for the old file keeps the text it had.
#[test]
fn a_tick_replaces_the_items_file_rather_than_writing_into_it() {
    let f = Fixture::new("tick-replaces");
    site(&f);
    let item = f
        .project
        .join(".nightshift/shifts/night/items/02-open-two-bb22.md");
    let had = std::fs::read_to_string(&item).expect("the item's file");
    let copy = f.project.join("item-copy.md");
    std::fs::hard_link(&item, &copy).expect("the second name is made");
    let before = list(&f);
    let (out, err, code) = tick(&f, &["2"]);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(list(&f), ticked(before, "bb22"), "the list holds the tick");
    let kept = std::fs::read_to_string(&copy).expect("the second name reads");
    assert_eq!(kept, had, "the second name keeps the text it had");
}

#[test]
fn with_several_shifts_the_tick_goes_to_the_one_named_and_asks_when_none_is() {
    let f = Fixture::new("tick-several");
    site(&f);
    f.file("shifts/day/punch-list.md", LIST);
    let before = list(&f);
    let (out, err, code) = tick_in(&f, None, &["2"]);
    assert_eq!(code, 2, "{out}{err}");
    assert!(err.contains("name one with --shift: day night"), "{err}");
    assert_eq!(
        list(&f),
        before,
        "nothing is ticked while no shift is named"
    );
    let (out, err, code) = tick_in(&f, None, &["--shift", "night", "2"]);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(list(&f), ticked(before, "bb22"));
}

#[test]
fn an_item_already_ticked_is_said_to_be_and_left_as_it_is() {
    let f = Fixture::new("tick-already");
    site(&f);
    let before = list(&f);
    let (out, err, code) = tick(&f, &["1"]);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(said(&out), "already done: 1. Done one. is already ticked\n");
    assert_eq!(list(&f), before, "the list is left as it was");
}

#[test]
fn a_stopped_item_is_refused_because_its_hard_budget_closed_it() {
    let f = Fixture::new("tick-stopped");
    site(&f);
    let before = list(&f);
    let (out, err, code) = tick(&f, &["dd44"]);
    assert_eq!(code, 2, "{out}{err}");
    assert_eq!(
        said(&out),
        "refuse stopped 4. Stopped. was closed as stopped at its hard budget\nrepair leave it stopped: a spent hard budget closes an item as stopped, never as ticked\n"
    );
    assert_eq!(list(&f), before, "the list is left as it was");
}

#[test]
fn an_unknown_item_is_refused_with_the_open_items_numbers() {
    let f = Fixture::new("tick-unknown");
    site(&f);
    let before = list(&f);
    let (out, err, code) = tick(&f, &["9"]);
    assert_eq!(code, 2, "{out}{err}");
    assert_eq!(
        said(&out),
        "refuse item no item 9 in .nightshift/shifts/night/items\nrepair name an open item by its number, its id or its whole label: 2, P03\n"
    );
    assert_eq!(list(&f), before, "the list is left as it was");
}

#[test]
fn a_name_two_items_answer_to_is_refused_with_each_ones_id() {
    let f = Fixture::new("tick-two-named");
    let two = "# Punch List — night\n\n## Items\n\n- [x] **3. Import the statements.** <!-- id: cc31 -->\n- [ ] **3. Reconcile the ledger.** <!-- id: cc32 -->\n";
    site(&f);
    f.file("shifts/night/punch-list.md", two);
    let before = list(&f);
    let (out, err, code) = tick(&f, &["3"]);
    assert_eq!(code, 2, "{out}{err}");
    assert_eq!(
        said(&out),
        "refuse item 3 names more than one item in .nightshift/shifts/night/items: cc31, cc32\nrepair name the one you mean by its id or its whole label: cc31, cc32\n"
    );
    assert_eq!(list(&f), before, "the list is left as it was");
}

#[test]
fn a_tick_that_names_no_item_is_a_usage_error() {
    // An empty name, such as an unset variable passed in quotes, names no item either.
    for args in [&[][..], &[""][..]] {
        let f = Fixture::new("tick-usage");
        site(&f);
        let before = list(&f);
        let (out, err, code) = tick(&f, args);
        assert_eq!(code, 1, "{args:?}: {out}{err}");
        assert_eq!(
            err, "tick: name the item by its number, its id or its whole label\n",
            "{args:?}"
        );
        assert_eq!(list(&f), before, "{args:?}: the list is left as it was");
    }
}

/// A receipt that cannot be read never holds the shift, so a record that is there but cannot be
/// read as text is not called missing.
#[test]
fn a_record_that_cannot_be_read_as_text_does_not_stop_the_tick() {
    for u in unreadable() {
        let f = Fixture::new(&format!("tick-{}", u.name));
        lay_out(&f, written(), ONE_OPEN);
        make_unreadable(&f, u);
        let (out, err, code) = tick(&f, &["1"]);
        assert_eq!(code, 0, "{}: {out}{err}", u.name);
        assert_eq!(
            said(&out),
            "ticked 1. Import the statements.\n",
            "{}",
            u.name
        );
    }
}

#[test]
fn an_item_is_ticked_only_once_its_closing_records_are_there() {
    for case in CASES {
        let f = Fixture::new(&format!("tick-{}", case.name));
        lay_out(&f, case, ONE_OPEN);
        let before = list(&f);
        let (out, err, code) = tick(&f, &["1"]);
        if case.owed.is_empty() {
            assert_eq!(code, 0, "{}: {out}{err}", case.name);
            assert_eq!(
                said(&out),
                "ticked 1. Import the statements.\n",
                "{}",
                case.name
            );
            assert_eq!(list(&f), ticked(before, "aa11"), "{}", case.name);
            continue;
        }
        let lines = case
            .owed
            .iter()
            .map(|o| format!("refuse {} {}\nrepair {}\n", o.topic, o.reason, o.repair))
            .collect::<Vec<_>>()
            .concat();
        assert_eq!(code, 2, "{}: {out}{err}", case.name);
        assert_eq!(said(&out), lines, "{}", case.name);
        assert_eq!(list(&f), before, "{} leaves the item open", case.name);
    }
}

#[test]
fn a_damaged_list_is_said_to_be_damaged_and_never_missing() {
    let f = Fixture::new("tick-damaged-list");
    site(&f);
    let at = f
        .project
        .join(".nightshift/shifts/night/items/02-open-two-bb22.md");
    let mut bytes = std::fs::read(&at).expect("the item's file");
    let mark = bytes
        .iter()
        .position(|b| *b == b'V')
        .expect("its Verify line");
    bytes[mark] = 0xe2;
    std::fs::write(&at, &bytes).expect("the damaged file");

    let (out, err, code) = tick(&f, &["2"]);
    assert_eq!(code, 2, "{out}{err}");
    assert!(
        out.contains("items/02-open-two-bb22.md: line 9 holds bytes that are not UTF-8"),
        "{out}"
    );
    assert!(!out.contains("start a shift"), "{out}");

    let mut next = Command::new(env!("CARGO_BIN_EXE_ns"));
    next.args(["punch-list", "--shift", "night", "--project"])
        .arg(&f.project)
        .arg("next");
    let (out, err, code) = execute(next, None);
    assert_eq!((out.as_str(), code), ("", 2), "{err}");
    assert!(
        err.contains("items/02-open-two-bb22.md: line 9 holds bytes that are not UTF-8"),
        "{err}"
    );
    assert_eq!(
        std::fs::read(&at).expect("the list"),
        bytes,
        "left as it was"
    );
}
