//! `ns repair` finishes an archive that was cut short as the archive it was, and puts a damaged
//! record back only from a surviving copy that leaves no doubt. Diagnosis alone changes nothing,
//! nothing is lost or filed twice, and a live writer is never raced.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::support::{execute, tree, without_worker_marks, Fixture};

const DONE: &str = "# Punch List — night\n\n## Shift contract\n\nWork it.\n\n## Items\n\n\
- [x] **1. One.** <!-- id: aa11 -->\n\
- [x] **2. Two.** <!-- id: bb22 -->\n";
const DATE: &str = "2026-12-12";

/// A run that has ended with every item ticked, ready to be archived.
fn ended(name: &str) -> Fixture {
    let f = Fixture::new(name);
    f.file("state-version", "5\n");
    f.file("shifts/night/punch-list.md", DONE);
    f.file(
        "shifts/night/receipts/01-one-aa11.md",
        "# 1. One\n\nDone. See [shot](01-one-aa11/shot.txt).\n",
    );
    f.file("shifts/night/receipts/01-one-aa11/shot.txt", "a shot\n");
    f.file(
        "shifts/night/receipts/02-two-bb22.md",
        "# 2. Two\n\nDone.\n",
    );
    f.file(
        "shifts/night/runtime/shift-log.md",
        "# Shift Log\n- 01:00 shift started\n",
    );
    f.file(
        "shifts/night/inbox/snag-log.md",
        "# Snag Log\n\n---\n\n- a flake · fixed in abc123\n",
    );
    f.file(
        "shifts/night/runtime/.ended",
        "shiftId=abcdef0123456789\nshiftName=night\n",
    );
    f
}

fn ns(f: &Fixture, args: &[&str]) -> (String, String, i32) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .arg(args[0])
        .arg("--project")
        .arg(&f.project)
        .args(&args[1..])
        .current_dir(&f.project)
        .env("HOME", f.project.join(".home"))
        .env("XDG_CONFIG_HOME", f.project.join(".home/.config"))
        .env_remove("NIGHTSHIFT_SHIFT")
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR");
    without_worker_marks(&mut command);
    execute(command, None)
}

fn state(f: &Fixture) -> PathBuf {
    f.project.join(".nightshift")
}

/// `text` with the day a record was written and not the minute, which two archives need not share.
fn without_minutes(text: &str) -> String {
    text.split_inclusive('\n')
        .map(|line| match line.strip_prefix("created: ") {
            Some(at) => format!(
                "created: {}\n",
                at.split(' ').next().unwrap_or(at).trim_end()
            ),
            None => line.to_owned(),
        })
        .collect()
}

fn files(f: &Fixture) -> Vec<(String, String)> {
    let read = |text: String| without_minutes(&crate::support::snag_ids_read_as_one(&text));
    tree(&state(f), &f.project)
        .into_iter()
        .map(|(path, text)| (read(path), read(text)))
        .collect()
}

/// What a whole, uninterrupted archive of the fixture leaves: its tree, the folder it files
/// into, and the mark that folder carries for the shift.
struct Whole {
    tree: Vec<(String, String)>,
    dest: String,
    mark: String,
}

fn whole(name: &str) -> Whole {
    let f = ended(name);
    let (out, err, code) = ns(&f, &["archive-receipts", "--date", DATE]);
    assert_eq!(code, 0, "{out}{err}");
    let group = fs::read_dir(state(&f).join("archive"))
        .expect("the archive folder")
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .find(|n| {
            state(&f)
                .join("archive")
                .join(n)
                .join(".shift-id")
                .is_file()
        })
        .expect("the shift's folder in the archive");
    let tree = files(&f);
    assert!(
        !tree.iter().any(|(path, _)| path.contains("filing-")),
        "a finished archive leaves no note: {tree:?}"
    );
    let dest = format!("archive/{group}");
    let mark = crate::support::read_record(state(&f).join(&dest).join(".shift-id"))
        .expect("the folder's mark");
    Whole { tree, dest, mark }
}

/// Leave the fixture as an archive cut short would: its folder claimed and its note written, one
/// record already moved to the archive, one copied and still live, and the rest untouched.
fn cut_short(f: &Fixture, w: &Whole) {
    let dest = &w.dest;
    f.file(&format!("{dest}/.shift-id"), &w.mark);
    f.file(
        "runtime/filing-night.journal",
        &format!("run=night\nshift=abcdef0123456789\ndest={dest}\ndate={DATE}\ncarry=false\nstarted=2026-12-12 09:00 (UTC+04:00)\n"),
    );
    // The run's own page is the first thing an archive writes, from every record of the run.
    let site =
        nightshift_application::project::site::Site::open(&f.project, Some("night".to_owned()))
            .expect("the site opens");
    nightshift_application::shift::shift_page::write_page(&site).expect("the run page is written");
    let live = state(f).join("shifts/night/receipts");
    f.file(
        &format!("{dest}/receipts/01-one-aa11.md"),
        &crate::support::read_record(live.join("01-one-aa11.md")).expect("the receipt"),
    );
    fs::remove_file(live.join("01-one-aa11.md")).expect("the moved receipt leaves");
    f.file(&format!("{dest}/receipts/01-one-aa11/shot.txt"), "a shot\n");
}

#[test]
fn an_archive_cut_short_is_finished_as_the_same_archive_and_nothing_is_lost_or_filed_twice() {
    let w = whole("repair-whole");
    let (expected, dest) = (&w.tree, &w.dest);
    let f = ended("repair-resume");
    cut_short(&f, &w);
    let before = files(&f);

    // Looking changes nothing.
    let (out, err, code) = ns(&f, &["repair", "archive", "--check"]);
    assert_eq!(code, 4, "what is left is not filed yet: {out}{err}");
    assert!(
        out.contains(&format!(
            "ok archive of night to {dest} was cut short: 2 records are filed"
        )),
        "{out}"
    );
    assert!(
        out.contains("1 of those are already filed and read the same"),
        "{out}"
    );
    assert_eq!(files(&f), before);

    // The first try at finishing it fails on a write: nothing is lost, and the note stays. A file
    // stands where the archive's receipts folder was, which stops a write for any user, root too.
    let receipts = state(&f).join(dest).join("receipts");
    let aside = receipts.with_extension("aside");
    let locked = |on: bool| {
        if on {
            fs::rename(&receipts, &aside).expect("the folder is set aside");
            crate::support::write_record(&receipts, "").expect("a file stands in its place");
        } else {
            fs::remove_file(&receipts).expect("the file is taken away");
            fs::rename(&aside, &receipts).expect("the folder is put back");
        }
    };
    locked(true);
    let (out, _, code) = ns(&f, &["repair", "archive"]);
    locked(false);
    assert_eq!(code, 4, "a write that fails leaves it incomplete: {out}");
    assert!(
        out.contains("refuse archive of night did not finish"),
        "{out}"
    );
    assert!(state(&f).join("runtime/filing-night.journal").is_file());
    assert!(state(&f)
        .join("shifts/night/receipts/02-two-bb22.md")
        .is_file());

    // The second try finishes it: the same tree a whole archive leaves.
    let (out, err, code) = ns(&f, &["repair", "archive"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("ok archive of night is complete"), "{out}");
    assert_eq!(&files(&f), expected);

    // Once it has finished there is nothing to resume, and asking again changes nothing.
    let (out, _, code) = ns(&f, &["repair", "archive"]);
    assert_eq!(
        (out.trim(), code),
        ("ok archive nothing was interrupted; nothing changed", 0)
    );
    assert_eq!(&files(&f), expected);

    // The filed shift goes by the name it had; a misspelled one is never told all is well.
    let (out, _, code) = ns(&f, &["repair", "archive", "--shift", "night"]);
    assert_eq!(code, 0, "{out}");
    let (out, _, code) = ns(&f, &["repair", "archive", "--shift", "nihgt"]);
    assert_eq!(code, 2, "{out}");
    assert!(
        out.starts_with("refuse archive there is no shift named nihgt; shifts: "),
        "{out}"
    );
    assert_eq!(&files(&f), expected);
}

#[test]
fn a_record_that_differs_on_the_two_sides_is_kept_on_both() {
    let w = whole("repair-conflict-whole");
    let dest = &w.dest;
    let f = ended("repair-conflict");
    cut_short(&f, &w);
    // The live copy was edited after it had been copied.
    f.file(
        "shifts/night/receipts/01-one-aa11/shot.txt",
        "a later shot\n",
    );
    let (out, err, code) = ns(&f, &["repair", "archive"]);
    assert!(
        out.contains(
            "ok archive receipts/01-one-aa11/shot.txt differs between the two sides; both are kept"
        ),
        "{out}{err}"
    );
    let filed = state(&f).join(dest).join("receipts/01-one-aa11/shot.txt");
    assert_eq!(
        crate::support::read_record(filed).expect("the filed copy"),
        "a shot\n"
    );
    let all = files(&f);
    assert!(
        all.iter().any(|(_, text)| text == "a later shot\n"),
        "the later edit is still somewhere after exit {code}: {all:?}"
    );
}

#[test]
fn an_archive_is_never_resumed_under_a_live_writer_and_never_started_by_a_repair() {
    let w = whole("repair-live-whole");
    // No note: a repair starts nothing, even on a run that could be archived.
    let fresh = ended("repair-none");
    let before = files(&fresh);
    let (out, _, code) = ns(&fresh, &["repair", "archive"]);
    assert_eq!(
        (out.trim(), code),
        ("ok archive nothing was interrupted; nothing changed", 0)
    );
    assert_eq!(files(&fresh), before);

    for (marker, why) in [
        ("shifts/night/runtime/.shift-armed", "its shift is armed"),
        ("shifts/night/STOP", "a stop-work order stands on it"),
    ] {
        let f = ended(&format!("repair-live-{}", why.len()));
        cut_short(&f, &w);
        f.file(marker, "");
        let before = files(&f);
        let (out, _, code) = ns(&f, &["repair", "archive"]);
        assert_eq!(code, 2, "{out}");
        assert!(
            out.contains(&format!("refuse archive of night is not resumed: {why}")),
            "{out}"
        );
        assert_eq!(files(&f), before, "nothing moves under {why}");
    }
}

#[test]
fn an_archive_whose_run_folder_is_already_gone_only_has_its_note_cleared() {
    let w = whole("repair-gone-whole");
    let (expected, dest) = (&w.tree, &w.dest);
    let f = ended("repair-gone");
    let (_, _, code) = ns(&f, &["archive-receipts", "--date", DATE]);
    assert_eq!(code, 0);
    f.file(
        "runtime/filing-night.journal",
        &format!(
            "run=night\nshift=abcdef0123456789\ndest={dest}\ndate={DATE}\ncarry=false\nstarted=x\n"
        ),
    );
    let (out, _, code) = ns(&f, &["repair", "archive"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("ok archive of night had finished"), "{out}");
    assert_eq!(&files(&f), expected);
}

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .args(args)
        .current_dir(dir)
        .status()
        .expect("git")
        .success();
    assert!(ok, "git {args:?}");
}

/// A project whose records are in Git, with one committed record.
fn tracked(name: &str) -> (Fixture, PathBuf) {
    let f = Fixture::new(name);
    f.file("state-version", "5\n");
    f.file("shifts/night/punch-list.md", DONE);
    f.file(
        "shifts/night/inbox/snag-log.md",
        "# Snag Log\n\n---\n\n- first · open\n",
    );
    git(&f.project, &["init", "-q", "-b", "main"]);
    git(&f.project, &["add", "-A"]);
    git(&f.project, &["commit", "-q", "-m", "records"]);
    let file = state(&f).join("shifts/night/inbox/snag-log.md");
    (f, file)
}

const SNAGS: &str = ".nightshift/shifts/night/inbox/snag-log.md";

fn damaged_copies(file: &Path) -> Vec<PathBuf> {
    let name = file
        .file_name()
        .expect("a name")
        .to_string_lossy()
        .into_owned();
    fs::read_dir(file.parent().expect("a folder"))
        .expect("the folder")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with(&format!("{name}.damaged-")))
        })
        .collect()
}

#[test]
fn a_damaged_record_is_put_back_from_the_one_copy_that_survives_and_its_bytes_are_kept() {
    let (f, file) = tracked("repair-record");
    // A record that reads is left alone.
    let before = files(&f);
    let (out, _, code) = ns(&f, &["repair", "record", "--file", SNAGS]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("reads as text; nothing to repair"), "{out}");
    assert_eq!(files(&f), before);

    let broken: &[u8] = &[
        0xff, 0xfe, b'-', b' ', b'l', b'a', b't', b'e', b'r', 0x00, 0xc3,
    ];
    crate::support::write_record(&file, broken).expect("the damage");
    let (out, err, code) = ns(&f, &["repair", "record", "--file", SNAGS]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("is put back from commit "), "{out}");
    assert!(
        out.contains("anything written after that is only in the kept bytes"),
        "{out}"
    );
    assert_eq!(
        crate::support::read_record(&file).expect("the record reads again"),
        "# Snag Log\n\n---\n\n- first · open\n"
    );
    let kept = damaged_copies(&file);
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(fs::read(&kept[0]).expect("the kept bytes"), broken);
}

#[test]
fn surviving_copies_that_disagree_are_set_side_by_side_and_none_is_chosen() {
    let (f, file) = tracked("repair-choose");
    crate::support::write_record(&file, "# Snag Log\n\n---\n\n- first · fixed in abc123\n")
        .expect("a later edit");
    git(&f.project, &["add", "-A"]);
    let broken: &[u8] = &[0xff, 0x00, 0xfe];
    crate::support::write_record(&file, broken).expect("the damage");
    let (out, _, code) = ns(&f, &["repair", "record", "--file", SNAGS]);
    assert_eq!(code, 3, "the owner chooses: {out}");
    assert!(out.contains("disagree, so none was put back"), "{out}");
    assert_eq!(
        fs::read(&file).expect("the record"),
        broken,
        "nothing is put back"
    );
    let candidate = |n: u8| {
        crate::support::read_record(format!("{}.candidate-{n}", file.display()))
            .expect("a candidate")
    };
    assert_eq!(candidate(1), "# Snag Log\n\n---\n\n- first · open\n");
    assert_eq!(
        candidate(2),
        "# Snag Log\n\n---\n\n- first · fixed in abc123\n"
    );
    assert_eq!(damaged_copies(&file).len(), 1);
}

#[test]
fn a_record_with_no_surviving_copy_is_not_made_up_and_a_path_outside_the_records_is_refused() {
    let (f, _) = tracked("repair-absent");
    // A record that was never committed and is gone: nothing says what it held.
    let (out, _, code) = ns(
        &f,
        &[
            "repair",
            "record",
            "--file",
            ".nightshift/shifts/night/inbox/parking-lot.md",
        ],
    );
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("has no surviving copy in Git"), "{out}");
    assert!(
        out.contains("nothing is assumed about what it held"),
        "{out}"
    );
    assert!(!state(&f).join("shifts/night/inbox/parking-lot.md").exists());

    crate::support::write_record(f.project.join("notes.md"), [0xff_u8])
        .expect("a file of the project");
    let before = files(&f);
    for outside in ["notes.md", "../elsewhere.md", ".nightshift/../notes.md"] {
        let (out, _, code) = ns(&f, &["repair", "record", "--file", outside]);
        assert_eq!(code, 2, "{outside}: {out}");
    }
    assert_eq!(files(&f), before);
    assert_eq!(
        fs::read(f.project.join("notes.md")).expect("untouched"),
        [0xff_u8]
    );
}
