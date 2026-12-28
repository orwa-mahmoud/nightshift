//! Attributed actions across two clones of one Git repository, with no shared database: who
//! approved what survives a third person committing the files; impersonation, key substitution,
//! replay, altered content, a lost device, a dispute and an expired grant each read as what they
//! are; and `ns verify` on the command line agrees with the operation the app calls.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicI64, Ordering};

use nightshift_application::attestation::{
    self as ops, ActionRequest, AttestError, Context, GrantRequest, Presence, Report, Signer,
};
use nightshift_application::planning::plan_record;
use nightshift_application::project::site::Site;
use nightshift_application::record::attestation::Vault;
use nightshift_domain::attestation::{Agent, Role, Signed, Verification};
use nightshift_domain::calendar::utc_text;
use nightshift_domain::person::Actor;
use serde_json::Value;

use crate::support::{clean, git_identity, without_worker_marks};

const PLAN: &str = "# Punch List — night\n\n## Shift contract\n\nWork it.\n\n## Items\n\n\
- [ ] **1. One.** <!-- id: aa01 -->\n\n- [ ] **2. Two.** <!-- id: aa02 -->\n\n\
- [ ] **3. Three.** <!-- id: aa03 -->\n\n- [ ] **4. Four.** <!-- id: aa04 -->\n\n\
- [ ] **5. Five.** <!-- id: aa05 -->\n";

/// The person who commits everyone's files, apart from who signed them.
const COMMITTER: &str = "Carol Committer";

/// A clock every person shares, a minute a tick from a fixed start long past.
struct Clock(AtomicI64);

impl Clock {
    fn tick(&self) -> String {
        utc_text(self.0.fetch_add(60, Ordering::SeqCst))
    }

    fn jump_to(&self, epoch: i64) {
        self.0.store(epoch, Ordering::SeqCst);
    }
}

/// One person's user folder: `<base>/nightshift`, as `XDG_CONFIG_HOME=<base>` names it.
struct Person {
    base: PathBuf,
    vault: Vault,
}

impl Person {
    fn new(root: &Path, name: &str) -> Self {
        let base = root.join("people").join(name);
        Self {
            vault: Vault::files(base.join("nightshift")),
            base,
        }
    }
}

struct World {
    root: PathBuf,
    clock: Clock,
}

impl Drop for World {
    fn drop(&mut self) {
        clean(&self.root);
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    git_identity();
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_AUTHOR_NAME", COMMITTER)
        .env("GIT_COMMITTER_NAME", COMMITTER)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?} in {}: {}",
        dir.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// The third person commits whatever a clone holds and shares it.
fn commit_and_push(clone: &Path, message: &str) {
    git(clone, &["add", "-A"]);
    git(clone, &["commit", "-q", "-m", message]);
    git(clone, &["push", "-q", "origin", "HEAD:main"]);
}

fn pull(clone: &Path) {
    git(clone, &["pull", "-q", "--rebase", "origin", "main"]);
}

impl World {
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("ns-attestation-{}-{name}", std::process::id()));
        clean(&root);
        fs::create_dir_all(&root).expect("the world is made");
        let root = nightshift_application::system::fs::resolved(&root).expect("the world resolves");
        let seed = root.join("seed");
        fs::create_dir_all(seed.join(".nightshift/plans/night")).expect("the seed is made");
        crate::support::write_record(seed.join(".nightshift/state-version"), "5\n")
            .expect("the version is written");
        crate::support::write_record(seed.join(".nightshift/plans/night/punch-list.md"), PLAN)
            .expect("the plan is written");
        git(&root, &["init", "-q", "--bare", "origin.git"]);
        git(&seed, &["init", "-q"]);
        git(
            &seed,
            &[
                "remote",
                "add",
                "origin",
                &root.join("origin.git").display().to_string(),
            ],
        );
        commit_and_push(&seed, "Plan the night");
        Self {
            root,
            clock: Clock(AtomicI64::new(1_767_225_600)),
        }
    }

    fn clone(&self, name: &str) -> PathBuf {
        let origin = self.root.join("origin.git").display().to_string();
        git(&self.root, &["clone", "-q", &origin, name]);
        self.root.join(name)
    }
}

fn site(clone: &Path) -> Site {
    Site::open(clone, None).expect("the layout reads")
}

fn with<T>(
    w: &World,
    p: &Person,
    clone: &Path,
    writer: &str,
    work: impl FnOnce(&Context<'_>) -> T,
) -> T {
    let site = site(clone);
    let clock = || w.clock.tick();
    let ctx = Context {
        site: &site,
        vault: &p.vault,
        writer: writer.to_owned(),
        clock: &clock,
    };
    work(&ctx)
}

fn approve(item: &str) -> ActionRequest {
    ActionRequest {
        action: "item.approve".into(),
        targets: vec![format!("item:{item}")],
        outcome: "approved".into(),
        role: Some(Role::Approved),
        ..ActionRequest::default()
    }
}

fn approve_plan() -> ActionRequest {
    ActionRequest {
        action: "plan.approved".into(),
        targets: vec!["plan:night".into()],
        ..approve("aa01")
    }
}

/// `who` approves the plan in its own record in `clone`, with nothing signed.
fn approve_in_record(clone: &Path, who: &Actor) {
    let record = clone.join(".nightshift/plans/night/plan-record.md");
    plan_record::append(&record, PLAN, "approved", who, &[]).expect("the record takes the line");
}

fn verdicts(report: &Report) -> BTreeMap<String, (Verification, String)> {
    report
        .actions
        .iter()
        .map(|c| {
            (
                c.payload.action_id.clone(),
                (c.verdict.verification, c.payload.actor.clone()),
            )
        })
        .collect()
}

fn of(report: &Report, id: &str) -> Verification {
    report
        .actions
        .iter()
        .find(|c| c.payload.action_id == id)
        .unwrap_or_else(|| panic!("{id} is reported: {report:?}"))
        .verdict
        .verification
}

fn fingerprint_of(w: &World, p: &Person, clone: &Path, key_id: &str) -> String {
    let keys = with(w, p, clone, "attest-view", |ctx| {
        ops::keys(ctx).expect("the keys read")
    });
    keys["keys"]
        .as_array()
        .expect("a list")
        .iter()
        .find(|k| k["keyId"] == key_id)
        .and_then(|k| k["fingerprint"].as_str())
        .expect("the key is listed")
        .to_owned()
}

/// `ns <args>` in `clone` as `p`, with no terminal: its stdout, stderr and exit.
fn ns(p: &Person, clone: &Path, args: &[&str]) -> (String, String, i32) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ns"));
    cmd.args(args)
        .current_dir(clone)
        .env("HOME", &p.base)
        .env("XDG_CONFIG_HOME", &p.base)
        .env("APPDATA", &p.base)
        .env("NIGHTSHIFT_KEYCHAIN", "memory")
        .env_remove("NIGHTSHIFT_SHIFT")
        .env_remove("NIGHTSHIFT_WORKSPACE")
        .stdin(Stdio::null());
    without_worker_marks(&mut cmd);
    let out = cmd.output().expect("ns runs");
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
        out.status.code().unwrap_or(-1),
    )
}

/// What `ns verify --json` classified, by action id.
fn cli_verdicts(
    p: &Person,
    clone: &Path,
) -> (BTreeMap<String, (Verification, String)>, Value, i32) {
    let (out, err, code) = ns(p, clone, &["verify", "--json"]);
    let v: Value = serde_json::from_str(out.trim())
        .unwrap_or_else(|e| panic!("verify printed JSON ({e}): {out}{err}"));
    let words: BTreeMap<&str, Verification> =
        Verification::ALL.iter().map(|v| (v.word(), *v)).collect();
    let found = v["actions"]
        .as_array()
        .expect("actions")
        .iter()
        .map(|a| {
            (
                a["payload"]["actionId"].as_str().expect("an id").to_owned(),
                (
                    words[a["verification"].as_str().expect("a verification")],
                    a["payload"]["actor"].as_str().expect("an actor").to_owned(),
                ),
            )
        })
        .collect();
    (found, v, code)
}

/// Append `line` to a stream of its own in the clone's workspace events.
fn plant(clone: &Path, stream: &str, line: &str) {
    let dir = clone.join(".nightshift/events");
    fs::create_dir_all(&dir).expect("the events folder is made");
    crate::support::write_record(dir.join(stream), format!("{line}\n"))
        .expect("the line is planted");
}

/// A signed action as its stream line, with `edit` applied to the line's JSON.
fn edited(signed: &Signed, edit: impl FnOnce(&mut Value)) -> String {
    let event = nightshift_domain::events::Event {
        id: signed.payload.action_id.clone(),
        at: 0,
        kind: nightshift_domain::events::Kind::Action,
        worker: String::new(),
        item: String::new(),
        reason: String::new(),
        data: signed.data(),
    };
    let mut v: Value = serde_json::from_str(&event.line()).expect("a line");
    edit(&mut v);
    v.to_string()
}

/// Everyone and everything the scenario's steps share.
struct Scene {
    w: World,
    alice: Person,
    alice_desk: Person,
    bob: Person,
    mallory: Person,
    a: PathBuf,
    b: PathBuf,
    laptop: nightshift_application::record::attestation::HeldKey,
    approvals: Vec<String>,
}

/// Alice approves four items and routes the fifth to Bob in her clone; Bob approves it in his;
/// a third person commits both; each clone attributes every action to who signed it.
fn shared_approvals() -> Scene {
    let w = World::new("shared");
    let (alice, alice_desk, bob, mallory) = (
        Person::new(&w.root, "alice"),
        Person::new(&w.root, "alice-desk"),
        Person::new(&w.root, "bob"),
        Person::new(&w.root, "mallory"),
    );
    let (a, b) = (w.clone("clone-a"), w.clone("clone-b"));
    let present = Presence::Confirmed;

    // Alice registers her laptop's key, approves four items and routes the fifth to Bob.
    let laptop = with(&w, &alice, &a, "attest-alice", |ctx| {
        ops::register(ctx, present, Some("alice"), "laptop", None).expect("alice registers")
    });
    let approvals: Vec<String> = ["aa01", "aa02", "aa03", "aa04"]
        .iter()
        .map(|item| {
            with(&w, &alice, &a, "attest-alice", |ctx| {
                ops::record(ctx, Signer::Person(present), &approve(item)).expect("alice approves")
            })
            .signed
            .payload
            .action_id
        })
        .collect();
    let routed = with(&w, &alice, &a, "attest-alice", |ctx| {
        let route = ActionRequest {
            action: "item.route".into(),
            outcome: "routed to bob".into(),
            role: Some(Role::Escalated),
            ..approve("aa05")
        };
        ops::record(ctx, Signer::Person(present), &route).expect("alice routes")
    });
    // A retry under the same id records nothing twice.
    let again = with(&w, &alice, &a, "attest-alice", |ctx| {
        let retry = ActionRequest {
            action_id: Some(approvals[0].clone()),
            ..approve("aa01")
        };
        ops::record(ctx, Signer::Person(present), &retry).expect("the retry answers")
    });
    assert!(!again.new);
    commit_and_push(&a, "Record Alice's approvals");

    // Bob pulls, registers his own key, compares Alice's fingerprint with her by phone, approves
    // the routed item and the third person shares it.
    pull(&b);
    let desk = with(&w, &bob, &b, "attest-bob", |ctx| {
        ops::register(ctx, present, Some("bob"), "desk", None).expect("bob registers")
    });
    let alice_print = fingerprint_of(&w, &bob, &b, &laptop.key_id);
    with(&w, &bob, &b, "attest-bob", |ctx| {
        assert!(matches!(
            ops::trust_key(ctx, present, &laptop.key_id, "SHA256:not-it"),
            Err(AttestError::Invalid(_))
        ));
        ops::trust_key(ctx, present, &laptop.key_id, &alice_print).expect("bob trusts alice");
    });
    let bobs = with(&w, &bob, &b, "attest-bob", |ctx| {
        ops::record(ctx, Signer::Person(present), &approve("aa05")).expect("bob approves")
    })
    .signed
    .payload
    .action_id;
    commit_and_push(&b, "Record Bob's approval");
    pull(&a);
    let bob_print = fingerprint_of(&w, &alice, &a, &desk.key_id);
    with(&w, &alice, &a, "attest-view", |ctx| {
        ops::trust_key(ctx, present, &desk.key_id, &bob_print).expect("alice trusts bob");
    });

    // Both clones attribute each action to who signed it, while Git names the committer, also for a
    // person whose Git always prints colours.
    git(&a, &["config", "color.ui", "always"]);
    for (person, clone) in [(&alice, &a), (&bob, &b)] {
        let report = with(&w, person, clone, "attest-view", |ctx| {
            ops::verify(ctx).expect("verify")
        });
        for id in approvals.iter().chain([&routed.signed.payload.action_id]) {
            assert_eq!(of(&report, id), Verification::Verified, "{report:?}");
        }
        assert_eq!(of(&report, &bobs), Verification::Verified);
        let c = report
            .actions
            .iter()
            .find(|c| c.payload.action_id == bobs)
            .expect("bob's");
        assert_eq!(c.payload.actor, "bob");
        assert_eq!(
            c.introduced.as_ref().map(|i| i.author.as_str()),
            Some(COMMITTER)
        );
        assert_eq!(c.verdict.authority.as_ref().map(|a| a.held), Some(true));
    }
    Scene {
        w,
        alice,
        alice_desk,
        bob,
        mallory,
        a,
        b,
        laptop,
        approvals,
    }
}

/// Two writers on one clone at once: each keeps its own stream, every action is read once.
fn concurrent_writers(s: &Scene) -> (String, String) {
    let (w, alice, a) = (&s.w, &s.alice, &s.a);
    let (one, two) = std::thread::scope(|scope| {
        let first = scope.spawn(|| {
            with(w, alice, a, "attest-w1", |ctx| {
                ops::record(ctx, Signer::Unsigned, &approve("aa01")).expect("w1")
            })
        });
        let second = scope.spawn(|| {
            with(w, alice, a, "attest-w2", |ctx| {
                ops::record(ctx, Signer::Unsigned, &approve("aa02")).expect("w2")
            })
        });
        (
            first.join().expect("w1 ends"),
            second.join().expect("w2 ends"),
        )
    });
    assert!(
        a.join(".nightshift/events/attest-w1.jsonl").is_file()
            && a.join(".nightshift/events/attest-w2.jsonl").is_file()
    );

    (one.signed.payload.action_id, two.signed.payload.action_id)
}

/// Impersonation, key substitution and replay and a dispute; the signed action
/// replayed is returned.
fn forgeries(s: &Scene) -> (Signed, String) {
    let (w, alice, mallory, a, approvals) = (&s.w, &s.alice, &s.mallory, &s.a, &s.approvals);
    let present = Presence::Confirmed;
    let (one, two) = concurrent_writers(s);

    // Mallory claims Alice's name with a key of her own, and substitutes a key into Alice's entry.
    let forged = with(w, mallory, a, "attest-mallory", |ctx| {
        ops::register(ctx, present, Some("alice"), "not-alice", None).expect("mallory registers");
        ops::record(ctx, Signer::Person(present), &approve("aa03")).expect("mallory signs")
    });
    let roster_line = crate::support::read_record(a.join(".nightshift/roster/attest-alice.jsonl"))
        .expect("alice's roster");
    let first: Value =
        serde_json::from_str(roster_line.lines().nth(1).expect("her register entry"))
            .expect("json");
    let mut swapped = first.clone();
    let mallory_key =
        &nightshift_application::record::attestation::held(&mallory.vault).expect("held")[0];
    swapped["entry"]["publicKey"] = Value::from(mallory_key.public_key.clone());
    swapped["entry"]["keyId"] = Value::from(mallory_key.key_id.clone());
    swapped["entry"]["id"] = Value::from("swapped");
    crate::support::write_record(
        a.join(".nightshift/roster/attest-swap.jsonl"),
        format!("{swapped}\n"),
    )
    .expect("the swap is planted");

    // A signed approval replayed on another target, and one replayed under a fresh id.
    let original = with(w, alice, a, "attest-view", |ctx| {
        let (merged, _) =
            nightshift_application::record::attestation::actions(ctx.site).expect("actions");
        merged
            .events
            .iter()
            .find(|e| e.id == approvals[2])
            .and_then(Signed::from_event)
            .expect("the approval")
            .expect("reads")
    });
    plant(
        a,
        "attest-replay.jsonl",
        &edited(&original, |v| {
            v["data"]["payload"]["targets"] = serde_json::json!(["item:aa05"]);
        }),
    );
    plant(
        a,
        "attest-replay2.jsonl",
        &edited(&original, |v| {
            v["id"] = Value::from("replayed");
            v["data"]["payload"]["actionId"] = Value::from("replayed");
            v["data"]["payload"]["targets"] = serde_json::json!(["item:aa05"]);
        }),
    );

    let report = with(w, alice, a, "attest-view", |ctx| {
        ops::verify(ctx).expect("verify")
    });
    assert_eq!(of(&report, &one), Verification::Unsigned);
    assert_eq!(of(&report, &two), Verification::Unsigned);
    assert_eq!(
        of(&report, &forged.signed.payload.action_id),
        Verification::Unknown
    );
    assert_eq!(
        of(&report, &approvals[2]),
        Verification::Invalid,
        "the same id holds two actions"
    );
    assert_eq!(of(&report, "replayed"), Verification::Invalid);
    assert!(
        report.missing_history.iter().any(|m| m.contains("swapped")),
        "{:?}",
        report.missing_history
    );
    let alerts: Vec<String> = report
        .actions
        .iter()
        .filter(|c| ops::alerts_for("alice", c))
        .map(|c| c.payload.action_id.clone())
        .collect();
    assert!(
        alerts.contains(&forged.signed.payload.action_id)
            && alerts.contains(&"replayed".to_owned())
    );
    fs::remove_file(a.join(".nightshift/events/attest-replay.jsonl"))
        .expect("the first replay goes");

    (original, forged.signed.payload.action_id)
}

/// Alice disputes the claim in her name: the claim reads disputed, and stays as it was.
fn dispute(s: &Scene, forged: &str) {
    let (w, alice, a, approvals) = (&s.w, &s.alice, &s.a, &s.approvals);
    let present = Presence::Confirmed;
    // Alice disputes the claim in her name: the claim is disputed, and kept as it was.
    let disputed = with(w, alice, a, "attest-alice", |ctx| {
        ops::dispute(ctx, present, forged, "not mine").expect("alice disputes")
    });
    let report = with(w, alice, a, "attest-view", |ctx| {
        ops::verify(ctx).expect("verify")
    });
    assert_eq!(of(&report, forged), Verification::Disputed);
    assert_eq!(
        of(&report, &disputed.signed.payload.action_id),
        Verification::Verified
    );
    assert_eq!(of(&report, &approvals[2]), Verification::Verified);
}

/// A scoped grant to an agent, its refusal outside scope and past its end, and an action dated
/// after the end; the ids of the agent's action and of the late one.
fn grants(s: &Scene) -> (String, String) {
    let (w, alice, a) = (&s.w, &s.alice, &s.a);
    let present = Presence::Confirmed;
    // Alice grants an agent session a key for one action until a set time.
    let until = utc_text(1_767_225_600 + 30 * 86_400);
    let grant = |session: &str, end: Option<&str>| {
        with(w, alice, a, "attest-alice", |ctx| {
            let actions = ["item.execute".to_owned()];
            ops::grant(
                ctx,
                present,
                &GrantRequest {
                    session,
                    actions: &actions,
                    until: end,
                    delegation: Some("d1"),
                },
            )
        })
    };
    assert!(matches!(
        with(w, alice, a, "attest-alice", |ctx| ops::grant(
            ctx,
            present,
            &GrantRequest {
                session: "s0",
                actions: &[],
                until: None,
                delegation: None
            }
        )),
        Err(AttestError::Invalid(_))
    ));
    grant("s1", Some(&until)).expect("the grant is made");
    grant("s2", None).expect("an open grant is made");
    let execute = |session: &str| ActionRequest {
        action: "item.execute".into(),
        outcome: "done".into(),
        delegation: Some("d1".into()),
        agent: Some(Agent {
            session_id: session.into(),
            host: "claude".into(),
            model: Some("opus".into()),
        }),
        ..approve("aa01")
    };
    let by_agent = with(w, alice, a, "attest-agent", |ctx| {
        assert!(
            matches!(
                ops::record(ctx, Signer::Agent("s1"), &approve("aa01")),
                Err(AttestError::Refused(_))
            ),
            "outside its grant"
        );
        ops::record(ctx, Signer::Agent("s1"), &execute("s1")).expect("the agent signs as itself")
    });
    // Past the grant's end the agent is refused, and an action dated then lacks its authority.
    w.clock.jump_to(1_767_225_600 + 31 * 86_400);
    let late = with(w, alice, a, "attest-agent", |ctx| {
        assert!(matches!(
            ops::record(ctx, Signer::Agent("s1"), &execute("s1")),
            Err(AttestError::Refused(_))
        ));
        let read = nightshift_application::record::attestation::held(&alice.vault).expect("held");
        let key = read
            .iter()
            .find(|k| k.session.as_deref() == Some("s1"))
            .expect("s1's key");
        let mut payload = by_agent.signed.payload.clone();
        payload.action_id = "late".into();
        payload.at = (ctx.clock)();
        let signature = nightshift_application::record::attestation::sign(
            &alice.vault,
            key,
            nightshift_domain::attestation::NAMESPACE,
            payload.canonical().as_bytes(),
        )
        .expect("signs");
        let signed = Signed {
            payload,
            signature: Some(signature),
            computer: String::new(),
            goes_by: None,
        };
        nightshift_application::record::attestation::append_action(
            ctx.site,
            None,
            "attest-agent",
            &signed,
        )
        .expect("planted");
        signed
    });
    (by_agent.signed.payload.action_id, late.payload.action_id)
}

/// An approval whoever holds the lost laptop signs with its key and writes into the record.
fn planted(
    ctx: &Context<'_>,
    alice: &Person,
    laptop: &nightshift_application::record::attestation::HeldKey,
    original: &Signed,
) -> Signed {
    let mut payload = original.payload.clone();
    payload.action_id = "stolen".into();
    payload.at = (ctx.clock)();
    let signature = nightshift_application::record::attestation::sign(
        &alice.vault,
        laptop,
        nightshift_domain::attestation::NAMESPACE,
        payload.canonical().as_bytes(),
    )
    .expect("signs");
    let signed = Signed {
        payload,
        signature: Some(signature),
        computer: String::new(),
        goes_by: None,
    };
    nightshift_application::record::attestation::append_action(
        ctx.site,
        None,
        "attest-thief",
        &signed,
    )
    .expect("planted");
    signed
}

/// A lost laptop revoked from Alice's other device, and a clone that has not yet seen it.
fn lost_device(s: &Scene, original: &Signed, by_agent: &str, late: &str) {
    let (w, alice, alice_desk, bob, a, b, laptop, approvals) = (
        &s.w,
        &s.alice,
        &s.alice_desk,
        &s.bob,
        &s.a,
        &s.b,
        &s.laptop,
        &s.approvals,
    );
    let present = Presence::Confirmed;
    // Alice's laptop is lost: her desktop registers, the laptop vouches for it, and the desktop
    // revokes the laptop, marking the time since which control was in doubt.
    let desktop = with(w, alice_desk, a, "attest-desk", |ctx| {
        ops::register(ctx, present, Some("alice"), "desktop", None).expect("the desktop registers")
    });
    with(w, alice, a, "attest-alice", |ctx| {
        ops::endorse(ctx, present, &desktop.key_id).expect("the laptop vouches")
    });
    let doubt = w.clock.tick();
    with(w, alice_desk, a, "attest-desk", |ctx| {
        assert!(
            matches!(
                ops::revoke(
                    ctx,
                    present,
                    &laptop.key_id,
                    Some("2100-01-01T00:00:00Z"),
                    None
                ),
                Err(AttestError::Invalid(_))
            ),
            "in doubt since a time that has not come"
        );
        ops::revoke(ctx, present, &laptop.key_id, Some(&doubt), None)
            .expect("the desktop revokes the laptop");
    });
    // Whoever holds the lost laptop can no longer sign as Alice.
    with(w, alice, a, "attest-alice", |ctx| {
        assert!(matches!(
            ops::record(ctx, Signer::Person(present), &approve("aa01")),
            Err(AttestError::Refused(_))
        ));
    });
    let stolen = with(w, alice, a, "attest-alice", |ctx| {
        planted(ctx, alice, laptop, original)
    });

    let report = with(w, alice, a, "attest-view", |ctx| {
        ops::verify(ctx).expect("verify")
    });
    assert_eq!(
        of(&report, &stolen.payload.action_id),
        Verification::Revoked
    );
    let timing = |id: &str| {
        report
            .actions
            .iter()
            .find(|c| c.payload.action_id == id)
            .is_some_and(|c| c.verdict.uncertain_timing)
    };
    assert!(
        timing(&stolen.payload.action_id),
        "signed inside the window of doubt"
    );
    assert_eq!(
        of(&report, &approvals[0]),
        Verification::Verified,
        "made before the loss"
    );
    assert!(!timing(&approvals[0]));
    assert_eq!(of(&report, by_agent), Verification::Verified);
    let late_check = report
        .actions
        .iter()
        .find(|c| c.payload.action_id == late)
        .expect("late");
    assert_eq!(
        late_check.verdict.authority.as_ref().map(|a| a.held),
        Some(false),
        "{late_check:?}"
    );

    // Bob's clone, not yet pulled, does not know of the revocation: its keys still show the
    // laptop standing, and its answer never claims completeness.
    let bob_keys = with(w, bob, b, "attest-view", |ctx| {
        ops::keys(ctx).expect("keys")
    });
    let laptop_seen = bob_keys["keys"]
        .as_array()
        .expect("keys")
        .iter()
        .find(|k| k["keyId"] == laptop.key_id.as_str())
        .expect("listed")
        .clone();
    assert!(laptop_seen["revokedAt"].is_null());
    let (_, bob_json, _) = cli_verdicts(bob, b);
    assert_eq!(bob_json["incomplete"], true);
}

/// A record that moves, a legacy unsigned line, an offline rebuilt clone, the command line, and
/// an action the rules require signed.
fn moved_offline_and_enforced(s: &Scene) {
    let (w, alice, a, approvals) = (&s.w, &s.alice, &s.a, &s.approvals);
    // The record changes after the approvals: they read stale, not verified.
    let altered = PLAN.replace("**2. Two.**", "**2. Two, and more.**");
    crate::support::write_record(a.join(".nightshift/plans/night/punch-list.md"), altered)
        .expect("the plan changes");
    // An unsigned record line from before signing existed reads unsigned, never as anyone's proof.
    fs::create_dir_all(a.join(".nightshift/plans/night")).expect("the plan folder");
    crate::support::write_record(
        a.join(".nightshift/plans/night/plan-record.md"),
        "# Record — night\n\n- approved · dave · 2026-01-01 09:00 · revision 1.2.3\n",
    )
    .expect("the legacy line");
    commit_and_push(a, "Share the night's records");

    let report = with(w, alice, a, "attest-view", |ctx| {
        ops::verify(ctx).expect("verify")
    });
    assert_eq!(of(&report, &approvals[1]), Verification::Stale);
    assert!(report
        .actions
        .iter()
        .any(|c| c.payload.actor == "dave" && c.verdict.verification == Verification::Unsigned));

    // Offline and rebuilt: a fresh clone with no remote reachable, and Alice's own trust store,
    // reads the same verdicts from the files alone; the command line agrees with the operation.
    let fresh = w.clone("clone-c");
    git(
        &fresh,
        &["remote", "set-url", "origin", "/nonexistent/origin.git"],
    );
    let rebuilt = with(w, alice, &fresh, "attest-view", |ctx| {
        ops::verify(ctx).expect("verify")
    });
    assert_eq!(verdicts(&rebuilt), verdicts(&report));
    let (cli, json, code) = cli_verdicts(alice, &fresh);
    assert_eq!(cli, verdicts(&report));
    assert_eq!(code, 0);
    assert_eq!(json["incomplete"], true);
    let (alerts_out, _, _) = ns(alice, &fresh, &["verify", "--json", "--alerts"]);
    let alerted: Value = serde_json::from_str(alerts_out.trim()).expect("alerts JSON");
    assert!(alerted["actions"]
        .as_array()
        .expect("actions")
        .iter()
        .all(|a| a["payload"]["actor"] == "alice"));
    enforced(s, &fresh);
}

/// The rules require item.approve signed: an unsigned one is refused, the command line exits 3
/// while one does not verify, and an agent's call cannot sign as a person.
fn enforced(s: &Scene, fresh: &Path) {
    let (w, alice) = (&s.w, &s.alice);
    crate::support::write_record(
        fresh.join(".nightshift/rules.json"),
        "{\"signing\":{\"require\":[\"item.approve\"],\"warn\":true}}\n",
    )
    .expect("the rules");
    with(w, alice, fresh, "attest-view", |ctx| {
        assert!(matches!(
            ops::record(ctx, Signer::Unsigned, &approve("aa01")),
            Err(AttestError::Refused(_))
        ));
    });
    let (out, _, code) = ns(alice, fresh, &["verify"]);
    assert_eq!(code, 3, "{out}");
    assert!(out.lines().any(|l| l.starts_with("enforced\t")));
    let (_, err, code) = ns(
        alice,
        fresh,
        &[
            "sign",
            "--action",
            "item.approve",
            "--target",
            "item:aa01",
            "--outcome",
            "approved",
        ],
    );
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("person present"), "{err}");
    let (out, err, code) = ns(
        alice,
        fresh,
        &[
            "sign",
            "--action",
            "item.execute",
            "--target",
            "item:aa01",
            "--outcome",
            "done",
            "--delegation",
            "d1",
            "--agent-session",
            "s2",
            "--host",
            "claude",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    assert!(
        out.starts_with("recorded\t") && out.contains("\tsigned\t"),
        "{out}"
    );
    let (out, err, code) = ns(
        alice,
        fresh,
        &[
            "sign",
            "--unsigned",
            "--action",
            "item.note",
            "--target",
            "item:aa01",
            "--outcome",
            "noted",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    assert!(err.contains("warn"), "{err}");
}

/// A record keeps the names it was given for good, and a shift's stream is a folder of that name.
#[test]
fn an_action_names_a_shift_and_an_agent_the_project_has() {
    let w = World::new("named-wrong");
    let alice = Person::new(&w.root, "alice");
    let clone = w.clone("clone-a");
    let sign = |more: &[&str]| {
        let noted = ["--action", "item.note", "--target", "item:aa01"];
        let args = [&["sign"][..], &noted, &["--outcome", "noted"], more].concat();
        ns(&alice, &clone, &args)
    };
    let (_, err, code) = sign(&["--unsigned", "--shift", "nihgt"]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("nihgt"), "{err}");
    assert!(!clone.join(".nightshift/shifts/nihgt").exists());
    let (_, err, code) = sign(&["--agent-session", "s9", "--host", "claud"]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("codex"), "it names the agents: {err}");
    // A change of a key that is misspelled asks nobody to confirm it.
    let (_, err, code) = ns(&alice, &clone, &["keys", "endrose", "k1"]);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("endorse"), "{err}");
}

#[test]
fn signed_work_is_attributed_and_verified_across_clones() {
    let scene = shared_approvals();
    let (original, forged) = forgeries(&scene);
    dispute(&scene, &forged);
    let (by_agent, late) = grants(&scene);
    lost_device(&scene, &original, &by_agent, &late);
    moved_offline_and_enforced(&scene);
}

/// `ns person` with `args` as `p`: what it prints.
fn named(p: &Person, clone: &Path, args: &[&str]) -> String {
    let (out, err, code) = ns(p, clone, &[&["person"][..], args].concat());
    assert_eq!(code, 0, "{out}{err}");
    out
}

#[test]
fn a_person_who_changes_their_name_keeps_what_they_signed_and_goes_on_signing() {
    let w = World::new("renamed");
    let alice = Person::new(&w.root, "alice");
    let a = w.clone("clone-a");
    let present = Presence::Confirmed;
    with(&w, &alice, &a, "attest-alice", |ctx| {
        ops::register(ctx, present, Some("alice"), "laptop", None).expect("alice registers")
    });
    assert!(named(&alice, &a, &[]).starts_with("name alice\n"));
    let signs = || {
        with(&w, &alice, &a, "attest-alice", |ctx| {
            ops::record(ctx, Signer::Person(present), &approve_plan()).expect("she approves it")
        })
        .signed
    };
    let earlier = signs();

    named(&alice, &a, &["--name", "Ada", "--computer", "laptop"]);
    let later = signs();
    // The plan's own record names her as she is known now.
    let ada = Actor::new("Ada", "laptop");
    approve_in_record(&a, &ada);

    let (report, own) = with(&w, &alice, &a, "attest-view", |ctx| {
        (
            ops::verify(ctx).expect("verify"),
            ops::own_names(ctx).expect("her names"),
        )
    });
    for signed in [&earlier, &later] {
        assert_eq!(
            of(&report, &signed.payload.action_id),
            Verification::Verified,
            "{report:?}"
        );
    }
    assert_eq!(
        (earlier.who(), later.who()),
        (Actor::new("alice", ""), Actor::new("alice", "laptop"))
    );
    assert_eq!(
        report.actions.len(),
        2,
        "the record's line is the action she signed: {report:?}"
    );
    assert!(own.contains("alice") && own.contains("Ada"));
    assert!(!report
        .actions
        .iter()
        .any(|c| own.iter().any(|name| ops::alerts_for(name, c))));

    // Under her new name she registers a key of its own, and signs with it from then on.
    let renamed = with(&w, &alice, &a, "attest-alice", |ctx| {
        ops::register(ctx, present, None, "laptop", None).expect("a key under the new name")
    });
    assert_eq!(renamed.person, "Ada");
    assert_eq!(signs().who(), ada);
    let keys = with(&w, &alice, &a, "attest-view", |ctx| {
        ops::keys(ctx).expect("the keys read")
    });
    assert_eq!(keys["person"], "Ada");
    let listed = keys["keys"].as_array().expect("a list");
    assert_eq!(listed.len(), 2);
    assert!(listed.iter().all(|k| k["mine"] == true), "{keys}");
}

#[test]
fn a_signed_action_that_goes_by_somebody_elses_name_hides_no_claim_in_it() {
    let w = World::new("claimed-name");
    let (alice, mallory) = (
        Person::new(&w.root, "alice"),
        Person::new(&w.root, "mallory"),
    );
    let a = w.clone("clone-a");
    let present = Presence::Confirmed;
    for (person, name, writer) in [
        (&alice, "alice", "attest-alice"),
        (&mallory, "mallory", "attest-mallory"),
    ] {
        with(&w, person, &a, writer, |ctx| {
            ops::register(ctx, present, Some(name), "laptop", None).expect("a key is registered")
        });
    }
    named(&mallory, &a, &["--name", "alice"]);
    let made = with(&w, &mallory, &a, "attest-mallory", |ctx| {
        ops::record(ctx, Signer::Person(present), &approve_plan()).expect("mallory signs")
    });
    assert_eq!(made.signed.goes_by.as_deref(), Some("alice"));
    approve_in_record(&a, &Actor::new("alice", ""));

    let report = with(&w, &alice, &a, "attest-view", |ctx| {
        ops::verify(ctx).expect("verify")
    });
    let claims: Vec<Verification> = report
        .actions
        .iter()
        .filter(|c| c.payload.actor == "alice")
        .map(|c| c.verdict.verification)
        .collect();
    assert_eq!(claims, [Verification::Unsigned], "{report:?}");
}

#[test]
fn a_name_kept_with_the_signing_keys_is_the_persons_name() {
    let w = World::new("earlier-name");
    let alice = Person::new(&w.root, "alice");
    let a = w.clone("clone-a");
    let trust = alice.vault.folder().join("trust.json");
    fs::create_dir_all(alice.vault.folder()).expect("her folder is made");
    crate::support::write_record(&trust, "{\"person\":\"alice\",\"keys\":[]}\n")
        .expect("the store is written");
    assert!(named(&alice, &a, &[]).starts_with("name alice\n"));
    let refused = with(&w, &alice, &a, "attest-alice", |ctx| {
        ops::register(ctx, Presence::Confirmed, Some("Ada"), "laptop", None)
    });
    assert!(matches!(refused, Err(AttestError::Invalid(_))));
    let key = with(&w, &alice, &a, "attest-alice", |ctx| {
        ops::register(ctx, Presence::Confirmed, None, "laptop", None).expect("she registers")
    });
    assert_eq!(key.person, "alice");
    // It is kept once: with her own setting, no longer with the keys.
    let store = crate::support::read_record(&trust).expect("the store reads");
    assert!(!store.contains("alice\""), "{store}");
    assert!(named(&alice, &a, &[]).starts_with("name alice\n"));
}
