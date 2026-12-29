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

/// The list whose contract is at `rel`, as one text.
fn whole_list(f: &Fixture, rel: &str) -> String {
    crate::support::read_record(f.project.join(".nightshift").join(rel)).expect("the list reads")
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
    for kept in ["rules.json", "run/last-rules-run.json"] {
        f.file(
            &format!("runs/night/{kept}"),
            &layout_3_rules("name", "archive"),
        );
    }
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
        read(&f, "shifts/night/agents/builder-ab12/runtime/agent"),
        "parent=night\nitem=ab12\n"
    );
    assert!(there(&f, "shifts/night/agents/review-ab12/runtime/agent"));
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
        read(&f, "shifts/night/agents/builder2-cd34/runtime/agent"),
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
    for kept in ["rules.json", "runtime/last-rules-shift.json"] {
        let copy: serde_json::Value =
            serde_json::from_str(&read(f, &format!("shifts/night/{kept}")))
                .expect("the copy reads");
        assert_eq!(copy["agents"]["builder"]["host"], "cursor", "{kept}");
    }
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
        f.file(
            &format!("{root}/{group}/runs/{name}/helpers/helper-ab12/run/helper"),
            "parent=night\nitem=ab12\n",
        );
        for runtime in ["run", "helpers/helper-ab12/run"] {
            f.file(
                &format!("{root}/{group}/runs/{name}/{runtime}/last-rules-run.json"),
                "{}\n",
            );
        }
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
        there(&f, "filed/2026-12-04/runs/a/contract.md")
            && there(&f, "filed/2026-12-04/runs/b/contract.md"),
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
    assert!(again.contains("Nothing was changed"), "{again}");
}

#[test]
fn a_filed_list_gives_its_decisions_files_at_the_shifts_new_place() {
    let f = Fixture::new("l4-filed-list");
    filed(&f, "filed");
    f.file(
        "filed/2026-12-01/runs/night/inbox/parking-lot.md",
        "# Parking lot\n\n---\n\n- Keep the name? · see [the receipt](../receipts/01-one-ab12.md) · answered by Ada: yes\n",
    );
    let (out, err, code) = ns(&f, &["migrate-state", "--apply"]);
    assert_eq!(code, 0, "{out}{err}");
    let decisions: Vec<(String, Vec<u8>)> = files(&f.project.join(".nightshift"))
        .into_iter()
        .filter(|(rel, _)| rel.contains("/inbox/decisions/"))
        .collect();
    let [(rel, text)] = decisions.as_slice() else {
        panic!("one decision, one file: {decisions:?}: {out}");
    };
    let name = rel
        .strip_prefix("filed/night/inbox/decisions/")
        .expect("beside the shift's other records");
    let text = String::from_utf8_lossy(text);
    for held in [
        "shift: night\n",
        "created: 2026-12-01\n",
        "by: Ada\n",
        "(../../receipts/01-one-ab12.md)",
    ] {
        assert!(text.contains(held), "{held} in {text}");
    }
    let page = read(&f, "filed/night/inbox/parking-lot.md");
    assert!(page.contains(&format!("(decisions/{name})")), "{page}");
    let (again, err, code) = ns(&f, &["migrate-state", "--apply"]);
    assert_eq!(code, 0, "{again}{err}");
    assert!(again.contains("Nothing was changed"), "{again}");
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
    for carried in [
        "agents/builder-ab12/runtime/agent",
        "agents/builder-ab12/runtime/last-rules-shift.json",
        "runtime/last-rules-shift.json",
    ] {
        assert!(
            there(&f, &format!("archive/2026-12-02/{carried}")),
            "{carried}: {out}"
        );
    }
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
    assert!(there(&f, "archive/2026-12-01/runs/night/contract.md"));
    assert!(whole_list(&f, "archive/night/contract.md").starts_with("# Punch List — Night\n"));
}

/// Waiting plans as layout 3 kept them, with a record, a thread written at the plan's revision,
/// a thread about something else, a draft, and a plan a live shift started from unchanged.
fn waiting(f: &Fixture) {
    f.file("state-version", "3\n");
    f.file("rules.json", &layout_3_rules("name", "archive"));
    let plan = "# Punch List — Export\n\n## Items\n\n- [ ] **1. Write it.**\n";
    f.file("staging/plans/export.md", plan);
    let revision = nightshift_application::planning::plan_record::revision(plan);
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
    assert!(read(&f, "plans/export/contract.md").starts_with("# Punch List — Export"));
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
        "shifts/night/contract.md",
        "shifts/night/items/02-two-cd34.md",
        "shifts/night/README.md",
        "shifts/night/receipts/02-two-cd34.md",
        "shifts/night/plan-record.md",
        "shifts/night/.plan-id",
        "plans/export/contract.md",
        "archive/night/contract.md",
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
    assert!(out.starts_with("run r123\n"), "{out}{err}");
}

/// What a run of the command lists, its verdict line left out.
fn listed(out: &str) -> Vec<&str> {
    out.lines().filter(|l| l.starts_with("  ")).collect()
}

/// `git init` in the project, so its ignore rules are read.
fn in_git(f: &Fixture) {
    let init = Command::new("git")
        .arg("-C")
        .arg(&f.project)
        .args(["init", "-q"])
        .status()
        .expect("git runs");
    assert!(init.success());
}

#[test]
fn words_of_a_live_shift_stay_words_and_the_preview_is_what_apply_does() {
    let today = crate::support::today();
    for name in [today.as_str(), "night"] {
        let f = Fixture::new("l4-words");
        f.file("state-version", "3\n");
        f.file("rules.json", &layout_3_rules("name", "archive"));
        let list = "# Punch List — Night\n\nNever block the run waiting for usage or evidence.\n\n## Items\n\n- [ ] **1. Make the app run in one command.** <!-- id: ab12 -->\n  - `npm run dev`, then read `run/evidence/a.txt`.\n";
        let snags = "# Snags\n\n- The second run failed under usage limits.\n";
        f.file(&format!("runs/{name}/punch-list.md"), list);
        f.file(&format!("runs/{name}/inbox/snag-log.md"), snags);
        f.file(&format!("runs/{name}/run/evidence/a.txt"), "proof\n");
        f.file(&format!("runs/{name}/run/usage/segments.tsv"), "1\n");

        let (preview, err, code) = ns(&f, &["migrate-state"]);
        assert_eq!(code, 0, "{preview}{err}");
        let (applied, err, code) = ns(&f, &["migrate-state", "--apply"]);
        assert_eq!(code, 0, "{applied}{err}");
        assert_eq!(listed(&preview), listed(&applied), "{name}");
        assert_eq!(
            whole_list(&f, &format!("shifts/{name}/contract.md")),
            list.replace("run/evidence/a.txt", "runtime/evidence/a.txt"),
            "only the real path changes"
        );
        let files = f
            .project
            .join(format!(".nightshift/shifts/{name}/inbox/snags"));
        let files: Vec<String> = std::fs::read_dir(files)
            .expect("the snag has a file")
            .map(|e| crate::support::read_record(e.expect("an entry").path()).expect("it reads"))
            .collect();
        assert_eq!(files.len(), 1, "{files:?}");
        assert!(
            files[0].contains("# The second run failed under usage limits.\n"),
            "{files:?}"
        );
        let paths = preview.lines().filter(|l| l.starts_with("  path"));
        assert_eq!(paths.count(), 1, "{preview}");
    }
}

#[test]
fn a_waiting_plans_empty_folder_takes_the_plan() {
    let f = Fixture::new("l4-empty-plan");
    waiting(&f);
    fs::create_dir_all(f.project.join(".nightshift/plans/export")).expect("a folder");
    let (out, err, code) = ns(&f, &["migrate-state", "--apply"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(read(&f, "plans/export/contract.md").starts_with("# Punch List — Export"));
    assert!(there(&f, "plans/export/plan-record.md"), "{out}");
}

#[test]
fn private_files_stay_private_wherever_the_migration_leaves_them() {
    let f = Fixture::new("l4-private");
    live_shift(&f);
    filed(&f, "archive");
    for shift in ["a", "b"] {
        f.file(
            &format!("archive/2026-12-04/runs/{shift}/run/shift-log.md"),
            "- mine\n",
        );
        f.file(
            &format!("archive/2026-12-04/runs/{shift}/helpers/helper-ab12/run/helper"),
            "item=ab12\n",
        );
    }
    f.file("runs/night/receipts/secret [1].log", "mine\n");
    f.file("runs/night/inbox/messages.md", "# Mine\n");
    f.file(
        ".gitignore",
        "/runs/*/run/\n/archive/*/runs/*/run/\n/archive/*/runs/*/helpers/\n/runs/night/receipts/secret*\n",
    );
    // A rule of the project's own file names a place inside the records too.
    fs::write(
        f.project.join(".gitignore"),
        ".nightshift/runs/*/helpers/*/run/\n.nightshift/runs/night/inbox/messages.md\n",
    )
    .expect("the project's rules are written");
    in_git(&f);
    let was_private = [
        "archive/2026-12-04/runs/a/run/shift-log.md",
        "runs/night/inbox/messages.md",
        "runs/night/helpers/helper-ab12/run/helper",
    ];
    for rel in was_private {
        assert!(ignored(&f.project, rel), "{rel} is private to begin with");
    }
    let (out, err, code) = ns(&f, &["migrate-state", "--apply"]);
    assert_eq!(code, 0, "{out}{err}");
    for private in [
        "archive/2026-12-04/runs/a/run/shift-log.md",
        "archive/2026-12-04/runs/b/helpers/helper-ab12/run/helper",
        "archive/night-aaaa11/runtime/evidence/p.txt",
        "shifts/night/runtime/shift-log.md",
        "shifts/night/receipts/secret [1].log",
        "shifts/night/inbox/messages.md",
        "shifts/night/agents/builder-ab12/runtime/worker-output.log",
    ] {
        assert!(there(&f, private), "{private} is there: {out}");
        assert!(
            ignored(&f.project, private),
            "{private} stays private: {out}\n{}",
            read(&f, ".gitignore")
        );
    }
    assert!(!ignored(&f.project, "shifts/night/contract.md"));
    assert!(!ignored(
        &f.project,
        "archive/2026-12-04/runs/a/punch-list.md"
    ));
    let (again, _, _) = ns(&f, &["migrate-state", "--apply"]);
    assert!(again.contains("Nothing was changed"), "{again}");
}

#[test]
fn the_shifts_of_one_group_are_told_apart_by_their_identities() {
    let f = Fixture::new("l4-groups");
    f.file("state-version", "3\n");
    f.file("rules.json", &layout_3_rules("name", "archive"));
    let shift = |group: &str, name: &str, id: &str| {
        let at = format!("archive/{group}/runs/{name}");
        f.file(
            &format!("{at}/punch-list.md"),
            &format!("# Punch List — {name}\n"),
        );
        f.file(
            &format!("{at}/receipts/01-one-ab12.md"),
            "# 1. One\n\n[log](../run/shift-log.md) [all](../../../../history-index.md)\n",
        );
        f.file(&format!("{at}/run/shift-log.md"), "- ran\n");
        if !id.is_empty() {
            f.file(&format!("{at}/.shift-id"), &format!("{id}\n"));
        }
    };
    // One shift, and what Finder leaves in every folder it opens.
    shift("2026-12-01", "day", "");
    f.file("archive/2026-12-01/.shift-id", "aaaa1111\n");
    for dir in ["", "runs/", "runs/day/"] {
        f.file(&format!("archive/2026-12-01/{dir}.DS_Store"), dir);
    }
    // Two shifts with identities of their own, and a record of neither.
    shift("2026-12-02", "dusk", "bbbb2222");
    shift("2026-12-02", "dawn", "cccc3333");
    f.file("archive/2026-12-02/notes.md", "# Notes\n");
    // Two shifts, one named by the group's identity.
    shift("2026-12-03", "noon", "dddd4444");
    shift("2026-12-03", "tea", "");
    f.file("archive/2026-12-03/.shift-id", "eeee5555\n");
    // Two that nothing tells apart.
    shift("2026-12-04", "a", "");
    shift("2026-12-04", "b", "ffff6666");
    f.file(
        "archive/history-index.md",
        "# History\n\n[day](2026-12-01/runs/day/receipts/01-one-ab12.md) [dusk](2026-12-02/runs/dusk/receipts/01-one-ab12.md) [a](2026-12-04/runs/a/receipts/01-one-ab12.md)\n",
    );
    let (out, err, code) = ns(&f, &["migrate-state", "--apply"]);
    assert_eq!(code, 0, "{out}{err}");
    for (name, id) in [
        ("day", "aaaa1111\n"),
        ("dusk", "bbbb2222\n"),
        ("dawn", "cccc3333\n"),
        ("noon", "dddd4444\n"),
        ("tea", "eeee5555\n"),
    ] {
        assert_eq!(read(&f, &format!("archive/{name}/.shift-id")), id, "{name}");
        assert!(there(&f, &format!("archive/{name}/runtime/shift-log.md")));
        assert_eq!(
            read(&f, &format!("archive/{name}/receipts/01-one-ab12.md")),
            "# 1. One\n\n[log](../runtime/shift-log.md) [all](../../history-index.md)\n"
        );
    }
    for gone in ["archive/2026-12-01", "archive/2026-12-03"] {
        assert!(!there(&f, gone), "{gone} is left empty and goes: {out}");
    }
    let finder: Vec<String> = files(&f.project.join(".nightshift/archive/day"))
        .into_iter()
        .filter(|(p, _)| p.starts_with(".DS_Store"))
        .map(|(_, bytes)| String::from_utf8_lossy(&bytes).into_owned())
        .collect();
    assert_eq!(finder.len(), 3, "no file is dropped: {finder:?}");
    assert_eq!(read(&f, "archive/2026-12-02/notes.md"), "# Notes\n");
    assert!(!there(&f, "archive/2026-12-02/runs"));
    assert!(out.contains("archive/2026-12-02 keeps notes.md"), "{out}");
    assert!(out.contains("archive/2026-12-04 stays as filed"), "{out}");
    assert!(there(&f, "archive/2026-12-04/runs/a/run/shift-log.md"));
    assert_eq!(
        read(&f, "archive/history-index.md"),
        "# History\n\n[day](day/receipts/01-one-ab12.md) [dusk](dusk/receipts/01-one-ab12.md) [a](2026-12-04/runs/a/receipts/01-one-ab12.md)\n"
    );

    // Retention finds the receipts of the group that stays, as it does every other shift's.
    let (held, err, code) = ns(&f, &["retain-history", "--json"]);
    assert_eq!(code, 0, "{held}{err}");
    assert!(
        held.contains("\"category\":\"receipts\",\"items\":7,"),
        "one receipt of each shift, the two of the group included: {held}"
    );
    assert!(held.contains("\"skipped\":[]"), "{held}");
    let (again, _, _) = ns(&f, &["migrate-state", "--apply"]);
    assert!(again.contains("Nothing was changed"), "{again}");
}

#[test]
fn evidence_and_projects_saved_in_records_are_left_as_found() {
    let f = Fixture::new("l4-evidence");
    live_shift(&f);
    let saved = |at: &str| {
        f.file(
            &format!("{at}/rules.json"),
            &layout_3_rules("name", "archive"),
        );
        f.file(&format!("{at}/state-version"), "3\n");
        f.file(
            &format!("{at}/runs/old/run/shift-policy.json"),
            "{\"workers\": {}, \"agents\": {\"x\": 1}}\n",
        );
        f.file(
            &format!("{at}/runs/old/run/worker-result"),
            "output=runs/night/run/shift-log.md\n",
        );
        f.file(
            &format!("{at}/runs/old/README.md"),
            "# Old\n\n[log](run/shift-log.md) [the night](../../../../../run/shift-log.md)\n",
        );
        f.file(&format!("{at}/runs/old/run/shift-log.md"), "- old\n");
    };
    let places = [
        (
            "runs/night/receipts/01-one-ab12/sample",
            "shifts/night/receipts/01-one-ab12/sample",
        ),
        (
            "runs/night/run/evidence/sample",
            "shifts/night/runtime/evidence/sample",
        ),
        ("runs/night/work/sample", "shifts/night/work/sample"),
        (
            "runs/night/work/.nightshift",
            "shifts/night/work/.nightshift",
        ),
    ];
    for (at, _) in places {
        saved(at);
    }
    let state = f.project.join(".nightshift");
    let before: Vec<_> = places
        .iter()
        .map(|(at, _)| files(&state.join(at)))
        .collect();
    let (out, err, code) = ns(&f, &["migrate-state", "--apply"]);
    assert_eq!(code, 0, "{out}{err}");
    for ((_, now), was) in places.iter().zip(before) {
        assert_eq!(files(&state.join(now)), was, "{now} is as it was found");
    }
    assert!(
        out.contains("receipts/01-one-ab12/sample/runs/old/README.md is evidence and stays"),
        "a link of it that no longer opens is named: {out}"
    );
    settings_carry_over(&f);
}

#[test]
fn every_form_of_link_opens_after_the_move() {
    let f = Fixture::new("l4-links");
    live_shift(&f);
    f.file("runs/night/run/my log.txt", "log\n");
    f.file(
        "runs/night/receipts/03-three-ef56.md",
        "[a](../run/my%20log.txt) [b](<../run/my log.txt>) [c](../run/shift-log.md \"the log\") <a href=\"../run/my%20log.txt\">d</a> <img src='../run/evidence/a.txt'>\n\n[e]: <../run/my log.txt> 'e'\n",
    );
    #[cfg(unix)]
    {
        let at = f.project.join(".nightshift");
        std::os::unix::fs::symlink(
            "../run/shift-log.md",
            at.join("runs/night/receipts/log-link"),
        )
        .expect("the link is made");
        std::os::unix::fs::symlink(
            at.join("runs/night/run"),
            at.join("runs/night/receipts/whole-link"),
        )
        .expect("the link is made");
    }
    let (out, err, code) = ns(&f, &["migrate-state", "--apply"]);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(
        read(&f, "shifts/night/receipts/03-three-ef56.md"),
        "[a](../runtime/my%20log.txt) [b](<../runtime/my log.txt>) [c](../runtime/shift-log.md \"the log\") <a href=\"../runtime/my%20log.txt\">d</a> <img src='../runtime/evidence/a.txt'>\n\n[e]: <../runtime/my log.txt> 'e'\n"
    );
    #[cfg(unix)]
    {
        assert_eq!(read(&f, "shifts/night/receipts/log-link"), "- started\n");
        assert!(there(&f, "shifts/night/receipts/whole-link/shift-log.md"));
    }
}

#[test]
fn an_owner_who_keeps_merged_worktrees_still_does_after_the_move() {
    let f = Fixture::new("migrate-keeps-worktrees");
    f.file("state-version", "3\n");
    let rules = layout_3_rules("name", "archive").replace(
        "\"autoRemoveMergedWorktrees\": true",
        "\"autoRemoveMergedWorktrees\": false",
    );
    assert!(rules.contains("\"autoRemoveMergedWorktrees\": false"));
    f.file("rules.json", &rules);
    f.file(
        "runs/night/punch-list.md",
        "# Punch List — night\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n",
    );
    let (out, err, code) = ns(&f, &["migrate-state", "--apply"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(read(&f, "rules.json").contains("\"autoRemoveMergedWorktrees\": false"));
    let site =
        nightshift_application::project::site::Site::open(&f.project, Some("night".to_owned()))
            .expect("the site opens");
    assert_eq!(
        nightshift_application::checkout::worktree_cleanup::enabled(&site),
        Ok(false)
    );
}

/// Two shifts filed in one folder with nothing that tells them apart, linked to each other, to the
/// archive's index and from it.
fn two_in_one_folder(f: &Fixture) {
    f.file("state-version", "4\n");
    for (name, other) in [("a", "b"), ("b", "a")] {
        let at = format!("archive/2026-12-04/runs/{name}");
        f.file(&format!("{at}/punch-list.md"), "# Punch List\n");
        f.file(&format!("{at}/run/shift-log.md"), "- ran\n");
        f.file(
            &format!("{at}/receipts/01-one-ab12.md"),
            &format!("[log](../run/shift-log.md) [other](../../{other}/receipts/01-one-ab12.md) [all](../../../../history-index.md)\n"),
        );
    }
    f.file(
        "archive/history-index.md",
        "[a](2026-12-04/runs/a/receipts/01-one-ab12.md) [b](2026-12-04/runs/b/run/shift-log.md)\n",
    );
}

#[test]
fn two_shifts_of_one_folder_are_split_by_named_moves_and_every_link_still_opens() {
    let f = Fixture::new("l4-split");
    two_in_one_folder(&f);
    let (left, err, code) = ns(&f, &["migrate-state"]);
    assert_eq!(code, 0, "{left}{err}");
    assert!(left.contains("archive/2026-12-04 stays as filed"), "{left}");
    let split = [
        "migrate-state",
        "--move",
        "archive/2026-12-04/runs/a",
        "--to",
        "archive/a",
        "--move",
        ".nightshift/archive/2026-12-04/runs/b/",
        "--to",
        "archive/b",
    ];
    let (preview, err, code) = ns(&f, &split);
    assert_eq!(code, 0, "{preview}{err}");
    assert!(
        !there(&f, "archive/a"),
        "a preview moves nothing: {preview}"
    );

    let (out, err, code) = ns(&f, &[&split[..], &["--apply"]].concat());
    assert_eq!(code, 0, "{out}{err}");
    assert!(!there(&f, "archive/2026-12-04"), "it is left empty: {out}");
    // The next migration gives each folder its current names, and has nothing left to name.
    let (out, err, code) = ns(&f, &["migrate-state", "--apply"]);
    assert_eq!(code, 0, "{out}{err}");
    let (again, _, _) = ns(&f, &["migrate-state"]);
    assert!(again.contains("nothing to do"), "{again}");
    assert!(!again.contains("stays"), "{again}");
    for (name, other) in [("a", "b"), ("b", "a")] {
        assert_eq!(
            read(&f, &format!("archive/{name}/receipts/01-one-ab12.md")),
            format!("[log](../runtime/shift-log.md) [other](../../{other}/receipts/01-one-ab12.md) [all](../../history-index.md)\n")
        );
        assert!(there(&f, &format!("archive/{name}/runtime/shift-log.md")));
    }
    assert_eq!(
        read(&f, "archive/history-index.md"),
        "[a](a/receipts/01-one-ab12.md) [b](b/runtime/shift-log.md)\n"
    );
}

#[test]
fn a_named_move_never_replaces_a_record_or_takes_one_the_project_keeps_once() {
    let f = Fixture::new("l4-named-refused");
    two_in_one_folder(&f);
    f.file("archive/a/punch-list.md", "# Punch List — Another\n");
    f.file("rules.json", "{}\n");
    let before = files(&f.project.join(".nightshift"));
    for (from, to) in [
        ("archive/2026-12-04/runs/a", "archive/a"),
        ("archive/2026-12-04/runs/a", "archive/2026-12-04/runs/a/b"),
        ("archive/2026-12-04/runs/a", "staging/a"),
        ("archive/2026-12-04/runs/a", "archive/../../a"),
        ("archive/2026-12-04/runs/none", "archive/none"),
        ("rules.json", "archive/a/rules.json"),
        ("archive", "shifts/archive"),
    ] {
        let (out, err, code) = ns(
            &f,
            &["migrate-state", "--move", from, "--to", to, "--apply"],
        );
        assert_eq!(code, 1, "{from} to {to}: {out}{err}");
    }
    assert_eq!(files(&f.project.join(".nightshift")), before);
}
