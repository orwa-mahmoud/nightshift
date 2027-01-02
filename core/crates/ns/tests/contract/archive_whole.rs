//! A shift filed whole: its open work is carried to the project once each, its folder moves into
//! the archive with everything in it, and a filing cut short anywhere is finished by trying again,
//! with nothing lost, doubled or overwritten.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use nightshift_application::planning::drafts;
use nightshift_application::project::site::Site;
use nightshift_domain::draft::State;
use nightshift_domain::outage::Outage;

use crate::support::{execute, plugin_root, symlink, tree, without_worker_marks, Fixture};

pub(crate) const INCOMPLETE: i32 = 4;

pub(crate) const LIST: &str = "# Punch List — night

## Shift contract

Work it.

## Items

- [x] **1. One.** <!-- id: aa11 -->
- [ ] **2. Paint.** <!-- id: bb22 -->
  - After item 1.
  - Priority: high
  - See [the sketch](receipts/02-paint-bb22/sketch.txt) and [the rules](../../rules.json).
  - Verify: it dries.
- [-] **3. Paint.** <!-- id: cc33 -->
  - After items 1 and 2.
";

/// The note of a filing of the whole shift that has begun.
const JOURNAL: &str = "run=night\nshift=abcdef0123456789\ndest=archive/night\ndate=2026-12-12\ncarry=true\nwhole=true\nstarted=x\n";

const SNAGS: &str = "# Snag Log\n\n---\n\n- a drip · on item 2\n- fixed one · fixed in abc123\n- a drip · on item 2\n- a crack · in the wall, item 2\n";

/// A shift that has ended with work of every kind open and closed, beside a project that already
/// holds records of its own.
pub(crate) fn night(name: &str) -> Fixture {
    let f = Fixture::new(name);
    f.file("state-version", "5\n");
    f.file("rules.json", "{}\n");
    f.file("shifts/night/punch-list.md", LIST);
    f.file("shifts/night/.plan-id", "id=0011223344556677\n");
    f.file(
        "shifts/night/receipts/01-one-aa11.md",
        "# 1. One\n\nDone.\n",
    );
    f.file(
        "shifts/night/receipts/02-paint-bb22.md",
        "# 2. Paint\n\nHalf done. See [how](../inbox/decisions/colour-ab12.md).\n",
    );
    f.file("shifts/night/receipts/02-paint-bb22/sketch.txt", "sketch\n");
    f.file("shifts/night/receipts/02-paint-bb22/.raw", "raw\n");
    f.file("shifts/night/inbox/snag-log.md", SNAGS);
    f.file(
        "shifts/night/inbox/decisions/colour-ab12.md",
        "---\nkind: decision\nrun: night\nitem: Item 2 — Paint\nstatus: open\ncreated: 2026-12-11 01:00\n---\n# Which colour?\n\nSee [the list](../../contract.md).\n",
    );
    f.file(
        "shifts/night/inbox/decisions/brush-cd34.md",
        "---\nkind: decision\nrun: night\nstatus: approved\ncreated: 2026-12-11 01:00\nanswered: 2026-12-11 02:00\n---\n# Which brush?\n\nThe wide one.\n",
    );
    f.file(
        "shifts/night/runtime/shift-log.md",
        "# Shift Log\n- 01:00 shift started\n",
    );
    f.file(
        "shifts/night/runtime/.ended",
        "shiftId=abcdef0123456789\nshiftName=night\n",
    );
    f.file("shifts/night/runtime/.shift-pulse", "1\n");
    f.file("shifts/night/runtime/.mine", "kept\n");
    f.file("shifts/night/notes.txt", "my notes\n");
    f.file("shifts/night/.private/key.txt", "secret\n");
    f.file("shifts/night/report.tmp.1", "not a leftover\n");
    f.file("shifts/night/page.md", "[gone](nowhere.md)\n");
    f.file(
        "staging/drafts/other-dd44.md",
        "---\nkind: draft\nstatus: open\ncreated: 2026-12-01 01:00:00\n---\n# Paint\n\nUnrelated.\n",
    );
    f.file(
        "inbox/snag-log.md",
        "# Snag Log\n\n---\n\n- a drip · on item 2\n",
    );
    f
}

pub(crate) fn ns(f: &Fixture, args: &[&str]) -> (String, i32) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .arg(args[0])
        .arg("--project")
        .arg(&f.project)
        .args(&args[1..])
        .current_dir(&f.project)
        .env("HOME", f.project.join(".home"))
        .env("XDG_CONFIG_HOME", f.project.join(".home/.config"))
        .env("NIGHTSHIFT_PLUGIN_ROOT", plugin_root())
        .env_remove("NIGHTSHIFT_SHIFT")
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR");
    without_worker_marks(&mut command);
    let (out, err, code) = execute(command, None);
    (format!("{out}{err}"), code)
}

pub(crate) fn archive(f: &Fixture) -> (String, i32) {
    ns(
        f,
        &["archive-receipts", "--shift", "night", "--carry-forward"],
    )
}

pub(crate) fn repair(f: &Fixture) -> (String, i32) {
    ns(f, &["repair", "archive", "--shift", "night"])
}

pub(crate) fn state(f: &Fixture) -> PathBuf {
    f.project.join(".nightshift")
}

pub(crate) fn read(f: &Fixture, rel: &str) -> String {
    let path = state(f).join(rel);
    crate::support::read_record(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

pub(crate) fn there(f: &Fixture, rel: &str) -> bool {
    fs::symlink_metadata(state(f).join(rel)).is_ok()
}

pub(crate) fn all(f: &Fixture) -> Vec<(String, String)> {
    // Any command that reads the rules keeps a copy of them in a live shift's runtime folder.
    let mut all = tree(&state(f), &f.project);
    all.retain(|(path, _)| !path.ends_with("last-rules.json"));
    all
}

/// Every relative link of the page at `rel` opens, but for those that name `broken`.
pub(crate) fn links_open(f: &Fixture, rel: &str, broken: &[&str]) {
    let page = state(f).join(rel);
    let text = read(f, rel);
    for link in nightshift_domain::archive::relative_links(&text) {
        let to = page.parent().expect("a folder").join(link);
        assert!(
            broken.contains(&link) || to.exists(),
            "{rel} links {link}, which does not open:\n{text}"
        );
    }
}

/// The one snag of the inbox `inbox` whose file starts with `name`.
pub(crate) fn snag(f: &Fixture, inbox: &str, name: &str) -> String {
    let found = snags(f, inbox, name);
    assert_eq!(found.len(), 1, "{inbox}/{name}: {found:?}");
    found[0].1.clone()
}

/// The snags of the inbox `inbox` whose files start with `name`: each file's path and its text.
pub(crate) fn snags(f: &Fixture, inbox: &str, name: &str) -> Vec<(PathBuf, String)> {
    let Ok(files) = fs::read_dir(state(f).join(inbox).join("snags")) else {
        return Vec::new();
    };
    files
        .map(|entry| entry.expect("an entry").path())
        .filter(|file| {
            let file = file.file_name().expect("a name").to_string_lossy();
            file.starts_with(name)
        })
        .map(|file| {
            let text = fs::read_to_string(&file).expect("the snag reads");
            (file, text)
        })
        .collect()
}

/// What a finished filing of [`night`] leaves, however many tries it took.
pub(crate) fn filed_once(f: &Fixture) {
    filed_once_as(f, "night");
}

/// As [`filed_once`], with the archive folder called `group`.
fn filed_once_as(f: &Fixture, group: &str) {
    assert!(!there(f, "shifts/night"), "no live folder is left");
    assert!(!there(f, "runtime/filing-night.journal"));

    drafts_carried(f);
    inbox_carried(f);
    folder_filed(f, group);
}

/// Each open item is one draft, with what it needs and where it came from.
fn drafts_carried(f: &Fixture) {
    let site = Site::open(&f.project, None).expect("the site opens");
    let open = drafts::open(&site);
    assert_eq!(open.len(), 3, "{open:?}");
    let carried: Vec<_> = open.iter().filter(|k| !k.draft.source.is_empty()).collect();
    assert_eq!(carried.len(), 2);
    let second = carried
        .iter()
        .find(|k| k.draft.from.contains("item 2"))
        .expect("item 2");
    let third = carried
        .iter()
        .find(|k| k.draft.from.contains("item 3"))
        .expect("item 3");
    assert_eq!(
        (&*second.draft.title, &*second.draft.priority),
        ("Paint", "high")
    );
    for said in [
        "Verify: it dries.",
        "1. One (done when filed)",
        "open when filed",
        "02-paint-bb22.md",
    ] {
        assert!(
            second.draft.body.contains(said),
            "{said}: {}",
            second.draft.body
        );
    }
    let body: Vec<&str> = second.draft.body.lines().collect();
    assert_eq!(
        nightshift_domain::item_order::in_body(&body),
        Vec::<u64>::new(),
        "the numbers of the shift's list order nothing in another one"
    );
    assert!(third.draft.body.contains("stopped at its budget"));
    assert_eq!(third.draft.after, std::slice::from_ref(&second.draft.id));
    let table = read(f, "staging/drafting-table.md");
    for kept in &open {
        let name = kept
            .file
            .file_name()
            .expect("a name")
            .to_string_lossy()
            .into_owned();
        let row = format!("| [Paint](drafts/{name})");
        assert_eq!(table.matches(&format!("\n{row}")).count(), 1, "{table}");
        links_open(f, &format!("staging/drafts/{name}"), &[]);
    }
    assert!(read(f, "staging/drafts/other-dd44.md").contains("Unrelated."));
}

/// The open decision and both open snags wait in the project's inbox; what was closed does not.
fn inbox_carried(f: &Fixture) {
    let decision = read(f, "inbox/decisions/colour-ab12.md");
    assert!(decision.contains("status: open") && decision.contains("Which colour?"));
    links_open(f, "inbox/decisions/colour-ab12.md", &[]);
    assert!(!there(f, "inbox/decisions/brush-cd34.md"));
    let index = read(f, "decisions.md");
    assert_eq!(index.matches("Which colour?").count(), 1, "{index}");

    // The snag reported twice is one, and the project had it: it is not reported again.
    let log = read(f, "inbox/snag-log.md");
    assert_eq!(log.matches("| [a drip](snags/").count(), 1, "{log}");
    assert_eq!(log.matches("| [a crack](snags/").count(), 1, "{log}");
    assert!(!log.contains("fixed one"));
    let crack = snag(f, "inbox", "a-crack-");
    for said in ["status: open\n", "from: [night, item 2](", "in the wall"] {
        assert!(crack.contains(said), "{said}: {crack}");
    }
    links_open(f, "inbox/snag-log.md", &[]);
}

/// The filed records say where each open one went and how it stood, and everything else of the
/// shift is there as it was.
fn folder_filed(f: &Fixture, group: &str) {
    let list = read(f, &format!("archive/{group}/punch-list.md"));
    assert!(list.contains("- [ ] **2. Paint.**") && list.contains("- [-] **3. Paint.**"));
    assert_eq!(
        list.matches("Carried forward: [Paint](").count(),
        2,
        "{list}"
    );
    let filed = format!("archive/{group}/inbox");
    for name in ["a-drip-", "a-crack-"] {
        let left = snag(f, &filed, name);
        assert!(left.starts_with("Carried forward: [a "), "{left}");
    }
    assert!(snag(f, &filed, "fixed-one-").contains("fixed in abc123"));
    let log = read(f, &format!("{filed}/snag-log.md"));
    assert_eq!(log.matches("| carried forward |").count(), 2, "{log}");
    links_open(f, &format!("{filed}/snag-log.md"), &[]);
    for page in [
        "contract.md",
        "items/02-paint-bb22.md",
        "inbox/snag-log.md",
        "inbox/decisions/colour-ab12.md",
        "inbox/parking-lot.md",
        "receipts/02-paint-bb22.md",
        "receipts/README.md",
        "README.md",
    ] {
        links_open(
            f,
            &format!("archive/{group}/{page}"),
            if page == "README.md" {
                &["../../contract.md"]
            } else {
                &[]
            },
        );
    }

    // Everything else is there as it was; only the runtime's own markers are gone.
    for (rel, text) in [
        ("notes.txt", "my notes\n"),
        (".private/key.txt", "secret\n"),
        ("report.tmp.1", "not a leftover\n"),
        ("page.md", "[gone](nowhere.md)\n"),
        ("receipts/02-paint-bb22/.raw", "raw\n"),
        ("runtime/.mine", "kept\n"),
        (
            "runtime/shift-log.md",
            "# Shift Log\n- 01:00 shift started\n",
        ),
        (".plan-id", "id=0011223344556677\n"),
    ] {
        assert_eq!(read(f, &format!("archive/{group}/{rel}")), text, "{rel}");
    }
    let claim = read(f, &format!("archive/{group}/.shift-id"));
    let today = nightshift_application::system::clock::today();
    assert_eq!(claim, format!("abcdef0123456789\narchived={today}\n"));
    assert!(there(
        f,
        &format!("archive/{group}/inbox/decisions/brush-cd34.md")
    ));
    assert!(!there(f, &format!("archive/{group}/runtime/.shift-pulse")));
}

#[test]
fn a_shift_is_filed_whole_and_each_open_record_is_carried_once() {
    let f = night("whole");
    symlink(
        Path::new("/nowhere/at/all"),
        &state(&f).join("shifts/night/dangling"),
    );
    let (out, code) = archive(&f);
    assert_eq!(code, 0, "{out}");
    filed_once(&f);
    assert_eq!(
        fs::read_link(state(&f).join("archive/night/dangling")).expect("the link moved"),
        Path::new("/nowhere/at/all")
    );
    // Asking again finds nothing to do and makes no live folder.
    let before = all(&f);
    let (out, code) = repair(&f);
    assert_eq!(code, 0, "{out}");
    assert_eq!(all(&f), before);
}

/// Archives a shift with every item done that nobody ended, as what the first try says to run.
fn files_as_told(name: &str, armed: bool) {
    let f = Fixture::new(name);
    f.file("state-version", "5\n");
    f.file("rules.json", "{}\n");
    f.file(
        "shifts/night/punch-list.md",
        "# Punch List — night\n\n## Items\n\n- [x] **1. One.** <!-- id: aa11 -->\n",
    );
    if armed {
        f.file("shifts/night/runtime/.shift-armed", "");
    }
    f.file(
        "shifts/night/runtime/shift-policy.json",
        r#"{"schemaVersion":1,"shiftId":"abcdef0123456789","createdAt":"2026-12-12T08:00:00Z","source":"start-defaults","verificationLevel":"none","toolingPolicy":"auto-add"}"#,
    );
    // Copied while the shift still worked, the drawing of its time has gone on since.
    f.file(
        "shifts/night/receipts/01-one-aa11.md",
        "# 1. One.\n\n<!-- usage -->\n<!-- session-data\na11ce001e9701101 1794967200 1794970800 3600 1000 400 ticked cw=200 cr=3000 rea=50 paused=0 host=claude/claude-sonnet run=night checkpoint=a11ce001e9701101:1\n-->\n<!-- /usage -->\n",
    );
    f.file("archive/night/.shift-id", "abcdef0123456789\n");
    f.file("archive/night/receipts/timeline.svg", "<svg>one</svg>\n");
    f.file("shifts/night/receipts/timeline.svg", "<svg>two</svg>\n");
    let (out, code) = ns(&f, &["archive-receipts", "--shift", "night"]);
    assert_eq!(code, 0, "{out}");
    let (_, commands) = out.split_once("Run ns ").expect("it names the commands");
    for command in commands.trim().split(", then ns ") {
        let words: Vec<&str> = command.split_whitespace().collect();
        if words[0] == "archive-receipts" {
            f.file("shifts/night/receipts/timeline.svg", "<svg>three</svg>\n");
        }
        let (out, code) = ns(&f, &words);
        assert_eq!(code, 0, "ns {command}: {out}");
    }
    assert!(there(&f, "archive/night/contract.md") && !there(&f, "shifts/night"));
}

#[test]
fn a_finished_shift_that_never_clocked_out_says_what_files_it() {
    files_as_told("whole-armed-done", true);
    files_as_told("whole-unarmed-done", false);
}

#[test]
fn an_item_closed_while_filing_makes_no_draft_and_says_so_in_the_filed_list() {
    let f = night("archive-close");
    let close = |item: &str| {
        let args = ["archive-receipts", "--shift", "night", "--carry-forward"];
        ns(&f, &[&args[..], &["--close", item]].concat())
    };
    let before = all(&f);
    let (said, code) = close("zz99=not-needed");
    assert_ne!(code, 0, "{said}");
    assert!(said.contains("zz99"), "{said}");
    assert_eq!(all(&f), before, "an item nobody has closes nothing");

    let (said, code) = close("bb22=not-needed");
    assert_eq!(code, 0, "{said}");
    let list = read(&f, "archive/night/punch-list.md");
    let (_, second) = list.split_once("<!-- id: bb22 -->").expect("item 2");
    let (second, third) = second.split_once("<!-- id: cc33 -->").expect("item 3");
    assert!(second.contains("- Closed as not needed on "), "{list}");
    assert!(!second.contains("Carried forward"), "{list}");
    assert!(third.contains("Carried forward"), "{list}");
    let drafts = fs::read_dir(state(&f).join("staging/drafts")).expect("drafts");
    assert_eq!(drafts.count(), 2, "the older draft and item 3's");
    let page = read(&f, "archive/night/README.md");
    let closed = page
        .lines()
        .find(|line| line.contains("bb22") || line.contains("2. Paint"))
        .unwrap_or_else(|| panic!("item 2 is on the page:\n{page}"));
    assert!(closed.contains("not needed"), "{page}");
    assert!(!closed.contains("| open |"), "{page}");
    let moved = page
        .lines()
        .find(|line| line.contains("cc33") || line.contains("3. Paint"))
        .unwrap_or_else(|| panic!("item 3 is on the page:\n{page}"));
    assert!(moved.contains("moved to drafts"), "{page}");
    let index = read(&f, "archive/night/receipts/README.md");
    let row = index
        .lines()
        .find(|line| line.contains("02-paint-bb22.md"))
        .unwrap_or_else(|| panic!("item 2 is in the index:\n{index}"));
    assert!(row.contains("| not needed |"), "{index}");
    let history = read(&f, "archive/history-index.md");
    assert!(history.contains("open items: cc33\n"), "{history}");
}

#[test]
fn a_layout_4_filing_shows_an_item_closed_as_already_done_on_its_home_page() {
    let f = night("archive-close-one-already");
    f.file("state-version", "4\n");
    // That layout keeps the whole list in one file.
    f.file("shifts/night/punch-list.md", LIST);
    let (said, code) = ns(
        &f,
        &[
            "archive-receipts",
            "--shift",
            "night",
            "--carry-forward",
            "--close",
            "bb22=already-done",
        ],
    );
    assert_eq!(code, 0, "{said}");
    let page = read(&f, "archive/night/README.md");
    let closed = page
        .lines()
        .find(|line| line.contains("bb22") || line.contains("2. Paint"))
        .unwrap_or_else(|| panic!("item 2 is on the page:\n{page}"));
    assert!(closed.contains("already done"), "{page}");
    assert!(!closed.contains("| open |"), "{page}");
}

#[test]
fn a_finished_shift_carries_its_open_decisions_and_snags_unasked() {
    let f = night("whole-done");
    f.file(
        "shifts/night/punch-list.md",
        &LIST.replace("- [ ]", "- [x]").replace("- [-]", "- [x]"),
    );
    let (out, code) = ns(&f, &["archive-receipts", "--shift", "night"]);
    assert_eq!(code, 0, "{out}");
    assert!(there(&f, "inbox/decisions/colour-ab12.md"));
    let log = read(&f, "inbox/snag-log.md");
    assert!(log.contains("| [a drip](") && log.contains("| [a crack]("));
    assert!(!there(&f, "shifts/night"));
}

/// Open work written in another script is carried apart, once, and a filing that holds much raw data
/// says how much.
#[test]
fn open_work_in_another_script_is_carried_and_much_raw_data_is_named() {
    let f = night("whole-script");
    f.file(
        "shifts/night/punch-list.md",
        &LIST.replace("- [ ]", "- [x]").replace("- [-]", "- [x]"),
    );
    f.file(
        "shifts/night/inbox/parking-lot.md",
        "# Parking lot\n\n- هل نحتفظ بالسجلات القديمة؟\n- هل نحذف الصور؟\n",
    );
    f.file(
        "shifts/night/inbox/snag-log.md",
        "# Snag log\n\n- صورة مفقودة في الصفحة\n",
    );
    f.file(
        "shifts/night/agents/builder-ab12/runtime/worker-output.log",
        &"o".repeat(1_200_000),
    );
    let (out, code) = ns(&f, &["archive-receipts", "--shift", "night"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("1.2 MB of it is raw data"), "{out}");
    ns(&f, &["archive-receipts", "--shift", "night"]);
    let decisions: Vec<String> = fs::read_dir(state(&f).join("inbox/decisions"))
        .expect("the decisions were carried")
        .map(|e| crate::support::read_record(e.expect("an entry").path()).expect("it reads"))
        .collect();
    for question in ["هل نحتفظ بالسجلات القديمة؟", "هل نحذف الصور؟"]
    {
        let holding = decisions.iter().filter(|d| d.contains(question)).count();
        assert_eq!(holding, 1, "{question}: {decisions:#?}");
    }
    let snags = read(&f, "inbox/snag-log.md");
    assert_eq!(snags.matches("صورة مفقودة").count(), 1, "{snags}");
}

/// Stands in the way of one destination, then lets it go.
struct Blocked(PathBuf);

impl Blocked {
    /// A folder where a file goes, or a file where a folder goes; what was there is set aside.
    fn at(f: &Fixture, rel: &str, as_folder: bool) -> Self {
        let path = state(f).join(rel);
        if path.exists() {
            fs::rename(&path, path.with_extension("aside")).expect("set aside");
        } else if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).expect("its folder");
        }
        if as_folder {
            fs::create_dir(&path).expect("a folder in the way");
        } else {
            crate::support::write_record(&path, "in the way").expect("a file in the way");
        }
        Self(path)
    }

    fn clear(self) {
        if self.0.is_dir() {
            fs::remove_dir_all(&self.0).expect("the way is clear");
        } else {
            fs::remove_file(&self.0).expect("the way is clear");
        }
        let aside = self.0.with_extension("aside");
        if aside.exists() {
            fs::rename(aside, &self.0).expect("put back");
        }
    }
}

#[test]
fn a_transfer_that_fails_is_named_stays_live_and_is_finished_by_the_next_try() {
    for (name, rel, as_folder, named, live) in [
        (
            "whole-no-drafts",
            "staging/drafts",
            false,
            "item 2. Paint",
            "shifts/night/punch-list.md",
        ),
        (
            "whole-no-inbox",
            "inbox/decisions",
            false,
            "decision colour-ab12.md",
            "shifts/night/inbox/decisions/colour-ab12.md",
        ),
        (
            "whole-no-log",
            "inbox/snags",
            false,
            "snag a-crack-",
            "shifts/night/inbox/snag-log.md",
        ),
    ] {
        let f = night(name);
        assert_eq!(ns(&f, &["pages"]).1, 0);
        let original = read(&f, live);
        let way = Blocked::at(&f, rel, as_folder);
        for tries in 0..2 {
            let (out, code) = if tries == 0 { archive(&f) } else { repair(&f) };
            assert_eq!(code, INCOMPLETE, "{name}: {out}");
            assert!(out.contains(named), "{name} names {named}: {out}");
            assert_eq!(read(&f, live), original, "{name}: it stays live as it was");
            assert!(there(&f, "shifts/night/notes.txt"), "the folder waits");
        }
        way.clear();
        let (out, code) = repair(&f);
        assert_eq!(code, 0, "{name}: {out}");
        filed_once(&f);
    }
}

#[cfg(windows)]
#[test]
fn a_shift_with_a_file_open_elsewhere_stays_whole_until_it_is_closed() {
    let f = night("whole-held");
    let log = f.project.join(".nightshift/shifts/night/inbox/snag-log.md");
    let open = fs::File::open(&log).expect("the log opens");
    let (out, code) = archive(&f);
    assert_eq!(code, 5, "{out}");
    assert!(out.contains("held-by"), "{out}");
    assert_eq!(read(&f, "shifts/night/inbox/snag-log.md"), SNAGS);
    assert!(!there(&f, "archive/night"), "nothing moved");
    assert!(
        !there(&f, "runtime/filing-night.journal"),
        "no filing is left to finish"
    );
    drop(open);
    let (out, code) = archive(&f);
    assert_eq!(code, 0, "{out}");
    filed_once(&f);
}

#[test]
fn a_filing_cut_between_a_copy_and_its_reference_makes_no_second_copy() {
    let f = night("whole-between");
    assert_eq!(ns(&f, &["pages"]).1, 0);
    let (crack, _) = snags(&f, "shifts/night/inbox", "a-crack-").remove(0);
    let crack = crack.file_name().expect("a name").to_string_lossy();
    let crack = format!("inbox/snags/{crack}");
    let records = [
        "punch-list.md",
        crack.as_str(),
        "inbox/decisions/colour-ab12.md",
    ];
    let before = records.map(|r| read(&f, &format!("shifts/night/{r}")));
    // The folder's place is another shift's, so every transfer is done and the folder stays.
    let claim = "archive/night/.shift-id";
    f.file(claim, "fedcba9876543210\n");
    f.file("runtime/filing-night.journal", JOURNAL);
    for _ in 0..2 {
        // As if each copy had been written and the process had ended before its reference was.
        for (rel, text) in records.iter().zip(&before) {
            f.file(&format!("shifts/night/{rel}"), text);
        }
        let (out, code) = archive(&f);
        assert_eq!(code, INCOMPLETE, "{out}");
        assert!(
            out.contains("it belongs to the shift fedcba9876543210"),
            "{out}"
        );
    }
    f.file(claim, "abcdef0123456789\n");
    let (out, code) = repair(&f);
    assert_eq!(code, 0, "{out}");
    filed_once(&f);
}

#[test]
#[cfg(unix)]
fn a_move_that_is_denied_leaves_the_folder_live_and_one_cut_after_it_is_settled() {
    use std::os::unix::fs::PermissionsExt as _;
    let f = night("whole-move");
    f.file("archive/night/.shift-id", "abcdef0123456789\n");
    let root = state(&f).join("archive");
    let mode = |m: u32| {
        fs::set_permissions(&root, fs::Permissions::from_mode(m)).expect("the mode is set");
    };
    mode(0o555);
    let denied = crate::support::write_record(root.join("probe"), "x").is_err();
    let (out, code) = archive(&f);
    mode(0o755);
    if denied {
        assert_eq!(code, INCOMPLETE, "{out}");
        assert!(out.contains("it could not move to"), "{out}");
        assert!(there(&f, "shifts/night/notes.txt"));
        assert_eq!(read(&f, "archive/night/.shift-id"), "abcdef0123456789\n");
        let (out, code) = repair(&f);
        assert_eq!(code, 0, "{out}");
    }
    filed_once(&f);

    // Cut short right after the move: the journal is still there, and what follows is not done.
    let whole = all(&f);
    f.file("runtime/filing-night.journal", JOURNAL);
    fs::remove_file(state(&f).join("decisions.md")).expect("the index was not written yet");
    for _ in 0..2 {
        let (out, code) = repair(&f);
        assert_eq!(code, 0, "{out}");
        assert_eq!(all(&f), whole);
    }
}

#[test]
fn what_the_archive_already_has_of_a_shift_is_completed_and_a_different_file_is_kept_on_both_sides()
{
    let f = night("whole-parts");
    // An earlier archive filed what was closed and left the rest live.
    f.file("archive/night/.shift-id", "abcdef0123456789\n");
    f.file(
        "archive/night/receipts/01-one-aa11.md",
        "# 1. One\n\nDone.\n",
    );
    f.file("archive/night/notes.txt", "other notes\n");
    f.file("archive/night/report.tmp.1", "not a leftover\n");

    let (out, code) = archive(&f);
    assert_eq!(code, INCOMPLETE, "{out}");
    assert!(
        out.contains("shifts/night/notes.txt: a different file is already filed at"),
        "{out}"
    );
    assert_eq!(read(&f, "shifts/night/notes.txt"), "my notes\n");
    assert_eq!(read(&f, "archive/night/notes.txt"), "other notes\n");
    let left = all(&f);
    let (out, code) = ns(&f, &["repair", "archive", "--shift", "night", "--check"]);
    assert_eq!(code, INCOMPLETE, "{out}");
    assert!(
        out.contains("notes.txt differs between the two sides"),
        "{out}"
    );
    assert_eq!(all(&f), left, "looking changes nothing");
    let (_, code) = repair(&f);
    assert_eq!(code, INCOMPLETE);
    assert_eq!(all(&f), left, "trying again changes nothing either");

    // The owner keeps the live one.
    fs::rename(
        state(&f).join("shifts/night/notes.txt"),
        state(&f).join("archive/night/notes.txt"),
    )
    .expect("the right one is filed");
    let (out, code) = repair(&f);
    assert_eq!(code, 0, "{out}");
    filed_once(&f);
}

#[test]
fn a_decision_changed_on_both_sides_of_a_cut_is_not_overwritten_or_doubled() {
    let f = night("whole-edited");
    let live = "shifts/night/inbox/decisions/colour-ab12.md";
    let original = read(&f, live);
    let way = Blocked::at(&f, "inbox/snags", false);
    assert_eq!(archive(&f).1, INCOMPLETE);
    let edited = original.replace("Which colour?", "Which colour now?");
    f.file(live, &edited);
    way.clear();
    let (out, code) = repair(&f);
    assert_eq!(code, INCOMPLETE, "{out}");
    assert!(out.contains("it changed after it was copied to"), "{out}");
    assert_eq!(read(&f, live), edited);
    assert!(read(&f, "inbox/decisions/colour-ab12.md").contains("Which colour?"));
    assert!(there(&f, "shifts/night/notes.txt"));
}

#[test]
fn another_decision_under_the_same_name_is_left_alone() {
    let f = night("whole-name");
    let other = "---\nkind: decision\nrun: day\nstatus: open\ncreated: 2026-12-01 01:00\n---\n# Another question\n\nOther.\n";
    f.file("inbox/decisions/colour-ab12.md", other);
    let (out, code) = archive(&f);
    assert_eq!(code, 0, "{out}");
    let dir = state(&f).join("inbox/decisions");
    let texts: Vec<String> = fs::read_dir(dir)
        .expect("the inbox")
        .filter_map(Result::ok)
        .map(|e| crate::support::read_record(e.path()).expect("a decision"))
        .collect();
    assert_eq!(texts.len(), 2);
    assert!(texts
        .iter()
        .any(|t| t.contains("# Another question") && t.contains("run: day")));
    assert!(texts.iter().any(|t| t.contains("# Which colour?")));
    links_open(&f, "archive/night/inbox/decisions/colour-ab12.md", &[]);
}

#[test]
fn nothing_is_filed_through_a_link_or_while_something_works_in_the_folder() {
    let f = night("whole-link");
    let outside = f.project.join("outside");
    fs::create_dir_all(&outside).expect("a folder outside");
    symlink(&outside, &state(&f).join("inbox/decisions"));
    let (out, code) = archive(&f);
    assert_eq!(code, INCOMPLETE, "{out}");
    assert!(
        out.contains("is a link, and nothing is filed through one"),
        "{out}"
    );
    assert_eq!(fs::read_dir(&outside).expect("it reads").count(), 0);

    let f = night("whole-busy");
    let mut worker = crate::support::sleeper();
    f.file(
        "shifts/night/runtime/.shift-lease",
        &format!("s1\nclaude\n1\nn1\n{}\n\n", worker.id()),
    );
    let before = read(&f, "shifts/night/punch-list.md");
    let (out, code) = archive(&f);
    worker.kill().expect("the worker ends");
    worker.wait().expect("the worker ended");
    assert_eq!(code, INCOMPLETE, "{out}");
    assert!(out.contains("still runs for"), "{out}");
    // A shift stopped in the conversation that asks is not let go before the turn is over.
    assert!(out.contains("until its turn ends"), "{out}");
    assert_eq!(read(&f, "shifts/night/punch-list.md"), before);
    // Nothing was begun, so there is nothing to repair: the same command files it now.
    assert!(
        out.contains("then run: ns archive-receipts --shift night --carry-forward"),
        "{out}"
    );
    let (out, code) = archive(&f);
    assert_eq!(code, 0, "{out}");
    filed_once(&f);
}

pub(crate) fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git runs");
    assert!(out.status.success(), "git {args:?}");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// A name Git's ignore rules read as a pattern. Windows allows no `*` in one.
const ODD: &str = if cfg!(windows) {
    "odd [name].txt"
} else {
    "odd [name]*.txt"
};

#[test]
fn a_record_git_ignores_live_is_still_ignored_in_the_archive() {
    let f = night("whole-private");
    git(&f.project, &["init", "-q", "-b", "main"]);
    still_ignored(&f, &f.project, ".nightshift/");

    // The same in a repository of the records' own that a team shares.
    let f = night("whole-private-apart");
    let own = state(&f);
    git(&own, &["init", "-q", "-b", "main"]);
    git(&own, &["remote", "add", "origin", "elsewhere.git"]);
    still_ignored(&f, &own, "");
}

/// Requires a shift filed into the archive to show Git no record it hid while the shift was live;
/// `repository` holds the records and names each with `prefix`.
fn still_ignored(f: &Fixture, repository: &Path, prefix: &str) {
    let ignore = plugin_root().join("skills/nightshift/references/templates/gitignore.txt");
    f.file(
        ".gitignore",
        &crate::support::read_record(ignore).expect("the shipped rules"),
    );
    f.file(&format!("shifts/night/{ODD}"), "private\n");
    // Every snag has its file before Git looks.
    assert_eq!(ns(f, &["pages"]).1, 0);
    git(repository, &["add", "-A"]);
    let seen = |folder: &str| -> Vec<String> {
        let dir = &format!("{prefix}{folder}");
        let all = git(
            repository,
            &[
                "ls-files",
                "-z",
                "--others",
                "--cached",
                "--exclude-standard",
                "--",
                dir,
            ],
        );
        all.split('\0')
            .filter_map(|p| p.strip_prefix(dir.as_str()))
            .filter(|p| !p.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let shared = seen("shifts/night/");
    assert!(shared.iter().any(|p| p == "contract.md"), "{shared:?}");
    let (out, code) = archive(f);
    assert_eq!(code, 0, "{out}");
    // A project that shares its records ends the folder's name with the shift's own tag.
    filed_once_as(f, "night-abcdef");
    assert_eq!(read(f, &format!("archive/night-abcdef/{ODD}")), "private\n");
    for path in seen("archive/night-abcdef/") {
        // The shift's page and its index are written while it is filed.
        let made = matches!(
            path.as_str(),
            "README.md" | "receipts/README.md" | ".shift-id" | "inbox/parking-lot.md"
        );
        assert!(made || shared.contains(&path), "Git now sees {path}");
    }
}

#[test]
fn the_policy_filed_when_the_shift_ended_is_one_folder_with_the_rest() {
    let f = night("whole-policy");
    let filed = "archive/night/runtime/shift-policy.json";
    f.file("archive/night/.shift-id", "abcdef0123456789\n");
    f.file(
        filed,
        "{\"schemaVersion\":1,\"shiftId\":\"abcdef0123456789\",\"createdAt\":\"2026-12-11T00:00:00Z\",\"source\":\"start-defaults\",\"deadlineEpoch\":null,\"verificationLevel\":\"final\",\"toolingPolicy\":\"existing-tools\"}\n",
    );
    let policy = read(&f, filed);
    let (out, code) = archive(&f);
    assert_eq!(code, 0, "{out}");
    filed_once(&f);
    assert_eq!(read(&f, filed), policy);
    assert!(!there(&f, "archive/night/shifts"));
}

#[test]
fn what_an_older_archived_shift_left_behind_gives_it_no_archiving_day() {
    let f = night("whole-older-leftover");
    let (out, code) = archive(&f);
    assert_eq!(code, 0, "{out}");
    let claim = "archive/night/.shift-id";
    for known in [
        "abcdef0123456789\n",
        "abcdef0123456789\narchived=2026-12-01\n",
    ] {
        f.file(claim, known);
        f.file("shifts/night/.shift-id", "abcdef0123456789\n");
        f.file("shifts/night/late.txt", "late\n");
        let (out, code) = repair(&f);
        assert_eq!(code, 0, "{out}");
        assert!(!there(&f, "shifts/night"), "{out}");
        assert_eq!(read(&f, claim), known);
        fs::remove_file(state(&f).join("archive/night/late.txt")).expect("filed with the shift");
    }
}

#[test]
fn links_follow_a_shift_filed_deeper_than_it_was_live() {
    let f = night("whole-deep");
    f.file("rules.json", "{\"archive\": {\"root\": \"filed/old\"}}\n");
    f.file(
        "staging/drafts/reader-ee55.md",
        "---\nkind: draft\nstatus: open\ncreated: 2026-12-01 01:00:00\n---\n# Read\n\nSee [it](../../shifts/night/receipts/01-one-aa11.md).\n",
    );
    let (out, code) = archive(&f);
    assert_eq!(code, 0, "{out}");
    for page in [
        "filed/old/night/contract.md",
        "filed/old/night/items/02-paint-bb22.md",
        "filed/old/night/inbox/snag-log.md",
        "filed/old/night/inbox/decisions/colour-ab12.md",
        "filed/old/night/receipts/02-paint-bb22.md",
        "inbox/decisions/colour-ab12.md",
        "inbox/snag-log.md",
        "staging/drafts/reader-ee55.md",
    ] {
        links_open(&f, page, &[]);
    }
}

#[test]
fn a_leftover_folder_is_settled_by_what_it_records_and_only_when_it_is_named() {
    let f = night("whole-leftover");
    let (out, code) = archive(&f);
    assert_eq!(code, 0, "{out}");
    let whole = all(&f);
    // A copy of some of it came back, one file of it new; and a runtime that named no shift left
    // a marker, and a folder nobody claims holds a file.
    f.file("shifts/night/runtime/.ended", "shiftId=abcdef0123456789\n");
    f.file("shifts/night/notes.txt", "my notes\n");
    f.file("shifts/night/late.txt", "late\n");
    f.file("shifts/.unnamed/runtime/.shift-pulse", "1\n");
    f.file("shifts/lost/words.txt", "whose?\n");
    let before = all(&f);
    for args in [
        &["repair", "archive", "--check"][..],
        &["repair", "archive"][..],
    ] {
        let (out, code) = ns(&f, args);
        assert_eq!(code, INCOMPLETE, "{out}");
        for named in ["--shift night", "--shift .unnamed", "words.txt"] {
            assert!(out.contains(named), "{named}: {out}");
        }
        assert_eq!(all(&f), before);
    }
    let (out, code) = ns(&f, &["repair", "archive", "--shift", "lost"]);
    assert_eq!(code, INCOMPLETE, "{out}");
    let (out, code) = ns(&f, &["repair", "archive", "--shift", ".unnamed"]);
    assert_eq!(code, 0, "{out}");
    assert!(!there(&f, "shifts/.unnamed"));

    // The ending the copy records differs from the filed one, so it stays and is named.
    let (out, code) = repair(&f);
    assert_eq!(code, INCOMPLETE, "{out}");
    assert!(out.contains(".ended"), "{out}");
    assert_eq!(read(&f, "archive/night/late.txt"), "late\n");
    fs::remove_file(state(&f).join("shifts/night/runtime/.ended")).expect("the owner's choice");
    let (out, code) = repair(&f);
    assert_eq!(code, 0, "{out}");
    fs::remove_dir_all(state(&f).join("shifts/lost")).expect("the owner's choice");
    fs::remove_file(state(&f).join("archive/night/late.txt")).expect("compared without it");
    assert_eq!(all(&f), whole);
}

#[test]
fn a_filing_stopped_while_it_took_its_archive_name_goes_on_under_that_name() {
    for (case, claim, journal) in [
        ("made", None, false),
        ("claiming", Some(""), false),
        ("giving-way", None, true),
    ] {
        let f = night(&format!("whole-name-{case}"));
        fs::create_dir_all(state(&f).join("archive/night")).expect("the folder");
        if let Some(text) = claim {
            f.file("archive/night/.shift-id", text);
        }
        if journal {
            f.file("runtime/filing-night.journal", JOURNAL);
        }
        let (out, code) = archive(&f);
        assert_eq!(code, 0, "{case}: {out}");
        filed_once(&f);
        assert!(!there(&f, "archive/night-shift-2"), "{case}: {out}");
    }
}

#[test]
fn a_shift_nobody_ended_says_how_it_is_filed_for_good() {
    let f = night("whole-unended");
    fs::remove_file(state(&f).join("shifts/night/runtime/.ended")).expect("it never ended");
    let (out, code) = archive(&f);
    assert_eq!(code, 0, "{out}");
    assert!(there(&f, "shifts/night/contract.md"), "{out}");
    let stop = "ns stop-shift --shift night";
    assert!(out.contains(stop), "nothing says why it stayed: {out}");
    let (said, code) = ns(&f, &["stop-shift", "--shift", "night"]);
    assert_eq!(code, 0, "{said}");
    let (out, code) = archive(&f);
    assert_eq!(code, 0, "{out}");
    assert!(there(&f, "archive/night/contract.md"), "{out}");
    assert!(!there(&f, "shifts/night"), "{out}");
}

#[test]
fn a_shift_folder_that_holds_no_work_is_passed_over() {
    let f = night("whole-beside-empty");
    f.file("shifts/2026-12-12/.shift-id", "unknown\n");
    f.file(
        "shifts/2026-12-12/punch-list.md",
        "# Punch List\n\n## Gates\n\n_None configured._\n\n## Items\n\n<!-- empty -->\n",
    );
    f.file(
        "shifts/2026-12-12/inbox/snag-log.md",
        "# Snag Log\n\n---\n\n(empty)\n",
    );
    let (out, code) = ns(&f, &["archive-receipts", "--carry-forward"]);
    assert_eq!(code, 0, "{out}");
    assert!(there(&f, "archive/night/contract.md"), "{out}");
    assert!(there(&f, "shifts/2026-12-12/contract.md"), "{out}");

    // One note in it, and there are two shifts to choose from.
    let f = night("whole-beside-note");
    f.file(
        "shifts/2026-12-12/inbox/snag-log.md",
        "# Snag Log\n\n---\n\n- a drip · on item 2\n",
    );
    let (out, code) = ns(&f, &["archive-receipts", "--carry-forward"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("2026-12-12 night"), "{out}");
    assert!(there(&f, "shifts/night/contract.md"), "{out}");
}

/// A finished item whose receipt, evidence and drawings Nightshift keeps redrawing.
const FACTS: &str = "| Table | Column | Change |\n| --- | --- | --- |\n";

/// The state a working shift has reached: `n` sessions on its first item, and what they left.
fn worked(f: &Fixture, n: usize) {
    let sessions: Vec<String> = (0..n)
        .map(|i| {
            let (from, to) = (1_794_967_200 + i * 4000, 1_794_970_800 + i * 4000);
            format!("a11ce001e9701101 {from} {to} 3600 1000 400 ticked cw=200 cr=3000 rea=50 paused=0 host=claude/claude-sonnet run=night checkpoint=a11ce001e9701101:{i}\n")
        })
        .collect();
    f.file(
        "shifts/night/receipts/01-one-aa11.md",
        &format!("# 1. One.\n\n<!-- usage -->\n<!-- session-data\n{}-->\n<!-- /usage -->\n\nBuilt in {n} steps.\n", sessions.concat()),
    );
    for (file, text) in [
        ("timeline.svg", "<svg>time"),
        ("database.svg", "<svg>all"),
        ("shift-map.md", "# Shift file map"),
        ("morning-2026-12-12.md", "# Morning"),
        ("architecture.md", "# Architecture"),
        ("01-one-aa11/database.svg", "<svg>one"),
        ("01-one-aa11/reviews/review-1.md", "# Review 1"),
        ("01-one-aa11/shot.png", "pixels"),
    ] {
        f.file(
            &format!("shifts/night/receipts/{file}"),
            &format!("{text} {n}\n"),
        );
    }
    f.file("shifts/night/receipts/01-one-aa11/database.md", FACTS);
}

fn at_work(name: &str) -> Fixture {
    let f = night(name);
    fs::remove_file(state(&f).join("shifts/night/runtime/.ended")).expect("not ended");
    f.file("shifts/night/runtime/.shift-armed", "");
    f.file(
        "shifts/night/runtime/shift-policy.json",
        r#"{"schemaVersion":1,"shiftId":"abcdef0123456789","createdAt":"2026-12-12T08:00:00Z","source":"start-defaults","verificationLevel":"none","toolingPolicy":"auto-add"}"#,
    );
    f
}

/// The shift clocks out.
fn over(f: &Fixture) {
    fs::remove_file(state(f).join("shifts/night/runtime/.shift-armed")).expect("disarmed");
    f.file(
        "shifts/night/runtime/.ended",
        "shiftId=abcdef0123456789\nshiftName=night\n",
    );
}

#[test]
fn a_shift_copied_while_it_works_is_filed_as_it_is_at_its_end() {
    let f = at_work("whole-early");
    for n in 1..=3 {
        worked(&f, n);
        let (out, code) = ns(&f, &["archive-receipts", "--shift", "night"]);
        assert_eq!(code, 0, "filed early, time {n}: {out}");
        assert!(
            out.contains("night stays live: it has not ended, so only what is closed was copied"),
            "{out}"
        );
        assert_eq!(
            read(&f, "archive/night/receipts/01-one-aa11/shot.png"),
            format!("pixels {n}\n")
        );
    }
    worked(&f, 4);
    // The item has another title since, so its receipt has another name.
    let receipts = state(&f).join("shifts/night/receipts");
    for (from, to) in [
        ("01-one-aa11.md", "01-first-aa11.md"),
        ("01-one-aa11", "01-first-aa11"),
    ] {
        fs::rename(receipts.join(from), receipts.join(to)).expect("renamed");
    }
    let list = read(&f, "shifts/night/punch-list.md").replace("1. One.", "1. First.");
    f.file("shifts/night/punch-list.md", &list);
    over(&f);
    let (out, code) = archive(&f);
    assert_eq!(code, 0, "{out}");
    assert!(!there(&f, "shifts/night"), "{out}");
    let filed = "archive/night/receipts";
    assert!(read(&f, &format!("{filed}/01-first-aa11.md")).contains("Built in 4 steps."));
    for (file, text) in [
        ("01-first-aa11/shot.png", "pixels 4\n"),
        ("01-first-aa11/reviews/review-1.md", "# Review 1 4\n"),
        ("shift-map.md", "# Shift file map 4\n"),
        ("morning-2026-12-12.md", "# Morning 4\n"),
    ] {
        assert_eq!(read(&f, &format!("{filed}/{file}")), text);
    }
    assert!(!there(&f, &format!("{filed}/01-one-aa11.md")), "{out}");
    assert!(!there(&f, &format!("{filed}/01-one-aa11")), "{out}");
    assert!(!there(&f, "archive/night/runtime/filed-copies"), "{out}");
    let index = read(&f, &format!("{filed}/README.md"));
    assert_eq!(index.matches("](./01-first-aa11.md)").count(), 1, "{index}");
    assert!(!index.contains("01-one-aa11"), "{index}");
}

#[test]
fn a_copy_changed_in_the_archive_is_still_kept_on_both_sides() {
    let f = at_work("whole-early-edited");
    worked(&f, 1);
    let early = ["archive-receipts", "--shift", "night"];
    assert_eq!(ns(&f, &early).1, 0);
    let shot = "receipts/01-one-aa11/shot.png";
    f.file(&format!("archive/night/{shot}"), "mine\n");
    worked(&f, 2);
    let (out, code) = ns(&f, &early);
    assert_eq!(code, INCOMPLETE, "{out}");
    assert!(out.contains("shot.png"), "{out}");
    over(&f);
    let (out, code) = archive(&f);
    assert_eq!(code, INCOMPLETE, "{out}");
    assert!(
        out.contains(&format!("{shot}: a different file is already filed at"))
            && !out.contains(".svg: ")
            && !out.contains("review-1.md: "),
        "{out}"
    );
    assert_eq!(read(&f, &format!("archive/night/{shot}")), "mine\n");
    assert_eq!(read(&f, &format!("shifts/night/{shot}")), "pixels 2\n");
}

/// What an earlier version copied has no note; a drawing is still only a drawing.
#[test]
fn an_unnoted_drawing_gives_way_to_the_later_one() {
    let f = night("whole-early-drawn");
    worked(&f, 2);
    f.file("archive/night/.shift-id", "abcdef0123456789\n");
    for file in [
        "timeline.svg",
        "database.svg",
        "01-one-aa11/database.svg",
        "README.md",
    ] {
        f.file(
            &format!("archive/night/receipts/{file}"),
            "<svg>old</svg>\n",
        );
    }
    let (out, code) = archive(&f);
    assert_eq!(code, 0, "{out}");
    assert!(!there(&f, "shifts/night"), "{out}");
    assert!(!read(&f, "archive/night/receipts/README.md").contains("old"));
}

#[test]
fn an_item_taken_into_a_plan_from_a_half_filed_shift_leaves_no_open_draft_beside_it() {
    let f = night("whole-taken");
    let list = read(&f, "shifts/night/punch-list.md");
    f.file("archive/night/.shift-id", "fedcba9876543210\n");
    f.file("runtime/filing-night.journal", JOURNAL);
    assert_eq!(archive(&f).1, INCOMPLETE);
    f.file("shifts/night/punch-list.md", &list);
    let site = Site::open(&f.project, None).expect("a site");
    let open = || {
        let all = drafts::all(&site).into_iter();
        all.filter(|k| k.draft.state == State::Open).count()
    };
    let before = open();
    let (out, code) = ns(&f, &["plan-new", "--from-shift", "night"]);
    assert_eq!(code, 0, "{out}");
    let taken: Vec<String> = drafts::all(&site)
        .into_iter()
        .filter(|k| k.draft.state == State::Planned)
        .map(|k| k.draft.plan)
        .collect();
    // Its stopped item stays in the shift, and so does that one's draft.
    assert_eq!((taken.len(), open()), (1, before - 1), "{taken:?}");
    assert!(taken[0].ends_with("items/01-paint-bb22.md)"), "{taken:?}");
}

#[test]
fn an_older_log_is_filed_with_each_outage_in_two_lines_and_all_else_kept() {
    let kept = [
        "# Shift Log",
        "- 01:00 shift started",
        "2026-12-12 01:30:00 (UTC+04:00) · cleaner: removed 2 leftover(s), reclaimed 9 bytes, skipped 0, failed 0",
        "2026-12-12 05:00:00 (UTC+04:00) · watchman: resumed session returned — the night is one thread: claude --resume s1",
        "2026-12-12 05:10:00 (UTC+04:00) · item 1 ticked · abc",
    ];
    let mut log: Vec<String> = kept[..3].iter().map(ToString::to_string).collect();
    for hour in 2..5 {
        for n in 1..4 {
            let at = format!("2026-12-12 0{hour}:0{n}:00 (UTC+04:00) · watchman:");
            log.push(format!(
                "{at} site quiet 20m+ with open boxes — resume attempt {n} (--continue fallback)"
            ));
            log.push(format!("{at} reviving under launch scope host-default"));
            log.push(format!("{at} revival child returned without moving the shift — not counting it as a resume"));
        }
        log.push(format!("2026-12-12 0{hour}:09:00 (UTC+04:00) · watchman: all 3 attempts failed (Connection refused) — knocking again in 20m"));
    }
    log.extend(kept[3..].iter().map(ToString::to_string));
    let f = night("outages-filed");
    f.file(
        "shifts/night/runtime/shift-log.md",
        &(log.join("\n") + "\n"),
    );
    let (said, code) = archive(&f);
    assert_eq!(code, 0, "{said}");
    let filed = read(&f, "archive/night/runtime/shift-log.md");
    for line in kept {
        assert!(filed.lines().any(|l| l == line), "{line} is gone: {filed}");
    }
    assert_eq!(filed.lines().count(), kept.len() + 2, "{filed}");
    let over = filed.lines().find_map(Outage::of_line).expect("one outage");
    assert_eq!(over.tries, 9);
    assert_eq!(over.cause, nightshift_domain::outage::NETWORK);
    assert!(over.from.starts_with("2026-12-12 02:01") && over.to.starts_with("2026-12-12 04:09"));
}
