//! An apply that ends at any of its changes is finished by the next one, as if it had never ended.

use std::collections::BTreeMap;
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::steps::Disk;

use super::{entry, journal_path, plan, take};
use crate::project::site::Site;
use crate::project::state_dir::is_plain_folder;

const TEMPLATE: &str =
    include_str!("../../../../../../plugins/nightshift/config/nightshift-rules-template.json");
/// The ignore rules of a project that keeps its runtime files and one log out of Git.
const IGNORES: &str =
    "/run/\n/runs/*/run/\n/runs/*/helpers/*/run/\n/runs/*/inbox/messages.md\n/archive/*/runs/*/run/\n/archive/*/runs/*/helpers/*/run/\n/archive/*/run/\n";

/// A project folder that goes when the test does.
struct Project(PathBuf);

impl Project {
    fn new(name: &str) -> Self {
        static MADE: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "ns-migrate-{name}-{}-{}",
            std::process::id(),
            MADE.fetch_add(1, Ordering::Relaxed)
        ));
        if root.exists() {
            fs::remove_dir_all(&root).expect("an earlier folder goes");
        }
        fs::create_dir_all(root.join(".nightshift")).expect("the project is made");
        Self(root)
    }

    fn state(&self) -> PathBuf {
        self.0.join(".nightshift")
    }

    fn file(&self, rel: &str, text: &str) {
        let at = self.state().join(rel);
        fs::create_dir_all(at.parent().expect("a folder")).expect("the folder is made");
        fs::write(at, text).expect("the file is written");
    }

    fn site(&self) -> Site {
        Site::open(&self.0, None).expect("the project opens")
    }

    /// One apply that ends after `changes` changes; whether it finished.
    fn apply(&self, changes: usize) -> bool {
        let site = self.site();
        let planned = plan(&site).expect("the plan is made");
        assert!(
            !planned
                .records
                .iter()
                .any(nightshift_domain::migrate::Record::blocks),
            "an apply cut short is never refused: {:#?}",
            planned.records
        );
        let root = self.state();
        let disk = Disk::cut_after(&root, &journal_path(&site), changes);
        take(&site, &planned, &disk).is_ok()
    }

    /// Every file, link and folder of the state folder by its path: its bytes or its target, with
    /// the project's own place and each identity made anew written alike.
    fn tree(&self) -> BTreeMap<String, String> {
        let root = self.state();
        let place = root.to_string_lossy().into_owned();
        // JSON writes each backslash of a Windows path twice.
        let place_in_json = place.replace('\\', "\\\\");
        let mut out = BTreeMap::new();
        let mut stack = vec![root.clone()];
        while let Some(dir) = stack.pop() {
            for e in fs::read_dir(&dir).expect("the folder lists") {
                let path = e.expect("the entry reads").path();
                let rel = path
                    .strip_prefix(&root)
                    .expect("inside")
                    .to_string_lossy()
                    .replace('\\', "/");
                if path.is_symlink() {
                    let to = fs::read_link(&path).expect("the link reads");
                    out.insert(rel, format!("-> {}", to.display()));
                } else if is_plain_folder(&path) {
                    out.insert(rel, "a folder".to_owned());
                    stack.push(path);
                } else {
                    let bytes = fs::read(&path).expect("the file reads");
                    let text = String::from_utf8(bytes).expect("the file is text");
                    let text = if rel.ends_with(".plan-id") {
                        "an identity".to_owned()
                    } else {
                        text.replace(&place_in_json, "<state>")
                            .replace(&place, "<state>")
                    };
                    out.insert(rel, text);
                }
            }
        }
        out
    }

    /// The files of the state folder Git would show as new.
    fn shown(&self) -> Vec<String> {
        let out = Command::new("git")
            .arg("-C")
            .arg(self.state())
            .args(["ls-files", "-o", "--exclude-standard"])
            .output()
            .expect("git runs");
        assert!(out.status.success(), "git lists the files");
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

/// Requires `tree` to be `finished`, and names each place that differs.
fn same(tree: &BTreeMap<String, String>, finished: &BTreeMap<String, String>, when: &str) {
    let places: std::collections::BTreeSet<&String> = tree.keys().chain(finished.keys()).collect();
    let differ: Vec<String> = places
        .into_iter()
        .filter(|p| tree.get(*p) != finished.get(*p))
        .map(|p| format!("{p}: {:?}, not {:?}", tree.get(p), finished.get(p)))
        .collect();
    assert!(differ.is_empty(), "{when}:\n{}", differ.join("\n"));
}

impl Drop for Project {
    fn drop(&mut self) {
        if let Err(e) = fs::remove_dir_all(&self.0) {
            eprintln!("{} was not removed: {e}", self.0.display());
        }
    }
}

/// The project's rules as layout 3 wrote them.
fn layout_3_rules() -> String {
    let mut doc: serde_json::Value = serde_json::from_str(TEMPLATE).expect("the template reads");
    let map = doc.as_object_mut().expect("an object");
    map.remove("agents");
    map.remove("shifts");
    map.insert(
        "workers".into(),
        serde_json::json!({"helper": {"host": "cursor", "model": "", "effort": "", "fallback": []}}),
    );
    map.insert("runs".into(), serde_json::json!({"layout": "name"}));
    nightshift_domain::json::pretty(&doc) + "\n"
}

/// A shift in `folder`, named `title`, with its punch list, its page and its log.
fn brief(p: &Project, folder: &str, title: &str) {
    let file = |rel: &str, text: &str| p.file(&format!("{folder}/{rel}"), text);
    file("punch-list.md", &format!("# Punch List — {title}\n"));
    file("README.md", "# Page\n\n[log](run/shift-log.md)\n");
    file("run/shift-log.md", "- started\n");
}

/// A shift in `folder`, named `title`, with a Builder, a competition, a log of the Builder's own
/// and links of each kind.
fn shift(p: &Project, folder: &str, title: &str) {
    let state = p.state().to_string_lossy().into_owned();
    let file = |rel: &str, text: &str| p.file(&format!("{folder}/{rel}"), text);
    file(
        "punch-list.md",
        &format!("# Punch List — {title}\n\n## Items\n\n- [x] **1. One.** Make it run; see run/evidence/a.txt. <!-- id: ab12 -->\n"),
    );
    file("rules.json", &layout_3_rules());
    file(
        "README.md",
        "# Page\n\n[log](run/shift-log.md) [built](helpers/helper-ab12/run/worker-output.log)\n",
    );
    file(
        "receipts/01-one-ab12.md",
        "# 1. One\n\n[proof](<../run/evidence/a b.txt> \"it\") [log](../run/shift-log.md)\n\n## Attempts\n\n[1](01-one-ab12/attempts/attempt-1.md) [all](01-one-ab12/attempts.md)\n",
    );
    file(
        "receipts/01-one-ab12/attempts.md",
        "# Attempts at 1. One\n\n| Attempt | Worked by | Run | Branch | Commits | Ended | Its account |\n| ---: | --- | --- | --- | ---: | --- | --- |\n| 1 | claude | night-attempt1-ab12 | night-attempt1-ab12 | 1 | ended | attempts/attempt-1.md |\n\n[log](../../run/shift-log.md)\n",
    );
    file(
        "receipts/01-one-ab12/attempts/attempt-1.md",
        "what 1 built, in [the log](../../../run/shift-log.md)\n",
    );
    file("run/attempts-told", "1\n");
    file(
        "helpers/attempt1-ab12/run/helper",
        "parent=night\nitem=ab12\nrole=attempt1\n",
    );
    file(
        "inbox/messages.md",
        "# Messages\n\nprivate, see [log](../run/shift-log.md)\n",
    );
    file("run/evidence/a.txt", "proof\n");
    file("run/evidence/a b.txt", "proof\n");
    file("run/shift-log.md", "- started\n");
    file(
        "run/shift-policy.json",
        "{\"workers\": {\"helper\": {\"host\": \"cursor\"}}}\n",
    );
    file(
        "helpers/helper-ab12/run/helper",
        "parent=night\nitem=ab12\nrole=helper\n",
    );
    file("helpers/helper-ab12/run/worker-output.log", "built\n");
    file(
        "helpers/helper-ab12/run/worker-result",
        &format!(
            "host=claude\noutput={state}/{folder}/helpers/helper-ab12/run/worker-output.log\n"
        ),
    );
    #[cfg(unix)]
    std::os::unix::fs::symlink(
        "../run/shift-log.md",
        p.state().join(folder).join("receipts/log-link"),
    )
    .expect("the link is made");
}

/// One project with everything a migration carries: a live shift, waiting plans with a record and
/// a thread, a plan record of a started shift, and filed shifts of each kind.
fn whole(name: &str) -> Project {
    let p = Project::new(name);
    let init = Command::new("git")
        .arg("-C")
        .arg(&p.0)
        .args(["init", "-q"])
        .status()
        .expect("git runs");
    assert!(init.success());
    p.file("state-version", "3\n");
    p.file("rules.json", &layout_3_rules());
    p.file(".gitignore", IGNORES);
    p.file("run/scheduled.log", "- fired\n");
    p.file("decisions.md", "# Decisions\n\n[log](runs/night/run/shift-log.md) <a href=\"archive/2026-12-01/runs/day/README.md\">day</a>\n");
    shift(&p, "runs/night", "Night");
    p.file("runs/.DS_Store", "finder");

    let plan = "# Punch List — Export\n\n## Items\n\n- [ ] **1. Write it.**\n";
    p.file("staging/plans/export.md", plan);
    let revision = crate::planning::plan_record::revision(plan);
    let said = format!("- proposed · Mina · 2026-12-01 10:00 (UTC+04:00) · revision {revision}\n");
    p.file("staging/records/export.md", &format!("# Record\n\n{said}"));
    p.file("staging/decisions/skip.md", &format!("# Skip\n\n{said}"));
    let started =
        fs::read_to_string(p.state().join("runs/night/punch-list.md")).expect("the shift's list");
    let started = crate::planning::plan_record::revision(&started);
    p.file(
        "staging/records/tonight.md",
        &format!("# Record\n\n- started · Mina · 2026-12-02 · revision {started} · run night\n"),
    );

    brief(&p, "archive/2026-12-01/runs/day", "Day");
    p.file("archive/2026-12-01/.shift-id", "aaaa1111\n");
    p.file("archive/2026-12-01/runs/day/.shift-id", "aaaa1111\n");
    p.file(
        "archive/2026-12-01/notes.md",
        "# Notes\n\n[day](runs/day/README.md)\n",
    );
    p.file("archive/2026-12-01/runs/.DS_Store", "finder");
    p.file("archive/2026-12-01/.DS_Store", "finder too");
    // Two shifts with identities of their own, the first one's folder already its name.
    shift(&p, "archive/dusk-bbbb22/runs/dusk", "Dusk");
    brief(&p, "archive/dusk-bbbb22/runs/dawn", "Dawn");
    p.file("archive/dusk-bbbb22/runs/dusk/.shift-id", "bbbb2222\n");
    p.file("archive/dusk-bbbb22/runs/dawn/.shift-id", "cccc3333\n");
    // A list that holds its decisions as entries.
    p.file(
        "archive/dusk-bbbb22/runs/dusk/inbox/parking-lot.md",
        "# Parking lot\n\n---\n\n- Keep the name? · as [the log](../run/shift-log.md) has it · answered by Ada: yes\n- Which colour? · Default: blue\n",
    );
    // Two shifts nothing tells apart.
    brief(&p, "archive/2026-12-04/runs/a", "A");
    brief(&p, "archive/2026-12-04/runs/b", "B");
    p.file("archive/2026-10-01/.shift-id", "dddd4444\n");
    p.file("archive/2026-10-01/punch-list.md", "# Punch List — Old\n");
    p.file("archive/2026-10-01/run/shift-log.md", "- old\n");
    p.file("archive/history-index.md", "# History\n\n[day](2026-12-01/runs/day/README.md) [dawn](dusk-bbbb22/runs/dawn/README.md) [old](2026-10-01/run/shift-log.md)\n");
    p
}

/// How many changes a whole apply makes, and the state folder it leaves.
fn uninterrupted() -> (usize, BTreeMap<String, String>) {
    let p = whole("whole");
    let changes = changes_of(&p);
    (changes, p.tree())
}

/// Finish the migration of `p` and count the changes it took.
fn changes_of(p: &Project) -> usize {
    let site = p.site();
    let planned = plan(&site).expect("the plan is made");
    let root = p.state();
    let disk = Disk::cut_after(&root, &journal_path(&site), usize::MAX);
    take(&site, &planned, &disk).expect("the apply finishes");
    usize::MAX - disk.left().expect("the disk counts")
}

/// Whether the file at `rel` is one only its owner may see, wherever the migration has it just now.
/// A write is prepared in a file of its own; what it holds says whose it is.
fn private(p: &Project, rel: &str) -> bool {
    let journal = journal_path(&p.site());
    if rel == format!("{journal}.new") {
        let text = fs::read_to_string(p.state().join(rel)).expect("the prepared file reads");
        return text != format!("{}\n", super::LAYOUT_VERSION) && !text.starts_with(IGNORES);
    }
    let in_folder = |name: &str| rel.split('/').any(|s| s == name);
    in_folder("run")
        || in_folder("runtime")
        || (rel.ends_with("inbox/messages.md") && !rel.starts_with("archive/"))
        || rel == journal
}

/// Ends an apply at each change of the stretch `within` gives of them all. The stretches of the
/// tests below hold every change.
fn ends_within(within: impl Fn(usize) -> Range<usize>) {
    let (changes, finished) = uninterrupted();
    assert!(
        changes > 60,
        "the project moves what a real one does: {changes}"
    );
    at_every_change(within(changes), &|at| ends_at(at, &finished));
}

#[test]
fn an_apply_that_ends_in_its_first_third_is_finished_whole() {
    ends_within(|changes| 0..changes / 3);
}

#[test]
fn an_apply_that_ends_in_its_middle_third_is_finished_whole() {
    ends_within(|changes| changes / 3..changes * 2 / 3);
}

#[test]
fn an_apply_that_ends_in_its_last_third_is_finished_whole() {
    ends_within(|changes| changes * 2 / 3..changes);
}

/// `tried` with every number of `changes`, several at once: each end is a project of its own.
fn at_every_change(changes: Range<usize>, tried: &(dyn Fn(usize) + Sync)) {
    let next = AtomicUsize::new(changes.start);
    let done = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| loop {
                let at = next.fetch_add(1, Ordering::Relaxed);
                if at >= changes.end {
                    break;
                }
                tried(at);
                done.fetch_add(1, Ordering::Relaxed);
            });
        }
    });
    assert_eq!(
        done.into_inner(),
        changes.len(),
        "every change was an end once"
    );
}

/// An apply that ends after `at` changes shows Git nothing private, and the next one leaves the
/// project `finished`.
fn ends_at(at: usize, finished: &BTreeMap<String, String>) {
    let p = whole("cut");
    let shown = |when: &str| {
        let files: Vec<String> = p.shown().into_iter().filter(|f| private(&p, f)).collect();
        assert!(
            files.is_empty(),
            "Git sees private files {when} (change {at}): {files:?}"
        );
    };
    shown("before the apply");
    assert!(!p.apply(at), "the apply ends at change {at}");
    shown("once it ended");
    assert!(
        p.apply(usize::MAX),
        "the next apply finishes from change {at}"
    );
    shown("once it finished");
    same(&p.tree(), finished, &format!("ended at change {at}"));
    done(&p, at);
}

/// Nothing is left to do, and nothing is left behind.
fn done(p: &Project, at: usize) {
    let site = p.site();
    let again = plan(&site).expect("the plan is made");
    assert!(
        again.steps.list.is_empty() && again.steps.marker.is_none() && again.steps.hold.is_none(),
        "the migration is done, ended at change {at}: {:#?}",
        again.records
    );
    assert!(!entry(&p.state().join(journal_path(&site))));
}

/// A project of the first layout, with its one shift's records at the top.
fn first_layout(name: &str) -> Project {
    let p = Project::new(name);
    p.file("punch-list.md", "# Punch List — Night\n\n## Items\n\n- [x] **1. One.** See [it](receipts/01-one.md) and snag-log.md.\n");
    p.file("snag-log.md", "# Snags\n\n[log](shift-log.md)\n");
    p.file(
        "receipts/01-one.md",
        "# 1. One\n\n[list](../punch-list.md) [proof](../evidence/a.txt)\n",
    );
    p.file("shift-log.md", "- started\n");
    p.file("scheduled.log", "- fired\n");
    p.file("evidence/a.txt", "proof\n");
    p.file("usage-abc/readings.jsonl", "{}\n");
    p.file("staging/plans/export.md", "# Punch List — Export\n");
    p.file("rules.json", &layout_3_rules());
    p
}

#[test]
fn a_project_of_the_first_layout_is_finished_whole_too() {
    let p = first_layout("first");
    let changes = changes_of(&p);
    let finished = p.tree();
    assert!(finished.contains_key("shifts/night/runtime/evidence/a.txt"));
    for at in 0..changes {
        let p = first_layout("first-cut");
        assert!(!p.apply(at), "the apply ends at change {at}");
        assert!(p.apply(usize::MAX), "it finishes from change {at}");
        same(&p.tree(), &finished, &format!("ended at change {at}"));
        done(&p, at);
    }
}

#[test]
fn the_settings_a_shift_starts_with_take_their_current_names_too() {
    let p = first_layout("members");
    p.file("settings/one-core.json", &layout_3_rules());
    assert!(p.apply(usize::MAX));
    let text = fs::read_to_string(p.state().join("settings/one-core.json")).expect("it reads");
    let doc: serde_json::Value = serde_json::from_str(&text).expect("it is JSON");
    assert_eq!(doc["agents"]["builder"]["host"], "cursor");
    assert!(doc.get("workers").is_none(), "{text}");
}

#[test]
fn an_apply_that_ends_again_and_again_still_finishes() {
    let (changes, finished) = uninterrupted();
    for stride in [2, 3, 7] {
        let p = whole("again");
        let mut applies = 1;
        // A write takes two changes, so each apply of two or more gets somewhere.
        while !p.apply(stride) {
            applies += 1;
            assert!(applies <= changes, "each apply gets further");
        }
        same(
            &p.tree(),
            &finished,
            &format!("{applies} applies of {stride} changes"),
        );
        done(&p, applies);
    }
}

#[test]
fn what_the_owner_writes_between_two_applies_is_kept() {
    let (changes, _) = uninterrupted();
    for at in (0..changes).step_by(9) {
        let p = whole("between");
        assert!(!p.apply(at));
        let page = ["runs/night/README.md", "shifts/night/README.md"]
            .map(|rel| p.state().join(rel))
            .into_iter()
            .find(|f| f.is_file())
            .expect("the page is somewhere");
        let text = fs::read_to_string(&page).expect("the page reads");
        fs::write(&page, format!("# Mine\n{text}and mine\n")).expect("the owner writes");
        assert!(p.apply(usize::MAX), "ended at change {at}");
        let page = fs::read_to_string(p.state().join("shifts/night/README.md")).expect("it reads");
        assert!(
            page.starts_with("# Mine\n# Page\n\n[log](runtime/shift-log.md) [built](agents/builder-ab12/runtime/worker-output.log)\n")
                && page.lines().any(|line| line == "and mine"),
            "ended at change {at}: {page}"
        );
    }
}

#[test]
fn the_finished_project_is_whole() {
    let (_, tree) = uninterrupted();
    let has = |rel: &str| tree.contains_key(rel);
    for rel in [
        "shifts/night/agents/builder-ab12/runtime/worker-output.log",
        "shifts/night/agents/builder1-ab12/runtime/agent",
        "shifts/night/receipts/01-one-ab12/competition.md",
        "shifts/night/receipts/01-one-ab12/candidates/candidate-1.md",
        "shifts/night/runtime/competition-told",
        "archive/dusk-bbbb22/receipts/01-one-ab12/candidates/candidate-1.md",
        "archive/dusk-bbbb22/runtime/competition-told",
        "shifts/night/plan-record.md",
        "plans/export/plan-record.md",
        "plans/export/decisions/skip.md",
        "archive/day-aaaa11/.shift-id",
        "archive/day-aaaa11/.shift-id-2",
        "archive/day-aaaa11/notes.md",
        "archive/dusk-bbbb22/runtime/shift-log.md",
        "archive/dawn-cccc33/runtime/shift-log.md",
        "archive/2026-12-04/runs/a/run/shift-log.md",
        "archive/2026-10-01/runtime/shift-log.md",
    ] {
        assert!(has(rel), "{rel} is there");
    }
    for rel in [
        "runs",
        "run",
        "archive/2026-12-01",
        "archive/dusk-bbbb22/runs",
        "staging/plans",
    ] {
        assert!(!has(rel), "{rel} is gone");
    }
    assert_eq!(
        filed_decisions(&tree, "archive/dusk-bbbb22"),
        2,
        "each decision of the old list has a file"
    );
    links_open(&tree);
}

/// How many decision files the shift in `folder` keeps.
fn filed_decisions(tree: &BTreeMap<String, String>, folder: &str) -> usize {
    let decisions = format!("{folder}/inbox/decisions/");
    tree.keys()
        .filter(|rel| rel.starts_with(&decisions))
        .count()
}

/// The decisions of an old list are filed whole on the current layout too, however often an apply
/// ends, and an entry written between two applies is kept and gets its file from the next.
#[test]
fn an_old_list_written_between_two_applies_loses_nothing() {
    const SHIFT: &str = "archive/2026-01-08-night";
    let listed = |name: &str| {
        let p = Project::new(name);
        p.file("state-version", "4\n");
        p.file(
            &format!("{SHIFT}/inbox/parking-lot.md"),
            "# Parking lot\n\n- Keep the name? · answered by Ada: yes\n- Which colour? · Default: blue\n",
        );
        p
    };
    let changes = changes_of(&listed("listed"));
    assert!(changes > 4, "two files and the page are written: {changes}");
    for at in 0..changes {
        let p = listed("listed-cut");
        assert!(!p.apply(at), "the apply ends at change {at}");
        let list = p.state().join(SHIFT).join("inbox/parking-lot.md");
        let text = fs::read_to_string(&list).expect("the list reads");
        fs::write(&list, format!("{text}- And the logo? · Default: keep it\n"))
            .expect("the entry is written");
        assert!(p.apply(usize::MAX), "it finishes from change {at}");
        assert!(p.apply(usize::MAX), "the new entry is filed, after {at}");
        assert_eq!(
            filed_decisions(&p.tree(), SHIFT),
            3,
            "each has one file, ended at change {at}"
        );
        done(&p, at);
    }
}

/// A project on the current layout whose filed pages still link to the folder names of layout 3
/// has those links mended, and a link that opens nowhere under either name stays as it is.
#[test]
fn a_migrated_project_has_its_left_over_links_mended() {
    let p = Project::new("left-over");
    p.file("state-version", "4\n");
    p.file("decisions.md", "# Decisions\n");
    p.file("archive/2026-12-01-day/punch-list.md", "# Day\n");
    p.file("archive/2026-12-01-day/runtime/shift-log.md", "log\n");
    p.file(
        "archive/2026-12-01-day/agents/builder-aa11/handback.md",
        "done\n",
    );
    p.file(
        "archive/2026-12-01-day/receipts/morning.md",
        "[all](../../../../../runs/decisions.md) [log](../run/shift-log.md#end)\n\
         [back](../helpers/builder-aa11/handback.md) [gone](../run/none.md)\n",
    );
    let receipt = p.state().join("archive/2026-12-01-day/receipts/morning.md");
    let long_ago = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
    fs::File::options()
        .write(true)
        .open(&receipt)
        .and_then(|f| f.set_modified(long_ago))
        .expect("the receipt is an old one");
    assert!(p.apply(usize::MAX), "the migration finishes");
    assert_eq!(
        fs::metadata(&receipt).and_then(|m| m.modified()).ok(),
        Some(long_ago),
        "a mended link is no change to when the record was written"
    );
    let page = &p.tree()["archive/2026-12-01-day/receipts/morning.md"];
    assert_eq!(
        page,
        "[all](../../../decisions.md) [log](../runtime/shift-log.md#end)\n\
         [back](../agents/builder-aa11/handback.md) [gone](../run/none.md)\n"
    );
    let site = p.site();
    let again = plan(&site).expect("the plan is made");
    assert!(
        !again
            .records
            .iter()
            .any(|r| matches!(r, nightshift_domain::migrate::Record::Link(..))),
        "nothing is left to mend: {:#?}",
        again.records
    );
}

/// Every link of the finished project opens.
fn links_open(tree: &BTreeMap<String, String>) {
    let link =
        regex::Regex::new(r#"\]\(<?([^)>"]+?)>?(?: "[^"]*")?\)|href="([^"]+)""#).expect("compiles");
    let mut checked = 0;
    for (rel, text) in tree {
        let dir = rel.rsplit_once('/').map_or("", |(d, _)| d);
        let mut targets: Vec<String> = Vec::new();
        if let Some(to) = text.strip_prefix("-> ") {
            targets.push(to.to_owned());
        } else if Path::new(rel).extension().is_some_and(|e| e == "md") {
            targets.extend(
                link.captures_iter(text)
                    .filter_map(|c| c.get(1).or_else(|| c.get(2)).map(|m| m.as_str().to_owned())),
            );
        }
        for to in targets {
            let at = nightshift_domain::migrate::resolve(dir, &to);
            assert!(tree.contains_key(&at), "{rel} links to {to}");
            checked += 1;
        }
    }
    assert!(
        checked > 20,
        "the project links as a real one does: {checked}"
    );
}

/// `git` with `args` in `dir`.
fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=T", "-c", "user.email=t@example.com"])
        .args(args)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// The records a team shares, or with `private` the files one clone keeps to itself.
#[cfg(unix)]
fn half(p: &Project, private: bool) {
    let files: &[(&str, &str)] = if private {
        &[
            ("run/scheduled.log", "- fired\n"),
            ("runs/night/run/shift-log.md", "- started\n"),
            ("runs/night/run/attempts-told", "1\n"),
            ("runs/night/run/evidence/a.txt", "proof\n"),
            ("runs/night/helpers/attempt1-ab12/run/helper", "parent=night\nitem=ab12\nrole=attempt1\n"),
            ("runs/night/inbox/messages.md", "# Messages\n\n[log](../run/shift-log.md) [1](../helpers/attempt1-ab12/punch-list.md) [list](../punch-list.md)\n"),
            ("archive/2026-12-01/runs/day/run/shift-log.md", "- day\n"),
            ("archive/2026-12-01/runs/day/helpers/helper-ab12/run/worker-output.log", "built\n"),
            ("archive/dusk-bbbb22/runs/dusk/run/shift-log.md", "- dusk\n"),
            ("archive/2026-10-01/run/shift-log.md", "- old\n"),
        ]
    } else {
        &[
            ("state-version", "3\n"),
            (".gitignore", IGNORES),
            ("runs/night/.shift-id", "ffff6666\n"),
            ("runs/night/punch-list.md", "# Punch List — Night\n"),
            (
                "runs/night/README.md",
                "# Page\n\n[log](run/shift-log.md)\n",
            ),
            (
                "runs/night/helpers/attempt1-ab12/punch-list.md",
                "# Punch List — One\n",
            ),
            ("runs/night/receipts/01-one-ab12.md", "# 1. One\n"),
            ("archive/2026-12-01/.shift-id", "aaaa1111\n"),
            (
                "archive/2026-12-01/runs/day/punch-list.md",
                "# Punch List — Day\n",
            ),
            ("archive/dusk-bbbb22/.shift-id", "bbbb2222\n"),
            (
                "archive/dusk-bbbb22/runs/dusk/punch-list.md",
                "# Punch List — Dusk\n",
            ),
            ("archive/2026-10-01/.shift-id", "dddd4444\n"),
            ("archive/2026-10-01/punch-list.md", "# Punch List — Old\n"),
        ]
    };
    for (rel, text) in files {
        p.file(rel, text);
    }
}

/// A clone with private files of its own that has just pulled the migration another clone made.
#[cfg(unix)]
fn pulled() -> Project {
    let first = Project::new("first-clone");
    half(&first, false);
    git(&first.0, &["init", "-q", "-b", "main"]);
    git(&first.0, &["add", "-A"]);
    git(&first.0, &["commit", "-qm", "the project"]);
    let second = Project::new("second-clone");
    fs::remove_dir_all(&second.0).expect("the folder gives way");
    let (from, to) = (first.0.to_string_lossy(), second.0.to_string_lossy());
    git(&std::env::temp_dir(), &["clone", "-q", &from, &to]);
    half(&second, true);
    assert!(first.apply(usize::MAX), "the first clone migrates");
    git(&first.0, &["add", "-A"]);
    git(&first.0, &["commit", "-qm", "migrated"]);
    git(&second.0, &["pull", "-q", "--ff-only"]);
    second
}

/// A copy of `p` in a folder of its own.
#[cfg(unix)]
fn copied(p: &Project) -> Project {
    let copy = Project::new("clone-cut");
    fs::remove_dir_all(&copy.0).expect("the folder gives way");
    let done = Command::new("cp")
        .arg("-R")
        .args([&p.0, &copy.0])
        .status()
        .expect("cp runs");
    assert!(done.success());
    copy
}

#[cfg(unix)]
#[test]
fn a_clone_that_pulled_a_migration_finishes_its_own_from_any_change() {
    let start = pulled();
    let ignores = fs::read_to_string(start.state().join(".gitignore")).expect("it reads");
    let nothing_shown = |p: &Project, when: &str| {
        // The ignore file is shared, and so is the copy it is written from.
        let copy = format!("{}.new", journal_path(&p.site()));
        let is_copy = |f: &String| {
            *f == copy
                && fs::read_to_string(p.state().join(f)).is_ok_and(|t| t.starts_with(&ignores))
        };
        let files: Vec<String> = p.shown().into_iter().filter(|f| !is_copy(f)).collect();
        assert!(files.is_empty(), "Git sees {files:?} {when}");
    };
    nothing_shown(&start, "after the pull");
    let whole = copied(&start);
    let changes = changes_of(&whole);
    let finished = whole.tree();
    for rel in [
        "runtime/scheduled.log",
        "shifts/night/runtime/competition-told",
        "shifts/night/runtime/evidence/a.txt",
        "shifts/night/agents/builder1-ab12/punch-list.md",
        "archive/day-aaaa11/agents/builder-ab12/runtime/worker-output.log",
        "archive/dusk-bbbb22/runtime/shift-log.md",
        "archive/2026-10-01/runtime/shift-log.md",
    ] {
        assert!(finished.contains_key(rel), "{rel} is there: {finished:#?}");
    }
    assert_eq!(
        finished["shifts/night/agents/builder1-ab12/runtime/agent"],
        "parent=night\nitem=ab12\nrole=builder1\n"
    );
    assert_eq!(
        finished["shifts/night/inbox/messages.md"],
        "# Messages\n\n[log](../runtime/shift-log.md) [1](../agents/builder1-ab12/punch-list.md) [list](../contract.md)\n"
    );
    for gone in [
        "run",
        "runs",
        "archive/2026-12-01",
        "archive/dusk-bbbb22/runs",
    ] {
        assert!(!finished.contains_key(gone), "{gone} is gone");
    }
    assert!(
        changes > 20,
        "the clone moves files of each kind: {changes}"
    );
    at_every_change(0..changes, &|at| {
        let p = copied(&start);
        assert!(!p.apply(at), "the apply ends at change {at}");
        nothing_shown(&p, &format!("ended at change {at}"));
        assert!(p.apply(usize::MAX), "it finishes from change {at}");
        nothing_shown(&p, &format!("finished from change {at}"));
        same(&p.tree(), &finished, &format!("ended at change {at}"));
        done(&p, at);
    });
}

/// The policy the shift `id` ran with.
fn policy(id: &str) -> String {
    format!("{{\"schemaVersion\":1,\"shiftId\":\"{id}\",\"createdAt\":\"2026-12-01T00:00:00Z\",\"source\":\"start-defaults\",\"deadlineEpoch\":null,\"verificationLevel\":\"final\",\"toolingPolicy\":\"existing-tools\"}}\n")
}

/// A project of the current layout whose archive holds a folder of settings for each ending of the
/// live shift `night` and of the filed shift `dusk`, and one of a shift nobody knows.
fn with_settings_only(name: &str) -> Project {
    let p = Project::new(name);
    p.file("state-version", "4\n");
    p.file("rules.json", "{}\n");
    let settings = |folder: &str, id: &str| {
        p.file(&format!("archive/{folder}/.shift-id"), &format!("{id}\n"));
        p.file(
            &format!("archive/{folder}/runtime/shift-policy.json"),
            &policy(id),
        );
    };
    p.file("shifts/night/punch-list.md", "# Punch List — Night\n");
    p.file("shifts/night/runtime/.ended", "shiftId=aaaa22\n");
    p.file("shifts/night/runtime/evidence/findings.jsonl", "");
    p.file("shifts/night/runtime/usage/marks.tsv", "live\n");
    p.file("shifts/night/receipts/morning-2026-12-01-aaaa11.md", "#\n");
    settings("night", "aaaa11");
    p.file("archive/night/runtime/usage/marks.tsv", "first\n");
    settings("night-shift-2", "aaaa22");
    p.file("archive/night-shift-2/runtime/usage/marks.tsv", "second\n");
    p.file(
        "archive/night-shift-2/runtime/evidence/findings.jsonl",
        "{}\n",
    );

    p.file("archive/dusk/.shift-id", "bbbb22\n");
    p.file("archive/dusk/punch-list.md", "# Punch List — Dusk\n");
    p.file("archive/dusk/runtime/shift-policy.json", &policy("bbbb22"));
    p.file("archive/dusk/receipts/morning-2026-12-02-bbbb11.md", "#\n");
    p.file(
        "archive/2026-12-02/shift-policy-bbbb11.json",
        &policy("bbbb11"),
    );
    settings("lost", "cccc11");
    p
}

#[test]
fn settings_an_ending_left_in_the_archive_go_back_to_their_shift() {
    let p = with_settings_only("settings-only");
    let changes = changes_of(&p);
    let finished = p.tree();
    let night = |rel: &str| finished[&format!("shifts/night/runtime/{rel}")].as_str();
    assert_eq!(night("shift-policy.json"), policy("aaaa22"), "its own");
    assert_eq!(night("shift-policy-aaaa11.json"), policy("aaaa11"));
    assert_eq!(night("evidence/findings.jsonl"), "{}\n");
    assert_eq!(night("usage/marks.tsv"), "live\n");
    assert_eq!(night("usage-aaaa11/marks.tsv"), "first\n");
    assert_eq!(night("usage-aaaa22/marks.tsv"), "second\n");
    let dusk = |rel: &str| finished[&format!("archive/dusk/{rel}")].as_str();
    assert_eq!(dusk(".shift-id"), "bbbb22\n");
    assert_eq!(dusk("runtime/shift-policy.json"), policy("bbbb22"));
    assert_eq!(dusk("runtime/shift-policy-bbbb11.json"), policy("bbbb11"));
    for gone in [
        "archive/night",
        "archive/night-shift-2",
        "archive/2026-12-02",
    ] {
        assert!(!finished.contains_key(gone), "{gone} is gone");
    }
    assert_eq!(
        finished["archive/lost/runtime/shift-policy.json"],
        policy("cccc11"),
        "one of no known shift stays"
    );
    done(&p, changes);

    for at in 0..changes {
        let p = with_settings_only("settings-only-cut");
        assert!(!p.apply(at), "the apply ends at change {at}");
        assert!(p.apply(usize::MAX), "it finishes from change {at}");
        same(&p.tree(), &finished, &format!("ended at change {at}"));
        done(&p, at);
    }
}

#[test]
fn settings_in_the_archive_of_an_earlier_layout_follow_their_shift_to_its_new_place() {
    let p = Project::new("settings-only-earlier");
    p.file("state-version", "3\n");
    p.file("rules.json", &layout_3_rules());
    p.file("runs/night/punch-list.md", "# Punch List — Night\n");
    p.file("runs/night/run/.ended", "shiftId=aaaa11\n");
    p.file("archive/night/.shift-id", "aaaa11\n");
    p.file("archive/night/run/shift-policy.json", &policy("aaaa11"));
    changes_of(&p);
    let tree = p.tree();
    assert_eq!(
        tree["shifts/night/runtime/shift-policy.json"],
        policy("aaaa11")
    );
    assert!(!tree.contains_key("archive/night"), "{tree:#?}");
    done(&p, 0);
}

/// The contract of a list, with the items `items` under it.
fn list(title: &str, items: &str) -> String {
    format!(
        "# Punch List — {title}\n\n> The rules.\n\n## Gates\n\n- npm test\n\n## Items\n\n{items}"
    )
}

/// A list a program cannot place whole stays as it is and is named, and every other one is split.
#[test]
fn a_list_that_cannot_be_placed_stays_and_is_named() {
    let p = Project::new("odd");
    p.file("state-version", "4\n");
    let good = list(
        "Good",
        "- [x] **1. One.** <!-- id: ab12 -->\n  - Verify: it runs, see [it](receipts/01-one-ab12.md).\n- [-] **2. Two.** <!-- id: cd34 -->\n",
    );
    p.file("shifts/good/punch-list.md", &good);
    p.file(
        "shifts/good/receipts/01-one-ab12.md",
        "# 1. One\n\n[Item](../punch-list.md#ab12) of [the list](../punch-list.md)\n",
    );
    let odd = [
        (
            "plans/no-heading/punch-list.md",
            "# Punch List\n\n- [ ] **1. One.**\n".to_owned(),
        ),
        (
            "plans/groups/punch-list.md",
            list(
                "Groups",
                "- [ ] **1. One.**\n\n## Later\n\n- [ ] **2. Two.**\n",
            ),
        ),
        (
            "archive/taken/punch-list.md",
            list("Taken", "- [x] **1. One.** <!-- id: ab12 -->\n"),
        ),
    ];
    for (rel, text) in &odd {
        p.file(rel, text);
    }
    p.file(
        "archive/taken/items/01-one-ab12.md",
        "# Somebody's own page\n",
    );
    let planned = plan(&p.site()).expect("the plan is made");
    let said: Vec<String> = planned.records.iter().map(super::Record::line).collect();
    for (rel, _) in &odd {
        assert!(
            said.iter()
                .any(|line| line.starts_with(&format!("note\t{rel} stays: "))),
            "{rel} is named: {said:#?}"
        );
    }
    assert!(p.apply(usize::MAX), "the apply finishes");
    for (rel, text) in &odd {
        let now = fs::read_to_string(p.state().join(rel)).expect("the list stays");
        assert_eq!(&now, text, "{rel} is as it was");
    }
    let state = p.state();
    assert!(!state.join("shifts/good/punch-list.md").exists());
    let now =
        crate::shift::punch_file::read(&state.join("shifts/good/contract.md")).expect("it reads");
    assert_eq!(
        nightshift_domain::list_files::lost(&good, &now),
        Vec::<String>::new()
    );
    let receipt =
        fs::read_to_string(state.join("shifts/good/receipts/01-one-ab12.md")).expect("it reads");
    assert!(
        receipt.contains("[Item](../items/01-one-ab12.md) of [the list](../contract.md)"),
        "{receipt}"
    );
    // The guide's way: the agent mends the list, and the next run finishes it.
    p.file(
        "plans/no-heading/punch-list.md",
        &list("Mended", "- [ ] **1. One.**\n"),
    );
    assert!(p.apply(usize::MAX));
    assert!(state.join("plans/no-heading/items/01-one.md").is_file());
    assert!(!state.join("plans/no-heading/punch-list.md").exists());
}

/// A shift filed in a group of them, and a plan filed inside a folder, are split where they stand; a
/// list saved as proof is not.
#[test]
fn a_list_filed_deeper_in_the_archive_is_split_too() {
    let p = Project::new("deeper");
    p.file("state-version", "4\n");
    let filed = [
        "archive/2026-10-18/flood",
        "archive/2026-11-19/runs/day",
        "archive/2026-12-23/plans/06-speed",
    ];
    for folder in filed {
        let text = list(folder, "- [x] **1. One.** <!-- id: ab12 -->\n");
        p.file(&format!("{folder}/punch-list.md"), &text);
    }
    p.file("archive/2026-10-18/flood/.shift-id", "aaaa11\n");
    // Two logs that differ keep this group as it was filed.
    p.file("archive/2026-11-19/run/shift-log.md", "- one\n");
    p.file("archive/2026-11-19/runs/day/run/shift-log.md", "- two\n");
    let proof = "archive/2026-10-18/flood/receipts/01-one-ab12/plans/tried/punch-list.md";
    p.file(proof, &list("Tried", "- [ ] **1. One.**\n"));
    assert!(p.apply(usize::MAX), "the apply finishes");
    let state = p.state();
    for folder in filed {
        let item = state.join(folder).join("items/01-one-ab12.md");
        assert!(item.is_file(), "{folder} is split");
        assert!(!state.join(folder).join("punch-list.md").exists());
    }
    assert!(state.join(proof).is_file(), "proof stays as it was found");
}

/// An approval names the text it was given to, so a plan whose new files read otherwise is named for
/// another one, and a plan that reads the same is not.
#[test]
fn a_plan_that_has_to_be_approved_again_is_named() {
    let p = Project::new("approved");
    p.file("state-version", "4\n");
    let same = "# Punch List — Same\n\n## Items\n\n- [ ] **1. One.** <!-- id: ab12 -->\n";
    let other =
        "# Punch List — Other\n\n## Items\n- [ ] 1. One <!-- id: cd34 -->\n   words of it\n";
    for (key, text) in [("same", same), ("other", other)] {
        p.file(&format!("plans/{key}/punch-list.md"), text);
        let revision = crate::planning::plan_record::revision(text);
        p.file(
            &format!("plans/{key}/plan-record.md"),
            &format!(
                "# Record\n\n- approved · Mina Chen · 2026-11-17 21:30 · revision {revision}\n"
            ),
        );
    }
    let said = |p: &Project| -> Vec<String> {
        let planned = plan(&p.site()).expect("the plan is made");
        let lines = planned.records.iter().map(super::Record::line);
        lines
            .filter(|l| l.contains("approve the plan again"))
            .collect()
    };
    let named = said(&p);
    assert_eq!(named.len(), 1, "{named:?}");
    assert!(named[0].contains("plans/other "), "{named:?}");
    assert!(p.apply(usize::MAX));
    let now = crate::shift::punch_file::read(&p.state().join("plans/other/contract.md"))
        .expect("it reads");
    assert!(
        named[0].contains(&crate::planning::plan_record::revision(&now)),
        "{named:?}"
    );
    assert_eq!(said(&p), Vec::<String>::new());
}

/// Where Git shares the lists it shares the files they are split into, and one that was private
/// stays so.
#[test]
fn the_files_of_a_list_are_shared_as_the_list_was() {
    for (rules, private) in [
        (
            "/*\n!/.gitignore\n!/shifts/\n/shifts/*/*\n!/shifts/*/punch-list.md\n",
            false,
        ),
        ("/shifts/*/punch-list.md\n", true),
    ] {
        let p = Project::new("shared");
        git(&p.0, &["init", "-q"]);
        p.file("state-version", "4\n");
        p.file(".gitignore", rules);
        p.file(
            "shifts/night/punch-list.md",
            &list("Night", "- [ ] **1. One.** <!-- id: ab12 -->\n"),
        );
        assert!(p.apply(usize::MAX), "the apply finishes");
        let shown = p.shown();
        for rel in [
            "shifts/night/contract.md",
            "shifts/night/items/01-one-ab12.md",
        ] {
            assert!(p.state().join(rel).is_file(), "{rel} is there");
            assert_eq!(shown.iter().any(|f| f == rel), !private, "{rel}: {shown:?}");
        }
        done(&p, 0);
    }
}

/// The contract an earlier version wrote for `title`, with gates and agents in it, and with words of
/// the person's own among Nightshift's.
fn earlier_contract(p: &Project, title: &str) -> String {
    let stop = p.state().join("shifts/night/STOP");
    format!(
        "# Punch List — {title}\n\n> The enforced to-do for this shift, and Mina reads it first.\n\n\
         ## How the shift ends (and only these ways)\n\n\
         - **Stop-work order** — `STOP` exists (the Nightshift Stop skill, or\n  `touch \"{0}\"` on POSIX, or\n  \
         `New-Item -ItemType File -Force \"{0}\"` in native Windows\n  PowerShell). Open boxes stay\n  \
         open as the record of where work stopped.\n\n\
         ## Site discipline\n\n\
         - **Pushing follows the Push setting in force** — without it, commits stay local and the owner\n  \
         reviews and pushes; push only where an item explicitly says to. Never push with force.\n\
         - Ask Mina before the schema changes.\n\n\
         ## Colours\n\nBlue.\n\n\
         ## Shift\n\n- Main: claude model opus\n- Builders: at most 2 at once: 2 × codex\n\n\
         ## Gates\n\nRun from `core/`.\n\n- `make`\n- api: `make api`\n",
        stop.display()
    )
}

/// Gives a list's contract and gates the same time, as two files written one after the other have where a
/// file system counts in milliseconds.
fn written_at_once(folder: &Path) {
    let written = std::time::SystemTime::now();
    for file in ["contract.md", "gates.md"].map(|name| folder.join(name)) {
        if file.is_file() {
            fs::File::options()
                .write(true)
                .open(&file)
                .and_then(|file| file.set_modified(written))
                .expect("the time is set");
        }
    }
}

/// A waiting plan and a paused shift of an earlier version keep every word a person wrote, and work by the
/// same gates and agents, wherever an apply ends; a finished shift is left as it was.
#[test]
fn an_earlier_contract_keeps_the_persons_words_gates_and_agents() {
    let folders = ["plans/export", "shifts/night", "shifts/done"];
    let made = || {
        let p = Project::new("own-words");
        p.file("state-version", &format!("{}\n", super::LAYOUT_VERSION));
        for (folder, state) in folders.iter().zip([' ', ' ', 'x']) {
            p.file(
                &format!("{folder}/contract.md"),
                &earlier_contract(&p, folder),
            );
            p.file(
                &format!("{folder}/items/01-one-ab12.md"),
                &format!("# 1. One\n\n- [{state}] Done <!-- id: ab12 -->\n\n- Words of it.\n"),
            );
        }
        p.file(
            "shifts/night/rules.json",
            "{\n  \"shift\": {\"commit\": false}\n}\n",
        );
        crate::shift::list_history::note(&p.site().for_shift("night"))
            .expect("the list is recorded");
        p
    };
    let read = |p: &Project, folder: &str| {
        crate::shift::punch_file::read(&p.state().join(folder).join("contract.md"))
            .expect("it reads")
    };
    let works = |text: &str| {
        (
            nightshift_domain::own_parts::gates_of(text),
            nightshift_domain::team::Team::of(text),
            nightshift_domain::punch::items(text).len(),
        )
    };
    let p = made();
    let was = folders.map(|folder| read(&p, folder));
    let changes = changes_of(&p);
    let finished = p.tree();
    for (folder, was) in folders.iter().zip(&was).take(2) {
        assert_eq!(works(&read(&p, folder)), works(was), "{folder}");
        let contract = &finished[&format!("{folder}/contract.md")];
        for words in [
            "Mina reads it first",
            "- Ask Mina before",
            "## Colours\n\nBlue.",
        ] {
            assert!(contract.contains(words), "{words}: {contract}");
        }
        for went in [
            "Stop-work order",
            "Pushing follows",
            "## Gates",
            "## Shift",
            "How the shift ends",
        ] {
            assert!(!contract.contains(went), "{went}: {contract}");
        }
        assert!(finished[&format!("{folder}/gates.md")].contains("Run from `core/`."));
    }
    assert!(finished["shifts/night/rules.json"].contains("\"commit\": false"));
    assert_eq!(
        read(&p, folders[2]),
        was[2],
        "a finished shift stays as it was"
    );
    let shift = p.site().for_shift("night");
    assert_eq!(
        crate::shift::list_history::note(&shift),
        Ok(false),
        "what the migration wrote is no change the person made"
    );
    let again = plan(&p.site()).expect("the plan is made");
    assert_eq!(again.steps.list, [], "a second run has nothing to do");
    for at in 0..changes {
        let p = made();
        assert!(!p.apply(at), "it ends at change {at}");
        for folder in folders {
            written_at_once(&p.state().join(folder));
        }
        assert!(p.apply(usize::MAX), "it is finished from change {at}");
        // Each project names its own folder.
        let tree = p.tree();
        for (rel, text) in finished
            .iter()
            .filter(|(rel, _)| !rel.starts_with("shifts/done") && !rel.ends_with(".list-start"))
        {
            assert_eq!(tree.get(rel), Some(text), "{rel} from change {at}");
        }
    }
}

/// Where Git shares a contract by a line of its own, it shares the gates that leave it.
#[test]
fn the_gates_are_shared_as_the_contract_was() {
    let p = Project::new("shared-gates");
    git(&p.0, &["init", "-q"]);
    p.file("state-version", &format!("{}\n", super::LAYOUT_VERSION));
    p.file(
        ".gitignore",
        "/*\n!/.gitignore\n!/shifts/\n/shifts/*/*\n!/shifts/*/contract.md\n!/shifts/*/items/\n",
    );
    p.file("shifts/night/contract.md", &earlier_contract(&p, "Night"));
    p.file(
        "shifts/night/items/01-one-ab12.md",
        "# 1. One\n\n- [ ] Done <!-- id: ab12 -->\n",
    );
    assert!(p.apply(usize::MAX));
    let shown = p.shown();
    assert!(
        shown.iter().any(|f| f == "shifts/night/gates.md"),
        "{shown:?}"
    );
    assert!(
        !shown.iter().any(|f| f == "shifts/night/rules.json"),
        "{shown:?}"
    );
    assert_eq!(plan(&p.site()).expect("the plan is made").steps.list, []);
}
