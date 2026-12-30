//! `ns migrate-state` on a project two clones share through Git: each clone keeps private files Git
//! never carries, and they join the shared records whichever clone migrates, commits or pulls
//! first; Git sees none of them at any moment; and the paths the records hold open afterwards. It is
//! the same for records in a repository of their own.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::support::{clean, execute, git_identity, plugin_root};

/// The ignore file Setup wrote for a team on layout 3.
const RELEASED: &str = include_str!("../fixtures/layout-3/gitignore.txt");
/// One a team wrote by hand: everything is shared but the folders it names.
const BY_HAND: &str = "/run/\n/runs/*/run/\n/runs/*/helpers/\n/runs/*/inbox/messages.md\n/runs/*/receipts/*/\n/archive/*/runs/*/run/\n/archive/*/runs/*/helpers/\n/archive/*/runs/*/receipts/*/\n/archive/*/run/\n/schedules/\n";
/// The stop-work order of a punch list, for the shift's folder `{}`.
const ORDER: &str = "- **Stop-work order** — `STOP` exists (`touch \"{}/STOP\"` on POSIX, or\n  `New-Item -ItemType File -Force \"{}\\STOP\"` in PowerShell); receipts are under `{}/receipts/`.\n";

/// An origin and two clones of it, each with a home of its own.
struct Team {
    root: PathBuf,
}

/// One clone of the project.
struct Clone {
    project: PathBuf,
    /// The repository that holds the records: the project's, or one of their own.
    repository: PathBuf,
    home: PathBuf,
}

impl Drop for Team {
    fn drop(&mut self) {
        clean(&self.root);
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?} in {}: {}{}",
        dir.display(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

impl Clone {
    /// The clone `name` in `root`, whose records are in the project's repository, or `apart` in one
    /// of their own.
    fn of(root: &Path, name: &str, apart: bool) -> Self {
        let project = root.join(name);
        let repository = if apart {
            project.join(".nightshift")
        } else {
            project.clone()
        };
        let at = repository.to_string_lossy();
        git(root, &["clone", "-q", "origin.git", &at]);
        Self::at(project, repository)
    }

    /// The project in the folder `project`, with a home folder of its own beside it.
    fn at(project: PathBuf, repository: PathBuf) -> Self {
        let home = project.with_extension("home");
        fs::create_dir_all(&home).expect("the home is made");
        Self {
            project,
            repository,
            home,
        }
    }

    fn state(&self) -> PathBuf {
        self.project.join(".nightshift")
    }

    fn file(&self, rel: &str, text: &str) {
        let at = self.state().join(rel);
        fs::create_dir_all(at.parent().expect("a folder")).expect("the folder is made");
        crate::support::write_record(at, text).expect("the file is written");
    }

    fn read(&self, rel: &str) -> String {
        crate::support::read_record(self.state().join(rel))
            .unwrap_or_else(|e| panic!("{rel} reads: {e}"))
    }

    fn there(&self, rel: &str) -> bool {
        fs::symlink_metadata(self.state().join(rel)).is_ok()
    }

    fn ns(&self, args: &[&str]) -> (String, String, i32) {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
        command
            .args(args)
            .arg("--project")
            .arg(&self.project)
            .current_dir(&self.project)
            .env("NIGHTSHIFT_PLUGIN_ROOT", plugin_root())
            .env("HOME", &self.home)
            .env("XDG_CONFIG_HOME", self.home.join(".config"))
            .env("APPDATA", self.home.join("AppData"))
            .env_remove("NIGHTSHIFT_SHIFT")
            .env_remove("CLAUDE_PROJECT_DIR")
            .env_remove("CODEX_PROJECT_DIR");
        execute(command, None)
    }

    /// The migration made, and what it said.
    fn migrate(&self) -> String {
        let (out, err, code) = self.ns(&["migrate-state", "--apply"]);
        assert_eq!(code, 0, "{out}{err}");
        out
    }

    fn commit(&self, what: &str) {
        git(&self.repository, &["add", "-A"]);
        git(&self.repository, &["commit", "-qm", what]);
    }

    fn push(&self) {
        git(&self.repository, &["push", "-q"]);
    }

    fn pull(&self) {
        git(
            &self.repository,
            &["pull", "-q", "--no-rebase", "--no-edit"],
        );
    }

    /// Every file of the state folder Git would show as new or changed.
    fn shown(&self) -> Vec<String> {
        git(
            &self.repository,
            &["status", "--porcelain", "--untracked-files=all"],
        )
        .lines()
        .map(str::to_owned)
        .collect()
    }

    /// The files Git tracks with what each holds.
    fn shared(&self) -> Vec<(String, String)> {
        git(&self.repository, &["ls-files"])
            .lines()
            .map(|f| {
                let text = crate::support::read_record(self.repository.join(f)).expect("it reads");
                (f.to_owned(), text)
            })
            .collect()
    }

    /// The private files only this clone has, `who` in each.
    fn private(&self, who: &str) {
        let mine = format!("{who}'s\n");
        for rel in PRIVATE {
            self.file(rel.0, &mine);
        }
        self.file(
            "runs/night/helpers/helper-ab12/run/helper",
            "parent=night\nitem=ab12\nrole=helper\n",
        );
        self.file(
            "runs/night/receipts/01-one-ab12/attempts.md",
            "# Attempts at 1. One\n",
        );
        self.file(
            "runs/night/inbox/messages.md",
            "# Messages\n\n[log](../run/shift-log.md) [list](../punch-list.md)\n",
        );
    }

    /// Requires every private file to be at its new place, and none at an earlier one.
    fn joined(&self, who: &str, said: &str) {
        for (was, now) in PRIVATE {
            assert!(!self.there(was), "{was} moved: {said}");
            assert_eq!(self.read(now), format!("{who}'s\n"), "{now}");
        }
        assert_eq!(
            self.read("shifts/night/agents/builder-ab12/runtime/agent"),
            "parent=night\nitem=ab12\nrole=builder\n"
        );
        assert_eq!(
            self.read("shifts/night/receipts/01-one-ab12/competition.md"),
            "# Competition for 1. One\n"
        );
        assert_eq!(
            self.read("shifts/night/inbox/messages.md"),
            "# Messages\n\n[log](../runtime/shift-log.md) [list](../contract.md)\n"
        );
        for gone in ["runs", "run", "archive/2026-12-01", "archive/flat/run"] {
            assert!(!self.there(gone), "{gone} is gone: {said}");
        }
        let mut filed: Vec<String> = fs::read_dir(self.state().join("archive"))
            .expect("the archive lists")
            .map(|e| e.expect("reads").file_name().to_string_lossy().into_owned())
            .collect();
        filed.sort();
        assert_eq!(filed, ["day-aaaa11", "flat"], "one folder each: {said}");
        let again = self.migrate();
        assert!(again.contains("nothing to do"), "{again}");
    }

    /// Requires Git to see nothing but what it already tracks.
    fn hidden(&self, when: &str) {
        let shown = self.shown();
        assert!(shown.is_empty(), "Git sees {shown:?} {when}");
    }
}

/// Each private file of a clone before the migration and after it.
const PRIVATE: [(&str, &str); 9] = [
    ("run/scheduled.log", "runtime/scheduled.log"),
    ("schedules/runs/abcd/r1.md", "schedules/starts/abcd/r1.md"),
    (
        "runs/night/run/shift-log.md",
        "shifts/night/runtime/shift-log.md",
    ),
    (
        "runs/night/run/evidence/secret.txt",
        "shifts/night/runtime/evidence/secret.txt",
    ),
    (
        "runs/night/helpers/helper-ab12/run/worker-output.log",
        "shifts/night/agents/builder-ab12/runtime/worker-output.log",
    ),
    (
        "runs/night/receipts/01-one-ab12/raw.log",
        "shifts/night/receipts/01-one-ab12/raw.log",
    ),
    (
        "archive/2026-12-01/runs/day/run/shift-log.md",
        "archive/day-aaaa11/runtime/shift-log.md",
    ),
    (
        "archive/2026-12-01/runs/day/receipts/01-one-ab12/raw.log",
        "archive/day-aaaa11/receipts/01-one-ab12/raw.log",
    ),
    (
        "archive/flat/run/shift-log.md",
        "archive/flat/runtime/shift-log.md",
    ),
];

/// A shift in `folder` named `title`: the records a team shares.
fn shift(c: &Clone, folder: &str, title: &str, id: &str) {
    let file = |rel: &str, text: &str| c.file(&format!("{folder}/{rel}"), text);
    file(
        "punch-list.md",
        &format!(
            "# Punch List — {title}\n\n{}\n## Items\n\n- [ ] **1. One.** <!-- id: ab12 -->\n",
            ORDER.replace("{}", &format!("./.nightshift/{folder}"))
        ),
    );
    file("README.md", &format!("# {title}\n"));
    file(".shift-id", &format!("{id}\n"));
    file(
        "receipts/01-one-ab12.md",
        "# 1. One\n\n[log](../run/shift-log.md)\n",
    );
}

/// A layout-3 project under `ignores` in two clones, each with private files of its own.
fn team(name: &str, ignores: &str) -> (Team, Clone, Clone) {
    team_with(name, ignores, false)
}

/// The same, the records `apart` in a repository of their own or in the project's.
fn team_with(name: &str, ignores: &str, apart: bool) -> (Team, Clone, Clone) {
    git_identity();
    let root = std::env::temp_dir().join(format!("ns-clones-{}-{name}", std::process::id()));
    clean(&root);
    fs::create_dir_all(&root).expect("the folder is made");
    let root = nightshift_application::system::fs::resolved(&root).expect("it resolves");
    git(&root, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
    let a = Clone::of(&root, "a", apart);
    a.file("state-version", "3\n");
    a.file(".gitignore", ignores);
    a.file(
        "staging/plans/export.md",
        "# Punch List — Export\n\n## Items\n\n- [ ] **1. Write it.**\n",
    );
    shift(&a, "runs/night", "Night", "bbbb2222");
    shift(&a, "archive/2026-12-01/runs/day", "Day", "aaaa1111");
    a.file("archive/2026-12-01/.shift-id", "aaaa1111\n");
    shift(&a, "archive/flat", "Flat", "cccc3333");
    git(&a.repository, &["checkout", "-q", "-B", "main"]);
    a.commit("the project");
    git(&a.repository, &["push", "-q", "-u", "origin", "main"]);
    let b = Clone::of(&root, "b", apart);
    a.private("a");
    b.private("b");
    a.hidden("before any migration");
    b.hidden("before any migration");
    (Team { root }, a, b)
}

#[test]
fn a_clone_that_pulls_a_migration_joins_its_private_files_to_the_shared_records() {
    for (name, ignores, apart) in [
        ("pull-released", RELEASED, false),
        ("pull-by-hand", BY_HAND, false),
        ("pull-apart", RELEASED, true),
        ("pull-apart-by-hand", BY_HAND, true),
    ] {
        let (_team, a, b) = team_with(name, ignores, apart);
        let said = a.migrate();
        a.joined("a", &said);
        a.commit("migrated");
        a.push();

        b.pull();
        b.hidden("between the pull and the migration");
        let (preview, err, code) = b.ns(&["migrate-state"]);
        assert_eq!(code, 0, "{preview}{err}");
        b.hidden("after a preview");
        let said = b.migrate();
        b.joined("b", &said);
        b.hidden("once the clone migrated");
        assert_eq!(a.shared(), b.shared(), "both read the same records");
    }
}

#[test]
fn clones_that_each_migrated_before_a_pull_meet_without_a_conflict() {
    for (name, ignores, apart) in [
        ("both-released", RELEASED, false),
        ("both-by-hand", BY_HAND, false),
        ("both-apart", RELEASED, true),
        ("both-apart-by-hand", BY_HAND, true),
    ] {
        let (_team, a, b) = team_with(name, ignores, apart);
        // The clone's own work since: a receipt it has not pushed.
        b.file("runs/night/receipts/02-two-cd34.md", "# 2. Two\n");
        b.commit("a receipt");
        a.migrate();
        a.commit("migrated");
        a.push();
        let said = b.migrate();
        b.joined("b", &said);
        b.commit("migrated too");
        b.pull();
        b.hidden("after the pull");
        b.joined("b", "after the pull");
        assert!(b.there("shifts/night/receipts/02-two-cd34.md"));
        b.push();
        a.pull();
        a.hidden("after the other clone's push");
        a.joined("a", "after the other clone's push");
        assert_eq!(a.shared(), b.shared());
    }
}

#[test]
fn a_record_pushed_from_the_earlier_layout_joins_its_shift_after_the_merge() {
    let (_team, a, b) = team("late", RELEASED);
    a.migrate();
    a.commit("migrated");
    b.file(
        "runs/night/receipts/02-two-cd34.md",
        "# 2. Two\n\n[log](../run/shift-log.md)\n",
    );
    b.commit("a receipt");
    b.push();
    // Git would move the file along with its folder and ask; the plain merge leaves it there.
    git(&a.project, &["config", "merge.directoryRenames", "false"]);
    a.pull();
    a.hidden("after the pull");
    a.migrate();
    assert_eq!(
        a.read("shifts/night/receipts/02-two-cd34.md"),
        "# 2. Two\n\n[log](../runtime/shift-log.md)\n"
    );
    assert!(!a.there("runs"));
}

#[test]
fn a_file_both_folders_hold_stops_only_its_own_move() {
    let (_team, a, b) = team("clash", RELEASED);
    a.migrate();
    a.commit("migrated");
    a.push();
    b.pull();
    b.file("shifts/night/runtime/shift-log.md", "another\n");
    b.file("runtime/scheduled.log", "another\n");
    let (preview, err, code) = b.ns(&["migrate-state"]);
    assert_eq!(code, 0, "{preview}{err}");
    let said = b.migrate();
    for (was, now) in [
        (
            "runs/night/run/shift-log.md",
            "shifts/night/runtime/shift-log.md",
        ),
        ("run/scheduled.log", "runtime/scheduled.log"),
    ] {
        assert!(said.contains(&format!("stays     {was}")), "{said}");
        assert_eq!(b.read(was), "b's\n", "nothing is overwritten");
        assert_eq!(b.read(now), "another\n");
    }
    for (was, now) in PRIVATE {
        if !was.ends_with("night/run/shift-log.md") && was != "run/scheduled.log" {
            assert_eq!(b.read(now), "b's\n", "{was} moved: {said}");
        }
    }
    b.hidden("with two files still at their earlier places");
    let (doctor, _, _) = b.ns(&["doctor"]);
    assert!(doctor.contains("runs/night/run/shift-log.md"), "{doctor}");
    let again = b.migrate();
    assert!(
        again.contains("stays     runs/night/run/shift-log.md"),
        "{again}"
    );
    // The owner keeps one, and the next apply finishes.
    fs::remove_file(b.state().join("shifts/night/runtime/shift-log.md")).expect("removed");
    fs::remove_file(b.state().join("run/scheduled.log")).expect("removed");
    b.migrate();
    assert_eq!(b.read("shifts/night/runtime/shift-log.md"), "b's\n");
    assert!(!b.there("runs"));
}

#[test]
fn another_shift_of_the_same_name_is_never_joined() {
    let (_team, a, b) = team("other", BY_HAND);
    // A shift of this clone alone, under a name the other clone's migration brings too.
    crate::support::write_record(
        b.project.join(".git/info/exclude"),
        "/.nightshift/runs/dusk/\n",
    )
    .expect("written");
    shift(&b, "runs/dusk", "Dusk", "dddd4444");
    a.migrate();
    shift(&a, "shifts/dusk", "Dusk", "eeee5555");
    a.commit("migrated");
    a.push();
    b.pull();
    let said = b.migrate();
    assert!(said.contains("runs/dusk stays"), "{said}");
    assert_eq!(b.read("runs/dusk/.shift-id"), "dddd4444\n");
    assert_eq!(b.read("shifts/dusk/.shift-id"), "eeee5555\n");
    assert!(
        b.there("shifts/night/runtime/shift-log.md"),
        "the rest moved: {said}"
    );
}

/// Every file called `name` that reads `text`, two folders down in `root`.
fn files_named(c: &Clone, root: &str, name: &str, text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for e in fs::read_dir(c.state().join(root)).expect("lists") {
        let folder = e.expect("reads").file_name().to_string_lossy().into_owned();
        let rel = format!("{root}/{folder}/runtime/{name}");
        if crate::support::read_record(c.state().join(&rel)).is_ok_and(|t| t == text) {
            out.push(rel);
        }
    }
    out
}

#[test]
fn the_private_half_of_a_filed_shift_joins_it_by_its_identity() {
    // Filed by the date, in place; and with the identity kept out of Git, known by its name.
    for (name, layout, ignores, folder) in [
        ("date", "date", RELEASED.to_owned(), "2026-12-01-aaaa11"),
        (
            "nameless",
            "name",
            format!("{BY_HAND}.shift-id\n"),
            "day-aaaa11",
        ),
    ] {
        let (_team, a, b) = team(name, &ignores);
        for c in [&a, &b] {
            c.file(
                "rules.json",
                &format!("{{\"archive\": {{\"layout\": \"{layout}\"}}}}\n"),
            );
        }
        // A group whose folder has the shift's own name already.
        shift(&a, "archive/dusk-ffff66/runs/dusk", "Dusk", "ffff6666");
        a.commit("the rules and another shift");
        for c in [&a, &b] {
            c.file("archive/dusk-ffff66/runs/dusk/run/shift-log.md", "dusk's\n");
            c.file(
                "archive/dusk-ffff66/runs/dusk/receipts/01-one-ab12/raw.log",
                "dusk's\n",
            );
        }
        a.migrate();
        a.commit("migrated");
        a.push();
        fs::remove_file(b.state().join("rules.json")).expect("pulled instead");
        b.pull();
        let said = b.migrate();
        assert_eq!(
            b.read(&format!("archive/{folder}/runtime/shift-log.md")),
            "b's\n",
            "{said}"
        );
        assert_eq!(
            b.read(&format!("archive/{folder}/receipts/01-one-ab12/raw.log")),
            "b's\n"
        );
        assert!(b.there(&format!("archive/{folder}/contract.md")));
        let dusk = files_named(&b, "archive", "shift-log.md", "dusk's\n");
        assert_eq!(dusk.len(), 1, "{dusk:?}");
        let home = dusk[0]
            .strip_suffix("/runtime/shift-log.md")
            .expect("its place");
        assert!(b.there(&format!("{home}/contract.md")), "{said}");
        assert_eq!(
            b.read(&format!("{home}/receipts/01-one-ab12/raw.log")),
            "dusk's\n"
        );
        let filed = fs::read_dir(b.state().join("archive"))
            .expect("lists")
            .count();
        assert_eq!(filed, 3, "no second folder: {said}");
        b.hidden("once the clone migrated");
    }
}

#[test]
fn a_shift_filed_by_the_other_clone_takes_the_private_half_into_the_archive() {
    let (_team, a, b) = team("filed-since", RELEASED);
    a.migrate();
    fs::rename(
        a.state().join("shifts/night"),
        a.state().join("archive/night-bbbb22"),
    )
    .expect("filed");
    a.commit("migrated and filed");
    a.push();
    b.pull();
    let said = b.migrate();
    assert_eq!(
        b.read("archive/night-bbbb22/runtime/shift-log.md"),
        "b's\n",
        "{said}"
    );
    assert!(!b.there("shifts/night"), "no live shift is made: {said}");
    b.hidden("once the clone migrated");
}

#[test]
fn a_clone_with_private_files_still_to_move_is_told_so() {
    let (_team, a, b) = team("told", RELEASED);
    a.migrate();
    a.commit("migrated");
    a.push();
    b.pull();
    let (doctor, _, _) = b.ns(&["doctor"]);
    assert!(doctor.contains("migrate-state"), "{doctor}");
    let (out, err, code) = b.ns(&["start-shift", "--shift", "night"]);
    assert_ne!(code, 0, "{out}{err}");
    assert!(out.contains("ns migrate-state"), "{out}{err}");
    assert!(!b.there("shifts/night/runtime"), "nothing is started");
    // An agent still at work at the earlier place keeps the migration waiting.
    b.file("runs/night/run/.shift-armed", "");
    let (out, _, code) = b.ns(&["migrate-state", "--apply"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("armed (runs/night/run/.shift-armed)"), "{out}");
}

/// A project of one person in the folder `at`, its live list written when it was in `written`.
#[cfg(unix)]
fn alone(at: &Path, written: &Path) -> Clone {
    fs::create_dir_all(at).expect("the folder is made");
    let c = Clone::at(at.to_path_buf(), at.to_path_buf());
    c.file("state-version", "3\n");
    let order = ORDER.replace(
        "{}",
        &format!("{}/.nightshift/runs/night", written.display()),
    );
    c.file(
        "runs/night/punch-list.md",
        &format!("# Punch List — Night\n\n{order}\n```\ntouch \"{0}/.nightshift/runs/night/STOP\"\n```\n\n## Items\n\n- [ ] **1. One.** See {0}/.nightshift/staging/plans/export.md. <!-- id: ab12 -->\n", written.display()),
    );
    c.file(
        "staging/plans/export.md",
        "# Punch List — Export\n\n## Items\n",
    );
    c.file("runs/night/run/shift-log.md", "- started\n");
    let link = format!(
        "{}/.nightshift/runs/night/run/shift-log.md",
        written.display()
    );
    c.file(
        "runs/night/receipts/01-one-ab12.md",
        &format!(
            "# 1. One\n\n[a](<{link}>) [b]({})\n\n[c](/elsewhere/.nightshift/runs/night/run/shift-log.md)\n",
            link.replace(' ', "%20")
        ),
    );
    c
}

/// The stop order of the migrated list, run as a person would copy it, stops this shift.
#[cfg(unix)]
fn stops(c: &Clone) {
    let list = c.read("shifts/night/punch-list.md");
    let orders: Vec<&str> = list
        .match_indices("touch \"")
        .map(|(at, _)| {
            let line = &list[at..];
            let opened = "touch \"".len();
            let closed = line[opened..].find('"').expect("a quote");
            &line[..=opened + closed]
        })
        .collect();
    assert_eq!(orders.len(), 2, "{list}");
    for order in orders {
        let ran = Command::new("/bin/sh")
            .args(["-c", order])
            .current_dir(&c.project)
            .status()
            .expect("it runs");
        assert!(ran.success(), "{order}");
        let stop = c.state().join("shifts/night/STOP");
        assert!(stop.is_file(), "{order} stops the shift");
        fs::remove_file(stop).expect("removed");
    }
    assert!(!list.contains(".nightshift/runs"), "{list}");
    assert!(!list.contains("staging/plans"), "{list}");
}

#[cfg(unix)]
#[test]
fn paths_written_whole_open_after_the_migration_wherever_the_project_is() {
    git_identity();
    let root = std::env::temp_dir().join(format!("ns-clones-{}-whole", std::process::id()));
    clean(&root);
    fs::create_dir_all(&root).expect("the folder is made");
    let root = nightshift_application::system::fs::resolved(&root).expect("it resolves");
    let team = Team { root: root.clone() };
    let real = root.join("a & b's (one)");
    let moved = root.join("moved");
    for (at, written) in [
        (root.join("plain"), root.join("plain")),
        (real.clone(), real),
        (moved, root.join("where it was")),
    ] {
        let c = alone(&at, &written);
        let (preview, err, code) = c.ns(&["migrate-state"]);
        assert_eq!(code, 0, "{preview}{err}");
        assert!(
            preview.contains("STOP") || preview.contains("shifts/night"),
            "{preview}"
        );
        c.migrate();
        stops(&c);
        let list = c.read("shifts/night/punch-list.md");
        let here = format!("{}/.nightshift/shifts/night", at.display());
        assert!(list.contains(&ORDER.replace("{}", &here)), "{list}");
        assert_eq!(
            c.read("shifts/night/receipts/01-one-ab12.md"),
            "# 1. One\n\n<!-- nightshift:nav -->\n[Item](../items/01-one-ab12.md)\n<!-- /nightshift:nav -->\n\n[a](<../runtime/shift-log.md>) [b](../runtime/shift-log.md)\n\n[c](/elsewhere/.nightshift/runs/night/run/shift-log.md)\n"
        );
        let again = c.migrate();
        assert!(again.contains("nothing to do"), "{again}");
    }
    drop(team);
}

#[cfg(unix)]
#[test]
fn a_shared_list_names_its_folder_from_the_project_in_every_clone() {
    let (_team, a, b) = team("order", RELEASED);
    // A list written whole, as it is before a project is shared.
    let whole = format!("{}/.nightshift/runs/night", a.project.display());
    let list = a.read("runs/night/punch-list.md");
    a.file(
        "runs/night/punch-list.md",
        &format!(
            "{}\n```\ntouch \"{whole}/STOP\"\n```\n",
            list.replace("./.nightshift/runs/night", &whole)
        ),
    );
    a.commit("the list");
    a.push();
    b.pull();
    for c in [&a, &b] {
        c.migrate();
        stops(c);
        assert!(c
            .read("shifts/night/punch-list.md")
            .contains("\"./.nightshift/shifts/night/STOP\""));
    }
    a.commit("migrated");
    a.push();
    b.commit("migrated too");
    b.pull();
    assert_eq!(a.shared(), b.shared());
}

#[test]
fn private_files_stay_hidden_when_the_other_clone_chooses_what_to_share_after_migrating() {
    // The team's own lines share everything; what is private is a choice in the sharing block.
    let (_team, a, b) = team("choice", BY_HAND);
    let page = "runs/night/receipts/03-three-ef56.md";
    let set = |c: &Clone, path: &str, choice: &str| {
        let (out, err, code) = c.ns(&["share", "--set", &format!("{path}={choice}"), "--apply"]);
        assert_eq!(code, 0, "{out}{err}");
    };
    let choice = format!(
        "{BY_HAND}# nightshift sharing — begin\n# choice {page} personal\n/{page}\n# nightshift sharing — end\n"
    );
    a.file(".gitignore", &choice);
    a.commit("a choice");
    a.push();
    b.pull();
    b.file(page, "mine\n");
    b.hidden("before the migration");
    a.migrate();
    set(&a, "shifts/night/README.md", "personal");
    a.commit("migrated, and another choice");
    a.push();
    b.pull();
    b.hidden("after the pull");
    let said = b.migrate();
    assert_eq!(
        b.read("shifts/night/receipts/03-three-ef56.md"),
        "mine\n",
        "{said}"
    );
    b.hidden("once the clone migrated");
    // A line the team takes out later is not put back.
    let text = b
        .read(".gitignore")
        .replace("/shifts/*/inbox/messages.md\n", "");
    b.file(".gitignore", &text);
    let again = b.migrate();
    assert!(again.contains("nothing to do"), "{again}");
    assert_eq!(b.read(".gitignore"), text);
}
