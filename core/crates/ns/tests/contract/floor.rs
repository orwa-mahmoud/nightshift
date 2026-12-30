//! What a timeline tells of a shift besides its moments, on a shift folder that real `ns` processes
//! wrote: stand-in agents run the hooks their host would, build, and vote. It reads the same while
//! the shift runs, as it is followed, and once it is filed.

use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use nightshift_application::project::site::Site;
use nightshift_application::system::app_store::{AppStore, Records};
use nightshift_domain::base64;
use serde_json::{json, Value};

use crate::app_start::CODEX_COPY;
use crate::competition::{ns_with, shift_with};
use crate::support::{copy_tree, plugin_root, symlink, Fixture};

/// A stand-in `codex`: it says what is left of its account in its conversation's record, runs the
/// hook its host runs after a tool call, and commits what it built.
const CODEX: &str = r#"#!/bin/sh
[ "$1" = exec ] || exit 0
used=$(cat "$HOME/used"); echo $((used + 12)) > "$HOME/used"
record="$HOME/record-$$.jsonl"
at=$(date -u +%Y-%m-%dT%H:%M:%S.000Z)
echo '{"timestamp":"'$at'","type":"event_msg","payload":{"type":"token_count","info":null,"rate_limits":{"limit_id":"codex","primary":{"used_percent":'$used'.0,"window_minutes":300,"resets_at":4000000000},"plan_type":"plus"}}}' > "$record"
say='{"session_id":"session-id-'$$'","tool_name":"Bash","tool_input":{"command":"true"},"transcript_path":"'$record'","cwd":"'$PWD'"}'
# The guard before a call takes the conversation for the shift's own, and the pulse follows the call.
for hook in hardhat pulse; do echo "$say" | "$NS_BIN" hook codex $hook > /dev/null 2>> "$HOME/hook.log"; done
echo $$ > made.txt
git add made.txt && git -c user.name=B -c user.email=b@example.invalid commit -q -m made
# One that ends while it is being started is taken for one that could not start.
sleep 4
"#;

const ITEMS: &str = r#"- [ ] **1. Speed up the export.** <!-- id: aa11 -->
  - Candidates: 2
    - codex as "Ada" (k3x9)
    - codex
  - Judge: votes; votes; votes
  - Judging: majority vote
  - Verify: `true`
"#;

fn env(f: &Fixture) -> Vec<(&'static str, String)> {
    let bin = f.project.join(".home/bin");
    let path = std::env::var("PATH").unwrap_or_default();
    vec![
        ("PATH", format!("{}:{path}", bin.display())),
        ("NS_BIN", env!("CARGO_BIN_EXE_ns").to_owned()),
        ("CODEX_API_KEY", String::new()),
        ("NIGHTSHIFT_WORKER_SETTLE_SECONDS", "1".to_owned()),
        (
            "CODEX_HOME",
            f.project.join(".home/.codex").display().to_string(),
        ),
    ]
}

fn ns(f: &Fixture, args: &[&str]) -> String {
    let (out, err, code) = ns_with(f, args, &env(f));
    assert_eq!(code, 0, "{args:?}: {out}{err}");
    out
}

fn wait_for(f: &Fixture, ready: impl Fn(&str) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let shown = ns(f, &["competition", "show", "--item", "aa11"]);
        if ready(&shown) {
            return;
        }
        let hook =
            crate::support::read_record(f.project.join(".home/hook.log")).unwrap_or_default();
        assert!(Instant::now() < deadline, "still: {shown}\n{hook}");
        std::thread::sleep(Duration::from_millis(150));
    }
}

fn timeline(f: &Fixture, id: &str) -> Value {
    let told =
        nightshift_application::app::timeline::counted(&f.project, id).expect("the timeline reads");
    nightshift_http::timeline_json("p1", told)
}

/// The timeline once every agent's end is in it: a process is gone a moment before its end is
/// written.
fn ended_timeline(f: &Fixture, id: &str) -> Value {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let told = timeline(f, id);
        let seats = told["seats"].as_array().expect("its seats");
        if seats.iter().all(|s| !s["to"].is_null()) {
            return told;
        }
        assert!(Instant::now() < deadline, "still at work: {seats:#?}");
        std::thread::sleep(Duration::from_millis(150));
    }
}

fn records(f: &Fixture, id: &str) -> Vec<Value> {
    let told = timeline(f, id);
    told["records"].as_array().expect("its records").clone()
}

fn put(path: &PathBuf, text: &str) {
    fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
    crate::support::write_record(path, text).expect("written");
}

#[test]
fn a_shifts_ballots_and_allowances_read_the_same_while_it_runs_and_once_it_is_filed() {
    let votes = crate::voting::VOTES.replace("$NS_BIN", env!("CARGO_BIN_EXE_ns"));
    let f = shift_with("floor-records", ITEMS, &[("votes", &votes)]);
    let home = f.project.join(".home");
    put(&home.join("bin/codex"), CODEX);
    fs::set_permissions(home.join("bin/codex"), fs::Permissions::from_mode(0o755)).expect("runs");
    put(&home.join("used"), "20\n");
    let copy = home.join(CODEX_COPY);
    copy_tree(&plugin_root(), &copy, &|_| false);
    fs::create_dir_all(copy.join("bin")).expect("the core's folder");
    symlink(env!("CARGO_BIN_EXE_ns").as_ref(), &copy.join("bin/ns"));
    let enabled = "[plugins.\"nightshift@nightshift\"]\nenabled = true\n";
    put(&home.join(".codex/config.toml"), enabled);
    let claims = json!({ "https://api.openai.com/auth": { "chatgpt_user_id": "person-id" } });
    let token = format!("x.{}.x", base64::encode(claims.to_string().as_bytes()));
    let signed_in = json!({ "auth_mode": "chatgpt", "tokens": { "account_id": "workspace-id", "id_token": token } });
    put(&home.join(".codex/auth.json"), &signed_in.to_string());
    crate::support::write_record(f.project.join("choices"), "1 2\n2 1\n3 2\n")
        .expect("the choices");
    let ada = json!({ "id": "k3x9", "createdAt": "2026-12-13T08:00:00.000Z", "name": "Ada" });
    AppStore::open(&home.join(".config/nightshift/app"))
        .and_then(|store| store.put(Records::Characters, "k3x9", &ada.to_string()))
        .expect("the character is kept");

    ns(&f, &["competition", "start", "--item", "aa11"]);
    wait_for(&f, |shown| {
        let offered = shown.lines().find_map(|l| l.strip_prefix("examined "));
        !shown.contains(" running on ") && offered.is_some_and(|l| l.contains("2="))
    });
    let early = records(&f, "night");
    ns(&f, &["competition", "start", "--item", "aa11", "--judges"]);
    // The last vote decides, and the Judge that gave it ends a moment later.
    wait_for(&f, |shown| {
        shown.contains("verdict chosen Candidate 2") && !shown.contains(" running on ")
    });
    let live = ended_timeline(&f, "night");
    let all = records(&f, "night");
    assert_eq!(all[..early.len()], early, "what was told stays as it was");
    let ballots = all.iter().filter(|r| r["step"]["kind"] == "ballot");
    // The Judges vote at the same time, so their ballots come in any order.
    let mut judges: Vec<_> = ballots.map(|r| r["number"].as_u64()).collect();
    judges.sort_unstable();
    assert_eq!(judges, [Some(1), Some(2), Some(3)]);

    // Each agent's host spoke in that agent's own folder, and both agents share one account.
    let said: Vec<&Value> = all.iter().filter(|r| r["kind"] == "allowance").collect();
    let who = |r: &Value| (r["role"].clone(), r["number"].clone(), r["itemId"].clone());
    let mut speakers: Vec<_> = said.iter().map(|r| who(r).1.as_u64()).collect();
    speakers.sort_unstable();
    assert_eq!(speakers, [Some(1), Some(2)], "{said:#?}");
    let reading = &said[0]["reading"];
    assert_eq!(said[0]["role"], "builder");
    assert_eq!(reading["host"], "codex");
    assert_eq!(reading["window"], "five-hour");
    assert_eq!(reading["remainingPercent"], 80.0);
    assert_eq!(reading["resetsAt"], "2096-10-02T07:06:40+00:00");
    assert!(reading["account"].is_string());
    assert_eq!(reading["account"], said[1]["reading"]["account"]);
    let text = live.to_string();
    for private in ["person-id", "workspace-id", "session-id-", "record-"] {
        assert!(!text.contains(private), "{private} is in {text}");
    }
    let named: Vec<&Value> = live["seats"]
        .as_array()
        .expect("its seats")
        .iter()
        .collect();
    assert_eq!(
        named[0]["character"],
        json!({ "id": "k3x9", "name": "Ada" })
    );
    assert_eq!(named[1]["character"], Value::Null);

    let site = Site::open(&f.project, Some("night".into())).expect("the site opens");
    assert!(nightshift_application::shift::shift_end::end(
        &site,
        "the test is done"
    ));
    let archive = ["archive-receipts", "--shift", "night", "--carry-forward"];
    ns(&f, &archive);
    let shifts = nightshift_application::app::shifts::all(&f.project).expect("the shifts");
    let filed = shifts
        .iter()
        .find(|r| r.archive.is_some() && r.parent_id.is_none())
        .expect("the filed shift");
    let filed = timeline(&f, &filed.id);
    assert_eq!(filed["records"], live["records"]);
    assert_eq!(filed["seats"], live["seats"]);
}
