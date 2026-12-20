//! `ns migrate-state` carries a layout-3 project into layout 4: every live shift into `shifts/`
//! with its `runtime/` and `agents/` folders, its agents named for their roles and a competition's
//! records kept whole; every filed shift into its own archive folder, by the archive layout, with
//! same-name shifts kept apart and a mixed group left as it is; every waiting plan into a folder of
//! its own with its record and threads; the `workers` and `runs` settings under their current names
//! in every copy; the Git ignore lines; and every link. A second run changes nothing, and a run cut
//! short is finished by the next.

use std::fs;
use std::path::Path;
use std::process::Command;

use crate::support::{execute, plugin_root, Fixture};

const TEMPLATE: &str =
    include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json");

/// The project's rules as layout 3 wrote them: `workers` with a `helper` role and a custom agent,
/// `runs` naming shift folders, and `archive` naming its layout and root.
fn layout_3_rules(archive_layout: &str, archive_root: &str) -> String {
    let mut doc: serde_json::Value = serde_json::from_str(TEMPLATE).expect("the template reads");
    let map = doc.as_object_mut().expect("an object");
    map.remove("agents");
    map.remove("shifts");
    map.insert(
        "workers".into(),
        serde_json::json!({
            "coordinator": {"host": "codex", "model": "", "effort": "", "fallback": [], "waitMinutes": 30},
            "helper": {"host": "cursor", "model": "some-id", "effort": "high", "fallback": [{"host": "claude", "model": "", "effort": ""}]},
            "reviewer": {"host": "claude", "model": "", "effort": "", "fallback": []},
            "custom": {"local": {"command": "my-agent --task {prompt}"}}
        }),
    );
    map.insert("runs".into(), serde_json::json!({"layout": "name"}));
    let archive = map
        .get_mut("archive")
        .and_then(serde_json::Value::as_object_mut)
        .expect("the archive block");
    archive.insert("layout".into(), archive_layout.into());
    archive.insert("root".into(), archive_root.into());
    nightshift_domain::json::pretty(&doc) + "\n"
}

/// `ns` with `args` on the fixture's project.
fn ns(f: &Fixture, args: &[&str]) -> (String, String, i32) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
    command
        .args(args)
        .arg("--project")
        .arg(&f.project)
        .current_dir(&f.project)
        .env("NIGHTSHIFT_PLUGIN_ROOT", plugin_root())
        .env("HOME", f.project.join(".home"))
        .env("XDG_CONFIG_HOME", f.project.join(".home/.config"))
        .env("APPDATA", f.project.join(".home/AppData"))
        .env_remove("NIGHTSHIFT_SHIFT")
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CODEX_PROJECT_DIR");
    execute(command, None)
}

fn read(f: &Fixture, rel: &str) -> String {
    fs::read_to_string(f.project.join(".nightshift").join(rel))
        .unwrap_or_else(|e| panic!("{rel} reads: {e}"))
}

fn there(f: &Fixture, rel: &str) -> bool {
    fs::symlink_metadata(f.project.join(".nightshift").join(rel)).is_ok()
}

/// Every file under the state folder, with its bytes, by its path.
fn files(root: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for e in fs::read_dir(&dir).expect("the folder lists").flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                let rel = p
                    .strip_prefix(root)
                    .expect("inside")
                    .to_string_lossy()
                    .replace('\\', "/");
                out.push((rel, fs::read(&p).expect("the file reads")));
            }
        }
    }
    out.sort();
    out
}

/// A live layout-3 shift `night` with a Builder and a Reviewer of item ab12, a competition at
/// item cd34 whose second candidate was chosen, receipts that link into its runtime and agents,
/// and a project page that links to its decisions.
fn live_shift(f: &Fixture) {
    f.file("state-version", "3\n");
    f.file("rules.json", &layout_3_rules("name", "archive"));
    f.file(
        "runs/night/punch-list.md",
        "# Punch List — Night\n\n## Items\n\n- [x] **1. One.** <!-- id: ab12 -->\n- [ ] **2. Two.** <!-- id: cd34 -->\n",
    );
    f.file(
        "runs/night/README.md",
        "# Night\n\n- [the Builder's log](helpers/helper-ab12/run/worker-output.log)\n- [evidence](run/evidence/a.txt)\n",
    );
    f.file("runs/night/run/evidence/a.txt", "proof\n");
    f.file("runs/night/run/shift-log.md", "- started\n");
    f.file(
        "runs/night/run/shift-policy.json",
        "{\"workers\": {\"helper\": {\"host\": \"cursor\"}}}\n",
    );
    f.file("runs/night/rules.json", &layout_3_rules("name", "archive"));
    f.file(
        "runs/night/helpers/helper-ab12/run/helper",
        "parent=night\nitem=ab12\n",
    );
    f.file(
        "runs/night/helpers/helper-ab12/run/worker-output.log",
        "built\n",
    );
    let state = f
        .project
        .join(".nightshift")
        .to_string_lossy()
        .replace('\\', "/");
    f.file(
        "runs/night/helpers/helper-ab12/run/worker-result",
        &format!(
            "host=claude\noutput={state}/runs/night/helpers/helper-ab12/run/worker-output.log\n"
        ),
    );
    f.file(
        "runs/night/helpers/review-ab12/run/helper",
        "parent=night\nitem=ab12\nrole=review\n",
    );
    for lane in [1, 2] {
        f.file(
            &format!("runs/night/helpers/attempt{lane}-cd34/run/helper"),
            &format!("parent=night\nitem=cd34\nrole=attempt{lane}\nseat=claude\n"),
        );
        f.file(
            &format!("runs/night/helpers/attempt{lane}-cd34/run/shift-worktree"),
            &format!(
                "path=/w/night-attempt{lane}-cd34\nbranch=night-attempt{lane}-cd34\nbase=abc\n"
            ),
        );
    }
    f.file(
        "runs/night/receipts/02-two-cd34/attempts.md",
        "# Attempts at 2. Two\n\n| Attempt | Worked by | Run | Branch | Commits | Ended | Its account |\n| ---: | --- | --- | --- | ---: | --- | --- |\n| 1 | claude | night-attempt1-cd34 | night-attempt1-cd34 | 2 | ended | attempts/attempt-1.md |\n| 2 | claude | night-attempt2-cd34 | night-attempt2-cd34 | 1 | ended | attempts/attempt-2.md |\n\n### Verdict 1\n\n- take: 2\n- with: \n- by: coordinator\n- standing: chosen\n- at: 2026-12-13 10:00 (UTC+04:00)\n\nSmaller change.\n",
    );
    f.file(
        "runs/night/receipts/02-two-cd34/attempts/attempt-2.md",
        "what 2 built\n",
    );
    f.file(
        "runs/night/receipts/02-two-cd34.md",
        "# 2. Two\n\n[the candidates](02-two-cd34/attempts.md) · [the evidence](../run/evidence/a.txt) · [the Builder](../helpers/helper-ab12/run/worker-output.log)\n\n## Attempts\n\n[attempt 2](./02-two-cd34/attempts/attempt-2.md)\n",
    );
    f.file(
        "decisions.md",
        "# Decisions\n\n- [the night's log](runs/night/run/shift-log.md)\n",
    );
    f.file("inbox/decisions/keep.md", "# Keep\n");
    f.file(
        "runs/night/inbox/parking-lot.md",
        "# Parking lot\n\n- See [the project's](../../../inbox/decisions/keep.md).\n",
    );
}

#[test]
fn a_live_shift_moves_whole_with_its_agents_and_its_competition() {
    let f = Fixture::new("l4-live");
    live_shift(&f);
    let before = files(&f.project.join(".nightshift"));

    let (out, err, code) = ns(&f, &["migrate-state"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(
        out.contains("move      runs/night -> shifts/night"),
        "{out}"
    );
    assert_eq!(
        files(&f.project.join(".nightshift")),
        before,
        "a preview changes nothing"
    );

    let (out, err, code) = ns(&f, &["migrate-state", "--apply"]);
    assert_eq!(code, 0, "{out}{err}");
    for gone in ["runs", "shifts/night/run", "shifts/night/helpers"] {
        assert!(!there(&f, gone), "{gone} is gone: {out}");
    }
    assert_eq!(read(&f, "shifts/night/runtime/shift-log.md"), "- started\n");
    assert_eq!(
        read(&f, "shifts/night/agents/builder-ab12/runtime/helper"),
        "parent=night\nitem=ab12\n"
    );
    assert!(there(&f, "shifts/night/agents/review-ab12/runtime/helper"));
    let state = f
        .project
        .join(".nightshift")
        .to_string_lossy()
        .replace('\\', "/");
    assert_eq!(
        read(&f, "shifts/night/agents/builder-ab12/runtime/worker-result"),
        format!("host=claude\noutput={state}/shifts/night/agents/builder-ab12/runtime/worker-output.log\n"),
        "the agent's record names its log where it is now"
    );
    assert_eq!(
        read(&f, "shifts/night/agents/builder2-cd34/runtime/helper"),
        "parent=night\nitem=cd34\nrole=builder2\nseat=claude\n",
        "a candidate's Builder keeps its number"
    );
    let record = read(&f, "shifts/night/receipts/02-two-cd34/competition.md");
    assert!(
        record.starts_with("# Competition for 2. Two\n\n| Candidate | "),
        "the record opens in the current words: {record}"
    );
    assert!(
        record.contains("| 2 | claude | night-builder2-cd34 | night-attempt2-cd34 | 1 | ended | candidates/candidate-2.md |"),
        "the candidate names its Builder and keeps its branch: {record}"
    );
    assert!(record.contains("- take: 2"), "{record}");

    // The competition reads back: candidate 2 is the chosen one, on its own branch.
    let (shown, err, code) = ns(
        &f,
        &["competition", "show", "--item", "cd34", "--shift", "night"],
    );
    assert_eq!(code, 0, "{shown}{err}");
    for number in [1, 2] {
        let line = shown
            .lines()
            .find(|l| l.starts_with(&format!("candidate {number} ")))
            .unwrap_or_else(|| panic!("candidate {number} is listed: {shown}"));
        assert!(
            line.contains(&format!("branch night-attempt{number}-cd34,")),
            "candidate {number} opens its own branch: {line}"
        );
    }
    assert!(shown.contains("verdict chosen Candidate 2"), "{shown}");

    links_follow_the_moves(&f);
    settings_carry_over(&f);

    let after = files(&f.project.join(".nightshift"));
    let (again, err, code) = ns(&f, &["migrate-state", "--apply"]);
    assert_eq!(code, 0, "{again}{err}");
    assert!(
        again.contains("nothing to do"),
        "a second run changes nothing: {again}"
    );
    let (_, err, code) = ns(&f, &["migrate-state"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        files(&f.project.join(".nightshift")),
        after,
        "neither a second apply nor a preview writes a file"
    );
}

/// Every link of the migrated shift resolves at the new places.
fn links_follow_the_moves(f: &Fixture) {
    // Every link resolves at the new places.
    let page = read(f, "shifts/night/README.md");
    assert!(
        page.contains("(agents/builder-ab12/runtime/worker-output.log)"),
        "{page}"
    );
    assert!(page.contains("(runtime/evidence/a.txt)"), "{page}");
    let receipt = read(f, "shifts/night/receipts/02-two-cd34.md");
    assert!(receipt.contains("(../runtime/evidence/a.txt)"), "{receipt}");
    assert!(
        receipt.contains("(02-two-cd34/competition.md)"),
        "{receipt}"
    );
    assert!(
        receipt.contains("\n## Competition\n")
            && receipt.contains("(02-two-cd34/candidates/candidate-2.md)"),
        "the next verdict finds the section it writes: {receipt}"
    );
    assert_eq!(
        read(
            f,
            "shifts/night/receipts/02-two-cd34/candidates/candidate-2.md"
        ),
        "what 2 built\n"
    );
    assert!(
        read(f, "decisions.md").contains("(shifts/night/runtime/shift-log.md)"),
        "a page every shift shares follows the move"
    );
    assert!(
        read(f, "shifts/night/inbox/parking-lot.md").contains("(../../../inbox/decisions/keep.md)"),
        "a link to the project's inbox stays where it points"
    );
}

/// The settings sit under their current names, in the project's rules and every copy a shift
/// keeps.
fn settings_carry_over(f: &Fixture) {
    // Settings under their current names, in the project's rules and every copy a shift keeps.
    let rules: serde_json::Value =
        serde_json::from_str(&read(f, "rules.json")).expect("the rules read");
    assert!(rules.get("workers").is_none() && rules.get("runs").is_none());
    assert_eq!(rules["agents"]["builder"]["model"], "some-id");
    assert_eq!(rules["agents"]["builder"]["fallback"][0]["host"], "claude");
    assert_eq!(rules["agents"]["coordinator"]["waitMinutes"], 30);
    assert_eq!(
        rules["agents"]["custom"]["local"]["command"],
        "my-agent --task {prompt}"
    );
    assert_eq!(rules["shifts"]["layout"], "name");
    let copy: serde_json::Value =
        serde_json::from_str(&read(f, "shifts/night/rules.json")).expect("the copy reads");
    assert_eq!(copy["agents"]["builder"]["host"], "cursor");
    let policy: serde_json::Value =
        serde_json::from_str(&read(f, "shifts/night/runtime/shift-policy.json"))
            .expect("the policy reads");
    assert_eq!(policy["agents"]["builder"]["host"], "cursor");
}

#[test]
fn a_migrated_shift_reads_as_layout_4() {
    let f = Fixture::new("l4-reads");
    live_shift(&f);
    let (out, err, code) = ns(&f, &["migrate-state", "--apply"]);
    assert_eq!(code, 0, "{out}{err}");
    let (paths, err, code) = ns(&f, &["path", "--list"]);
    assert_eq!(code, 0, "{paths}{err}");
    assert!(!paths.contains("runs/"), "{paths}");
    let (verify, err, code) = ns(&f, &["verify"]);
    assert_eq!(code, 0, "{verify}{err}");
}

/// Filed layout-3 shifts under `root`: two filings of shifts named Night, one of Day, a group
/// with two shifts in it, a pre-layout-3 flat filing, and a history index that links to each.
fn filed(f: &Fixture, root: &str) {
    f.file("state-version", "3\n");
    f.file("rules.json", &layout_3_rules("name", root));
    for (group, name, id, title) in [
        ("2026-12-01", "night", "aaaa1111", "Night"),
        ("2026-12-02", "night", "bbbb2222", "Night"),
        ("2026-12-03", "day", "cccc3333", "Day"),
    ] {
        f.file(&format!("{root}/{group}/.shift-id"), &format!("{id}\n"));
        f.file(
            &format!("{root}/{group}/runs/{name}/punch-list.md"),
            &format!("# Punch List — {title}\n\n## Items\n\n- [x] **1. One.** <!-- id: ab12 -->\n"),
        );
        f.file(
            &format!("{root}/{group}/runs/{name}/receipts/01-one-ab12.md"),
            "# 1. One\n\n[proof](../run/evidence/p.txt) · [index](../../../../history-index.md) · [the Builder](../helpers/helper-ab12/run/worker-output.log)\n",
        );
        f.file(
            &format!("{root}/{group}/runs/{name}/run/evidence/p.txt"),
            "proof\n",
        );
        f.file(
            &format!("{root}/{group}/runs/{name}/helpers/helper-ab12/run/worker-output.log"),
            "built\n",
        );
    }
    f.file(
        &format!("{root}/2026-12-03/notes.md"),
        "# Notes about the day\n",
    );
    f.file(
        &format!("{root}/2026-12-04/runs/a/punch-list.md"),
        "# Punch List — A\n",
    );
    f.file(
        &format!("{root}/2026-12-04/runs/b/punch-list.md"),
        "# Punch List — B\n",
    );
    f.file(&format!("{root}/2026-10-01/.shift-id"), "dddd4444\n");
    f.file(
        &format!("{root}/2026-10-01/punch-list.md"),
        "# Punch List — Old\n",
    );
    f.file(&format!("{root}/2026-10-01/run/shift-log.md"), "- old\n");
    f.file(
        &format!("{root}/history-index.md"),
        "# History\n\n- [first night](2026-12-01/runs/night/receipts/01-one-ab12.md)\n- [second night](2026-12-02/runs/night/receipts/01-one-ab12.md)\n- [day](2026-12-03/runs/day/receipts/01-one-ab12.md)\n- [old log](2026-10-01/run/shift-log.md)\n",
    );
}

#[test]
fn filed_shifts_flatten_into_their_own_folders_by_the_archive_layout() {
    let f = Fixture::new("l4-filed");
    filed(&f, "filed");
    let (out, err, code) = ns(&f, &["migrate-state", "--apply"]);
    assert_eq!(code, 0, "{out}{err}");

    assert_eq!(read(&f, "filed/night/.shift-id"), "aaaa1111\n");
    assert_eq!(
        read(&f, "filed/night-shift-2/.shift-id"),
        "bbbb2222\n",
        "a second shift of the same name gets a folder of its own"
    );
    assert!(there(&f, "filed/night/runtime/evidence/p.txt"));
    assert!(there(
        &f,
        "filed/night/agents/builder-ab12/runtime/worker-output.log"
    ));
    assert_eq!(read(&f, "filed/day/notes.md"), "# Notes about the day\n");
    for gone in ["filed/2026-12-01", "filed/2026-12-02", "filed/2026-12-03"] {
        assert!(!there(&f, gone), "{gone} is left empty and removed: {out}");
    }
    assert!(
        there(&f, "filed/2026-12-04/runs/a/punch-list.md")
            && there(&f, "filed/2026-12-04/runs/b/punch-list.md"),
        "a group of two shifts stays as filed"
    );
    assert!(out.contains("filed/2026-12-04 stays as filed"), "{out}");
    assert!(
        there(&f, "filed/2026-10-01/runtime/shift-log.md"),
        "a flat filing stays flat, its runtime folder renamed"
    );

    let receipt = read(&f, "filed/night-shift-2/receipts/01-one-ab12.md");
    assert!(receipt.contains("(../runtime/evidence/p.txt)"), "{receipt}");
    assert!(receipt.contains("(../../history-index.md)"), "{receipt}");
    assert!(
        receipt.contains("(../agents/builder-ab12/runtime/worker-output.log)"),
        "{receipt}"
    );
    let index = read(&f, "filed/history-index.md");
    for link in [
        "(night/receipts/01-one-ab12.md)",
        "(night-shift-2/receipts/01-one-ab12.md)",
        "(day/receipts/01-one-ab12.md)",
        "(2026-10-01/runtime/shift-log.md)",
    ] {
        assert!(index.contains(link), "{link} in {index}");
    }

    let (again, err, code) = ns(&f, &["migrate-state", "--apply"]);
    assert_eq!(code, 0, "{again}{err}");
    assert!(again.contains("nothing to do"), "{again}");
}

#[test]
fn a_date_layout_flattens_each_filing_in_place() {
    let f = Fixture::new("l4-dated");
    filed(&f, "archive");
    f.file("rules.json", &layout_3_rules("date", "archive"));
    let (out, err, code) = ns(&f, &["migrate-state", "--apply"]);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(read(&f, "archive/2026-12-02/.shift-id"), "bbbb2222\n");
    assert!(there(&f, "archive/2026-12-02/receipts/01-one-ab12.md"));
    assert!(!there(&f, "archive/2026-12-02/runs"), "{out}");
    assert!(read(&f, "archive/history-index.md").contains("(2026-12-02/receipts/01-one-ab12.md)"));
}

#[test]
fn a_filing_of_a_shift_already_filed_elsewhere_stays_for_the_owner() {
    let f = Fixture::new("l4-twice");
    filed(&f, "archive");
    f.file("archive/night/.shift-id", "aaaa1111\n");
    f.file("archive/night/punch-list.md", "# Punch List — Night\n");
    let (out, err, code) = ns(&f, &["migrate-state", "--apply"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(
        out.contains("archive/2026-12-01 stays as filed")
            && out.contains("already filed for the same shift"),
        "{out}"
    );
    assert!(there(&f, "archive/2026-12-01/runs/night/punch-list.md"));
    assert_eq!(
        read(&f, "archive/night/punch-list.md"),
        "# Punch List — Night\n"
    );
}

/// Waiting plans as layout 3 kept them, with a record, a thread written at the plan's revision,
/// a thread about something else, a draft, and a plan a live shift started from unchanged.
fn waiting(f: &Fixture) {
    f.file("state-version", "3\n");
    f.file("rules.json", &layout_3_rules("name", "archive"));
    let plan = "# Punch List — Export\n\n## Items\n\n- [ ] **1. Write it.**\n";
    f.file("staging/plans/export.md", plan);
    let revision = nightshift_infra::plan_record::revision(plan);
    f.file(
        "staging/records/export.md",
        &format!("# Record — Export\n\n- proposed · Mina · 2026-12-01 10:00 (UTC+04:00) · revision {revision}\n"),
    );
    f.file(
        "staging/decisions/overwrite-or-skip.md",
        &format!("# Overwrite or skip\n\n- proposed · Mina · 2026-12-01 10:05 (UTC+04:00) · revision {revision}\n"),
    );
    f.file(
        "staging/decisions/elsewhere.md",
        "# Elsewhere\n\n- proposed · Mina · 2026-12-01 10:05 (UTC+04:00) · revision 000000000000.000000000000.000000000000\n",
    );
    f.file("staging/drafts/later.md", "# Later\n");
    let started = "# Punch List — Tidy\n\n## Items\n\n- [ ] **1. Tidy.**\n";
    f.file("staging/plans/tidy.md", started);
    f.file(
        "runs/tidy/punch-list.md",
        "# Punch List — Tidy\n\n## Items\n\n- [ ] **1. Tidy.** <!-- id: t1dy -->\n",
    );
}

#[test]
fn a_waiting_plan_gets_its_folder_and_a_started_one_makes_no_second_plan() {
    let f = Fixture::new("l4-plans");
    waiting(&f);
    let (out, err, code) = ns(&f, &["migrate-state", "--apply"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(read(&f, "plans/export/punch-list.md").starts_with("# Punch List — Export"));
    assert!(read(&f, "plans/export/plan-record.md").contains("- proposed · Mina"));
    assert!(read(&f, "plans/export/.plan-id").starts_with("id="));
    assert!(there(&f, "plans/export/decisions/overwrite-or-skip.md"));
    assert!(
        there(&f, "staging/decisions/elsewhere.md"),
        "a thread of no plan stays the project's"
    );
    assert!(
        there(&f, "staging/drafts/later.md"),
        "drafts are left alone"
    );
    assert!(
        !there(&f, "plans/tidy"),
        "a started plan waits no more: {out}"
    );
    assert!(there(&f, "staging/plans/tidy.md"));
    assert!(out.contains("staging/plans/tidy.md stays"), "{out}");

    let (again, err, code) = ns(&f, &["migrate-state", "--apply"]);
    assert_eq!(code, 0, "{again}{err}");
    assert!(again.contains("nothing to do"), "{again}");
    assert!(
        read(&f, "plans/export/.plan-id").starts_with("id="),
        "the identity is kept"
    );
}

#[test]
fn settings_that_disagree_are_named_and_left_as_they_are() {
    let f = Fixture::new("l4-conflict");
    live_shift(&f);
    let mut doc: serde_json::Value =
        serde_json::from_str(&layout_3_rules("name", "archive")).expect("reads");
    doc["agents"] = serde_json::json!({"coordinator": {"host": "claude"}});
    f.file(
        "rules.json",
        &(nightshift_domain::json::pretty(&doc) + "\n"),
    );
    let before = read(&f, "rules.json");
    let (out, err, code) = ns(&f, &["migrate-state", "--apply"]);
    assert_eq!(code, 5, "{out}{err}");
    assert!(out.contains("holds both workers and agents"), "{out}");
    assert_eq!(read(&f, "rules.json"), before, "nothing is overwritten");
    assert!(there(&f, "runs/night/punch-list.md"), "nothing moves");
}

/// The Git ignore rules a layout-3 Setup wrote for a team that shares its records.
const SHARED_3: &str = "/*\n!/.gitignore\n!/state-version\n!/rules.json\n!/staging/\n/staging/*\n!/staging/plans/\n!/staging/records/\n!/staging/decisions/\n!/runs/\n/runs/*/*\n!/runs/*/README.md\n!/runs/*/punch-list.md\n!/runs/*/receipts/\n/runs/*/receipts/*/\n!/runs/*/inbox/\n/runs/*/inbox/messages.md\n!/archive/\n/archive/history-index.md\n/archive/*/run/\n/archive/*/receipts/*/\n/archive/*/runs/*/run/\n/archive/*/runs/*/receipts/*/\n";

fn ignored(project: &Path, rel: &str) -> bool {
    Command::new("git")
        .arg("-C")
        .arg(project.join(".nightshift"))
        .args(["check-ignore", "-q", "--no-index", "--", rel])
        .status()
        .expect("git runs")
        .success()
}

#[test]
fn shared_ignore_rules_keep_the_same_records_private_at_their_new_places() {
    let f = Fixture::new("l4-shared");
    live_shift(&f);
    filed(&f, "archive");
    f.file("rules.json", &layout_3_rules("name", "archive"));
    f.file(
        "staging/plans/export.md",
        "# Punch List — Export\n\n## Items\n",
    );
    f.file(".gitignore", SHARED_3);
    let init = Command::new("git")
        .arg("-C")
        .arg(&f.project)
        .args(["init", "-q"])
        .status()
        .expect("git runs");
    assert!(init.success());
    let (out, err, code) = ns(&f, &["migrate-state", "--apply"]);
    assert_eq!(code, 0, "{out}{err}");
    for private in [
        "shifts/night/runtime/shift-log.md",
        "shifts/night/agents/builder-ab12/runtime/worker-output.log",
        "shifts/night/receipts/02-two-cd34/competition.md",
        "archive/night/runtime/evidence/p.txt",
        "archive/night/receipts/01-one-ab12/raw.log",
        "runtime/plan-room",
    ] {
        assert!(
            ignored(&f.project, private),
            "{private} stays private: {out}"
        );
    }
    for shared in [
        "shifts/night/punch-list.md",
        "shifts/night/README.md",
        "shifts/night/receipts/02-two-cd34.md",
        "shifts/night/plan-record.md",
        "shifts/night/.plan-id",
        "plans/export/punch-list.md",
        "archive/night/punch-list.md",
    ] {
        assert!(!ignored(&f.project, shared), "{shared} stays shared: {out}");
    }
}

#[cfg(unix)]
#[test]
fn an_apply_cut_short_is_finished_by_the_next() {
    use std::os::unix::fs::PermissionsExt;
    let whole = Fixture::new("l4-whole");
    let cut = Fixture::new("l4-cut");
    for f in [&whole, &cut] {
        live_shift(f);
        filed(f, "archive");
        f.file("rules.json", &layout_3_rules("name", "archive"));
    }
    let (out, err, code) = ns(&whole, &["migrate-state", "--apply"]);
    assert_eq!(code, 0, "{out}{err}");

    // The filed shifts cannot move while their archive folder takes no writes.
    let archive = cut.project.join(".nightshift/archive");
    fs::set_permissions(&archive, fs::Permissions::from_mode(0o555)).expect("read-only");
    let (out, err, code) = ns(&cut, &["migrate-state", "--apply"]);
    fs::set_permissions(&archive, fs::Permissions::from_mode(0o755)).expect("writable again");
    assert_eq!(code, 3, "{out}{err}");
    assert!(err.contains("run it again to finish"), "{err}");
    assert_eq!(
        read(&cut, "state-version"),
        "3\n",
        "the marker waits for the end"
    );

    let (out, err, code) = ns(&cut, &["migrate-state", "--apply"]);
    assert_eq!(code, 0, "{out}{err}");
    // Each project's records name its own folder; read both with that folder as one placeholder.
    let placed = |f: &Fixture| -> Vec<(String, Vec<u8>)> {
        let state = f.project.join(".nightshift");
        let own = state.to_string_lossy().replace('\\', "/");
        files(&state)
            .into_iter()
            .map(|(p, bytes)| {
                let text = String::from_utf8_lossy(&bytes).replace(&own, "<state>");
                (p, text.into_bytes())
            })
            .collect()
    };
    assert_eq!(
        placed(&cut),
        placed(&whole),
        "the finished project is the one a whole apply makes"
    );
}

#[test]
fn the_starts_of_a_schedule_move_with_their_records_unchanged() {
    let f = Fixture::new("migrate-starts");
    f.file("state-version", "3\n");
    f.file("rules.json", &layout_3_rules("name", "archive"));
    let start =
        "---\nid: r123\nschedule: abcd\nstarted: 2026-12-12T00:05:00Z\noutcome: done\n---\n";
    f.file("schedules/nightly-abcd.md", "---\nid: abcd\nscope: project\nname: Nightly\ncadence: daily\ntime: 04:05\nkind: plan\nplan: night\ncreated: 2026-12-12 09:00 (UTC+04:00)\n---\n# Nightly\n");
    f.file("schedules/runs/abcd/r123.md", start);

    // Until it is migrated the project's starts are read where they are.
    let (out, err, _) = ns(&f, &["schedule", "list", "--schedule", "abcd"]);
    assert!(out.starts_with("r123\tdone\t"), "{out}{err}");
    assert!(there(&f, "schedules/runs/abcd/r123.md"));

    let (out, err, code) = ns(&f, &["migrate-state", "--apply"]);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(read(&f, "schedules/starts/abcd/r123.md"), start);
    assert!(!there(&f, "schedules/runs"));
    let (out, err, _) = ns(&f, &["schedule", "show", "--start", "r123"]);
    assert!(out.starts_with("start r123\n"), "{out}{err}");
}
