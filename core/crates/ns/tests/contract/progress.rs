//! What counts as progress while the shift's one item stays open: each stop attempt of the
//! clock-out gate is told apart from the last by what the shift's agents did, wherever they work,
//! and by nothing the runtime wrote itself.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use nightshift_domain::repositories::{record_line, Repository};
use nightshift_infra::progress;
use nightshift_infra::shift_log;
use nightshift_infra::site::Site;
use nightshift_infra::watch;

use crate::support::{git_identity, native_hook, Fixture, HookCall};

const S1: &str = r#"{"session_id":"s1","stop_hook_active":false}"#;
const LIST: &str = "# Punch List — night\n\n## Items\n\n- [ ] **1. Fix it.** <!-- id: bb22 -->\n";
const RECEIPT: &str = "shifts/night/receipts/01-fix-it-bb22.md";
const LOG: &str = "shifts/night/runtime/shift-log.md";
const SNAGS: &str = "shifts/night/inbox/snag-log.md";
const LEDGER: &str = "shifts/night/runtime/evidence/findings.jsonl";
const BUILDER: &str = "shifts/night/agents/builder-bb22/runtime";
const NONCE: &str = "n1";

fn git(dir: &Path, args: &[&str]) -> String {
    git_identity();
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .expect("git runs");
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

fn commit(dir: &Path, what: &str) {
    git(dir, &["commit", "-q", "--allow-empty", "-m", what]);
}

/// An armed shift with one open item, whose work target is `repo`, a repository beside its
/// records.
struct Shift {
    f: Fixture,
    repo: PathBuf,
}

impl Shift {
    fn new(name: &str) -> Self {
        Self::with(
            name,
            r#"{"clockOutMessage":"DO NOT STOP.","stallMax":0,"stallWarnEvery":9}"#,
        )
    }

    fn with(name: &str, rules: &str) -> Self {
        let f = Fixture::new(&format!("progress-{name}"));
        f.file("state-version", "4\n");
        f.file("rules.json", rules);
        f.file("shifts/night/punch-list.md", LIST);
        f.file("shifts/night/runtime/.shift-armed", "");
        f.file("shifts/night/runtime/.shift-session", "s1\n\n\n\nclaude\n");
        f.file("shifts/night/runtime/.shift-lease", "s1\nclaude\n1\n\n\n\n");
        f.file("runtime/work-target", "app\n");
        let repo = f.project.join("app");
        fs::create_dir_all(&repo).expect("the repository folder is made");
        git(&repo, &["init", "-q", "-b", "main"]);
        commit(&repo, "start");
        Self { f, repo }
    }

    fn site(&self) -> Site {
        Site::open(&self.f.project, Some("night".into())).expect("the site opens")
    }

    fn stop_as(&self, nonce: &str) -> String {
        let env = |project: &Path| {
            let mut env = vec![("CLAUDE_PROJECT_DIR".into(), project.display().to_string())];
            if !nonce.is_empty() {
                env.push(("NIGHTSHIFT_LEASE_NONCE".into(), nonce.to_owned()));
                env.push(("NIGHTSHIFT_LEASE_GENERATION".into(), "1".to_owned()));
            }
            env
        };
        let call = HookCall {
            host: "claude",
            hook: "clock-out-gate",
            payload: S1,
            env: &env,
        };
        let (out, err, code) = native_hook(&self.f, &call);
        assert_eq!(code, 0, "{err}");
        out
    }

    /// Try to stop; the stop attempts the gate then counts without progress.
    fn stop(&self) -> u64 {
        let out = self.stop_as("");
        assert!(out.contains("DO NOT STOP"), "the shift is held: {out}");
        self.read("shifts/night/runtime/.stall")
            .lines()
            .nth(1)
            .and_then(|n| n.parse().ok())
            .expect("the attempts are counted")
    }

    fn read(&self, rel: &str) -> String {
        fs::read_to_string(self.f.project.join(".nightshift").join(rel)).unwrap_or_default()
    }

    fn append(&self, rel: &str, text: &str) {
        self.f.file(rel, &format!("{}{text}", self.read(rel)));
    }

    /// Two stops with nothing between them, then one after `work`: whether it counted.
    fn counts(&self, work: impl FnOnce(&Self)) -> bool {
        self.stop();
        let idle = self.stop();
        assert!(idle >= 2, "two idle stops are counted: {idle}");
        work(self);
        match self.stop() {
            1 => true,
            n if n == idle + 1 => false,
            n => panic!("{n} attempts after {idle}"),
        }
    }

    /// Give the Builder of the item a worktree of its own.
    fn builder(&self) -> PathBuf {
        let wt = self.f.project.join("builder");
        let path = wt.display().to_string();
        git(
            &self.repo,
            &["worktree", "add", "-q", "-b", "shift/bb22", &path],
        );
        self.f
            .file(&format!("{BUILDER}/helper"), "parent=night\nitem=bb22\n");
        self.f.file(
            &format!("{BUILDER}/shift-worktree"),
            &format!(
                "path={path}\nbranch=shift/bb22\nbase={}\ncheckout={}\nshift=x\n",
                git(&self.repo, &["rev-parse", "HEAD"]),
                self.repo.display()
            ),
        );
        wt
    }
}

#[test]
fn each_thing_an_agent_does_counts_by_itself_with_the_item_still_open() {
    let s = Shift::new("signals");
    assert!(s.counts(|s| commit(&s.repo, "half of it")), "a commit");
    assert!(
        s.counts(|s| s
            .f
            .file(RECEIPT, "Half of it works. Left: the other half.\n")),
        "a receipt in the owner's own shape"
    );
    assert!(
        s.counts(|s| s.append(RECEIPT, "\nThe other half compiles.\n")),
        "more in the receipt"
    );
    assert!(
        s.counts(|s| s.append(SNAGS, "# Snags\n\n- The link is dead\n")),
        "a snag"
    );
    assert!(
        s.counts(|s| s.append(LOG, "2026-12-20 03:00:00 (UTC+04:00) · cycle 1 · 4 found\n")),
        "a log line, stamped as the runtime stamps its own"
    );
    assert!(
        s.counts(|s| s.append(LEDGER, "{\"id\":\"c1\",\"domain\":\"checkpoint\"}\n")),
        "an evidence checkpoint"
    );
    assert!(
        s.counts(|s| s.f.file(
            "shifts/night/punch-list.md",
            &format!("{LIST}- [x] **2. Small.** <!-- id: cc33 -->\n")
        )),
        "a tick"
    );
}

#[test]
fn an_agents_commit_counts_before_it_is_merged_and_merged_after_its_worktree_is_gone() {
    let s = Shift::new("builder");
    let mut wt = PathBuf::new();
    assert!(
        !s.counts(|s| wt = s.builder()),
        "a Builder that only started"
    );
    assert!(s.counts(|_| commit(&wt, "half of it")), "its first commit");
    assert!(s.counts(|_| commit(&wt, "the rest")), "its next commit");
    assert!(
        s.counts(|s| {
            s.f.file(&format!("{BUILDER}/.ended"), "shiftId=x\n");
            git(
                &s.repo,
                &["merge", "-q", "--no-ff", "-m", "merge", "shift/bb22"],
            );
            let path = wt.display().to_string();
            git(&s.repo, &["worktree", "remove", "--force", &path]);
            git(&s.repo, &["branch", "-D", "shift/bb22"]);
        }),
        "the merge"
    );
    assert!(
        !s.read(LOG).contains("could not be read"),
        "{}",
        s.read(LOG)
    );
}

#[test]
fn a_shift_with_a_worktree_of_its_own_moves_on_its_branch_alone() {
    let s = Shift::new("own-worktree");
    let wt = s.f.project.join("shift");
    let path = wt.display().to_string();
    git(
        &s.repo,
        &["worktree", "add", "-q", "-b", "shift/night", &path],
    );
    s.f.file(
        "shifts/night/runtime/shift-worktree",
        &format!(
            "path={path}\nbranch=shift/night\nbase={}\ncheckout={}\nshift=continued\n",
            git(&s.repo, &["rev-parse", "HEAD"]),
            s.repo.display()
        ),
    );
    assert!(!s.counts(|s| commit(&s.repo, "the owner's own work")));
    assert!(s.counts(|_| commit(&wt, "the shift's work")));
}

#[test]
fn what_the_runtime_writes_and_what_others_do_does_not_count() {
    let s = Shift::new("noise");
    s.f.file(RECEIPT, "# 1. Fix it\n\nHalf of it works.\n");
    s.f.file(SNAGS, "# Snags\n\n- The link is dead\n");
    s.builder();
    let noise = |s: &Shift| {
        for line in [
            "watchman armed · every 10m",
            "stall warning — session active",
            "item 1 started",
        ] {
            shift_log::note(&s.site(), line);
        }
        s.f.file("shifts/night/runtime/.shift-pulse", "1 s1\n");
        // Another branch, another repository and a branch moved back are not the shift's work.
        git(&s.repo, &["branch", "someone-elses"]);
        let other = s.f.project.join("other");
        git(
            &s.repo,
            &[
                "worktree",
                "add",
                "-q",
                &other.display().to_string(),
                "someone-elses",
            ],
        );
        commit(&other, "not the shift's");
        // The runtime's own parts of a receipt, and its time.
        s.f.file(
            RECEIPT,
            "# 1. Fix it\n\n<!-- nightshift:nav -->\n[next](./x.md)\n<!-- /nightshift:nav -->\n\n<!-- usage -->\n**Tokens:** 12\n<!-- /usage -->\n\nHalf of it works.\n\n<!-- commands -->\n## What ran\n\n| `ls` |\n<!-- /commands -->\n\n<!-- item: 1. Fix it -->\n",
        );
        s.f.file(
            SNAGS,
            "# Snags\n\n- The link is dead · ignored · 2026-12-20\n",
        );
    };
    assert!(!s.counts(noise));
}

#[test]
fn artifact_work_counts_without_a_repository() {
    let s = Shift::new("artifact");
    s.f.file("runtime/work-mode", "artifact\n");
    assert!(!s.counts(|_| {}));
    assert!(s.counts(|s| s.f.file(RECEIPT, "Two pages of the report are written.\n")));
    assert!(s.counts(|s| s.append(LEDGER, "{\"id\":\"c1\",\"domain\":\"checkpoint\"}\n")));
}

#[test]
fn a_commit_in_the_second_chosen_repository_counts() {
    let s = Shift::new("workspace");
    let web = s.f.project.join("web");
    fs::create_dir_all(&web).expect("the second repository's folder is made");
    git(&web, &["init", "-q", "-b", "main"]);
    commit(&web, "start");
    let left_out = s.f.project.join("notes");
    fs::create_dir_all(&left_out).expect("the folder of notes is made");
    git(&left_out, &["init", "-q", "-b", "main"]);
    let site = s.site();
    s.f.file("runtime/work-mode", "workspace\n");
    let chosen: String = ["app", "web"]
        .map(|name| {
            record_line(&Repository {
                name: name.into(),
                path: name.into(),
            }) + "\n"
        })
        .concat();
    s.f.file("runtime/work-target", &chosen);
    let before = progress::read(&site).snapshot;
    commit(&left_out, "a private note");
    assert!(progress::read(&site).since(&before).proven_still());
    commit(&web, "half of it");
    let moved = progress::read(&site).since(&before);
    let what: Vec<String> = moved.advanced.iter().map(ToString::to_string).collect();
    assert_eq!(what, ["the commits of night in web"]);
}

#[test]
fn a_look_that_failed_is_told_once_and_never_ends_the_shift() {
    let s = Shift::with(
        "unread",
        r#"{"clockOutMessage":"DO NOT STOP.","stallMax":3,"stallWarnEvery":3}"#,
    );
    let wt = s.builder();
    s.stop();
    let away = s.f.project.join("away");
    fs::rename(&wt, &away).expect("the worktree is moved away");
    for _ in 0..5 {
        assert_eq!(s.stop(), 1, "a failed look adds no attempt");
    }
    let log = s.read(LOG);
    let told: Vec<&str> = log
        .lines()
        .filter(|l| l.contains("could not be read in full"))
        .collect();
    assert_eq!(told.len(), 1, "{log}");
    assert!(
        told[0].contains("worktree add --force") && told[0].contains("night-builder-bb22"),
        "it names the agent and the way back: {log}"
    );
    // A commit on the branch counts while its worktree is away.
    let moved = |s: &Shift| s.read("shifts/night/runtime/.stall").lines().count() == 3;
    assert!(!moved(&s));
    commit(&away, "half of it");
    s.stop();
    assert!(moved(&s), "the repository still has the branch");
    fs::rename(&away, &wt).expect("the worktree is back");
    // Everything is there again, and nothing moves: the owner's limit ends the shift.
    let mut last = String::new();
    for _ in 0..3 {
        last = s.stop_as("");
        if !last.contains("DO NOT STOP.") {
            break;
        }
    }
    assert!(!last.contains("DO NOT STOP."), "{last}");
    assert!(s.read("shifts/night/STOP").contains("stalled"));
}

#[test]
fn an_unreadable_record_says_which_and_what_to_do() {
    let s = Shift::new("unreadable");
    s.f.file(SNAGS, "# Snags\n");
    s.stop();
    let snags = s.f.project.join(".nightshift").join(SNAGS);
    fs::remove_file(&snags).expect("the snag log goes");
    fs::create_dir(&snags).expect("a folder takes its place");
    assert_eq!(s.stop(), 1);
    let site = s.site();
    let why = progress::unread(&site).join("\n");
    assert!(
        why.contains("snag-log.md is not a regular file; put the record back"),
        "{why}"
    );
}

#[test]
fn a_headless_worker_is_blocked_only_when_nothing_moved_since_its_launch() {
    let launch = |name: &str| {
        let s = Shift::with(
            name,
            r#"{"clockOutMessage":"DO NOT STOP.","stallMax":0,"stallWarnEvery":2}"#,
        );
        s.f.file(
            "shifts/night/runtime/.shift-lease",
            &format!("s1\nclaude\n1\n{NONCE}\n{}\n\n", std::process::id()),
        );
        let wt = s.builder();
        progress::mark_launch(&s.site(), NONCE);
        (s, wt)
    };
    let blocked = |s: &Shift| (0..2).any(|_| s.stop_as(NONCE).contains("Nothing has moved"));

    let (idle, _) = launch("blocked");
    assert!(blocked(&idle), "nothing moved");

    let (busy, wt) = launch("not-blocked");
    commit(&wt, "half of it");
    assert!(!blocked(&busy), "its Builder committed, with no tick");

    let (unknown, wt) = launch("cannot-tell");
    fs::remove_dir_all(&wt).expect("the worktree goes");
    assert!(!blocked(&unknown), "a missing worktree proves nothing");
}

#[test]
fn a_revival_is_proved_by_its_own_commit_and_never_by_what_its_agents_did() {
    let s = Shift::new("revival");
    let wt = s.builder();
    let site = s.site();
    let before = progress::read(&site).snapshot;
    commit(&wt, "the Builder went on by itself");
    let proved = || watch::revival_proved(&site, 10, &before, true);
    assert!(!proved(), "the session it revived did nothing");
    commit(&s.repo, "half of it");
    assert!(proved(), "a commit, with every item still open");
}

#[test]
fn an_agent_moves_on_its_own_work_alone() {
    let s = Shift::new("agent");
    let wt = s.builder();
    let agent = s.site().for_shift("night-builder-bb22");
    let before = progress::read(&agent).snapshot;
    commit(&s.repo, "the Coordinator's");
    s.append(LOG, "cycle 1 · 4 found\n");
    s.append(SNAGS, "# Snags\n\n- The link is dead\n");
    assert!(progress::read(&agent).since(&before).proven_still());
    s.f.file(RECEIPT, "Half of it works.\n");
    assert!(progress::read(&agent).since(&before).moved(), "its receipt");
    commit(&wt, "half of it");
    let moved = progress::read(&agent).since(&before);
    assert!(moved.moved_by("night-builder-bb22"), "{moved:?}");
}
