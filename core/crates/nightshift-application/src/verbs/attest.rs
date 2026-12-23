//! `ns verify`, `ns sign`, `ns dispute` and `ns keys`: attributed actions and the keys behind them
//! on the command line. A person's own key signs only after they confirm in a terminal; an agent
//! signs with its session's granted key, never the person's.

use std::io::{BufRead as _, IsTerminal as _};

use serde_json::Value;

use crate::attestation::{
    self as ops, ActionRequest, AttestError, Checked, Context, GrantRequest, Presence, Signer,
};
use crate::ports::SshKeygen;
use nightshift_domain::attestation::{Agent, Character, Role};
use nightshift_domain::fits::AGENT;
use nightshift_domain::person::Actor;
use nightshift_infra::attestation::Vault;
use nightshift_infra::cast;
use nightshift_infra::site::Site;
use nightshift_infra::workspace::workspace_root;

const VERIFY_USAGE: &str = include_str!("../../usage/verify.txt");
const SIGN_USAGE: &str = include_str!("../../usage/sign.txt");
const DISPUTE_USAGE: &str = include_str!("../../usage/dispute.txt");
const KEYS_USAGE: &str = include_str!("../../usage/keys.txt");

/// A verb's exit: done, a usage or system failure, refused as asked, a rule's signature unmet.
const DONE: u8 = 0;
const FAILED: u8 = 1;
const REFUSED: u8 = 2;
const RULE_UNMET: u8 = 3;

/// The words a person types to confirm in a terminal.
const CONFIRM_WORD: &str = "yes";

/// The arguments of one call: `--name value` options, bare flags and positional words.
#[derive(Default)]
struct Args {
    options: Vec<(String, String)>,
    flags: Vec<String>,
    words: Vec<String>,
}

impl Args {
    fn parse(args: &[String], flags: &[&str]) -> Result<Self, String> {
        let mut out = Self::default();
        let mut i = 0;
        while i < args.len() {
            let a = &args[i];
            if flags.contains(&a.as_str()) {
                out.flags.push(a.clone());
                i += 1;
            } else if let Some(name) = a.strip_prefix("--") {
                let v = args
                    .get(i + 1)
                    .ok_or_else(|| format!("{a} needs a value"))?;
                out.options.push((name.to_owned(), v.clone()));
                i += 2;
            } else {
                out.words.push(a.clone());
                i += 1;
            }
        }
        Ok(out)
    }

    fn one(&self, name: &str) -> Option<&str> {
        self.options
            .iter()
            .rev()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    fn all(&self, name: &str) -> Vec<String> {
        self.options
            .iter()
            .filter(|(n, _)| n == name)
            .map(|(_, v)| v.clone())
            .collect()
    }

    fn flag(&self, name: &str) -> bool {
        self.flags.iter().any(|f| f == name)
    }

    /// Refuse any option not in `known`.
    fn only(&self, known: &[&str]) -> Result<(), String> {
        match self
            .options
            .iter()
            .find(|(n, _)| !known.contains(&n.as_str()))
        {
            Some((n, _)) => Err(format!("unknown argument: --{n}")),
            None => Ok(()),
        }
    }
}

fn fail(verb: &str, code: u8, message: &str) -> u8 {
    eprintln!("{verb}: {message}");
    code
}

fn refused(verb: &str, e: &AttestError) -> u8 {
    let code = if matches!(e, AttestError::Failed(_)) {
        FAILED
    } else {
        REFUSED
    };
    fail(verb, code, e.message())
}

fn site(args: &Args) -> Result<Site, String> {
    let project = args
        .one("project")
        .map_or_else(super::default_project, std::path::PathBuf::from);
    let host = nightshift_infra::paths::resolved(&project)
        .map_err(|_| format!("cannot cd to {}", project.display()))?;
    let workspace = workspace_root(&host).map_err(|e| e.to_string())?;
    Site::open(&workspace, None).map_err(|e| format!("the layout table cannot be read: {e}"))
}

/// Run `work` with the person's context for the project `args` name.
fn with_context(verb: &str, args: &Args, work: impl FnOnce(&Context<'_>) -> u8) -> u8 {
    let site = match site(args) {
        Ok(s) => s,
        Err(e) => return fail(verb, FAILED, &e),
    };
    let vault = match Vault::here() {
        Ok(v) => v,
        Err(e) => return fail(verb, FAILED, &e),
    };
    let signatures = SshKeygen(&vault);
    let ctx = Context {
        site: &site,
        vault: &vault,
        signatures: &signatures,
        writer: ops::writer(),
        clock: &nightshift_infra::clock::utc_moment,
    };
    work(&ctx)
}

/// The person's confirmation in a terminal; `None` when no terminal is there to ask, as for an
/// agent's call.
fn confirm(what: &str) -> Option<Presence> {
    if !std::io::stdin().is_terminal() {
        return None;
    }
    eprint!("{what}\nType {CONFIRM_WORD} to sign with your key: ");
    let mut answer = String::new();
    std::io::stdin().lock().read_line(&mut answer).ok()?;
    (answer.trim() == CONFIRM_WORD).then_some(Presence::Confirmed)
}

fn present(verb: &str, what: &str) -> Result<Presence, u8> {
    confirm(what).ok_or_else(|| {
        fail(
            verb,
            REFUSED,
            "a person's key signs only with the person present: run this in a terminal and confirm, or click it in the app",
        )
    })
}

fn print_json(v: &Value) {
    println!("{v}");
}

fn line(c: &Checked) -> String {
    let p = &c.payload;
    format!(
        "{}\t{}\t{}\t{}\t{}\t{}",
        c.verdict.verification.word(),
        p.action_id,
        p.action,
        Actor::new(p.actor.as_str(), c.computer.as_str()),
        p.targets.join(","),
        c.verdict.reason
    )
}

/// Whether the arguments ask for the verb's usage.
fn asks_help(raw: &[String]) -> bool {
    raw.iter().any(|a| a == "-h" || a == "--help")
}

/// Prints a verification report as lines: each action `only` keeps, each missing history entry,
/// each action that breaks the signing rule, and what this clone cannot know.
fn print_report(report: &ops::Report, only: Option<&dyn Fn(&Checked) -> bool>) {
    for c in report
        .actions
        .iter()
        .filter(|c| only.is_none_or(|keep| keep(c)))
    {
        println!("{}", line(c));
    }
    for m in &report.missing_history {
        println!("missing\t{m}");
    }
    for c in report.actions.iter().filter(|c| c.breaks_rule()) {
        println!(
            "enforced\t{}\t{} must carry a verified signature with its authority (signing.require)",
            c.payload.action_id, c.payload.action
        );
    }
    println!("incomplete\tthis clone knows only the roster entries and revocations it has seen");
}

/// The person signs `req`, once present to confirm it.
fn person_signer<'a>(verb: &str, req: &ActionRequest) -> Result<Signer<'a>, u8> {
    let what = format!(
        "Sign {} ({}) on {}",
        req.action,
        req.outcome,
        req.targets.join(", ")
    );
    present(verb, &what).map(Signer::Person)
}

/// Prints what recording an action did, as JSON or as one line, after any warning the rules ask
/// for.
fn print_recorded(verb: &str, done: &ops::Recorded, json: bool) {
    if let Some(w) = &done.warning {
        eprintln!("{verb}: warn {w}");
    }
    let p = &done.signed.payload;
    if json {
        print_json(&p.to_json());
        return;
    }
    let how = if done.signed.signature.is_some() {
        "signed"
    } else {
        "unsigned"
    };
    let word = if done.new { "recorded" } else { "already" };
    println!("{word}\t{}\t{how}\t{}", p.action_id, p.revision);
}

/// One listed key as a line: its id, person, kind, fingerprint and state.
fn key_line(k: &Value) -> String {
    let state = if !k["revokedAt"].is_null() {
        "revoked"
    } else if k["trustedByMe"].as_bool() == Some(true) {
        "trusted-by-me"
    } else {
        "listed"
    };
    format!(
        "{}\t{}\t{}\t{}\t{state}",
        k["keyId"].as_str().unwrap_or_default(),
        k["person"].as_str().unwrap_or_default(),
        k["kind"].as_str().unwrap_or_default(),
        k["fingerprint"].as_str().unwrap_or_default()
    )
}

/// `ns verify [--project DIR] [--json] [--alerts]`.
pub fn run_verify(raw: &[String]) -> u8 {
    const VERB: &str = "verify";
    if asks_help(raw) {
        print!("{VERIFY_USAGE}");
        return FAILED;
    }
    let args = match Args::parse(raw, &["--json", "--alerts"])
        .and_then(|a| a.only(&["project"]).map(|()| a))
    {
        Ok(a) if a.words.is_empty() => a,
        Ok(a) => return fail(VERB, FAILED, &format!("unknown argument: {}", a.words[0])),
        Err(e) => return fail(VERB, FAILED, &e),
    };
    with_context(VERB, &args, |ctx| {
        let report = match ops::verify(ctx) {
            Ok(r) => r,
            Err(e) => return refused(VERB, &e),
        };
        let mine = match ops::own_names(ctx) {
            Ok(names) => names,
            Err(e) => return refused(VERB, &e),
        };
        let alert = |c: &Checked| mine.iter().any(|name| ops::alerts_for(name, c));
        let only: Option<&dyn Fn(&Checked) -> bool> = args.flag("--alerts").then_some(&alert);
        if args.flag("--json") {
            print_json(&report.to_json(only));
        } else {
            print_report(&report, only);
        }
        if report.actions.iter().any(Checked::breaks_rule) {
            RULE_UNMET
        } else {
            DONE
        }
    })
}

fn request(args: &Args) -> Result<ActionRequest, String> {
    let role = args
        .one("role")
        .map(|r| {
            Role::parse(r).ok_or_else(|| {
                format!("--role is one of proposed, executed, escalated or approved, not {r}")
            })
        })
        .transpose()?;
    let character = match (
        args.one("character"),
        args.one("character-name"),
        args.one("controlled-by"),
    ) {
        (None, None, None) => None,
        (Some(id), Some(name), Some(by)) => Some(Character {
            id: id.to_owned(),
            name: name.to_owned(),
            controlled_by: by.to_owned(),
        }),
        _ => return Err("--character, --character-name and --controlled-by go together".into()),
    };
    // An agent the app started is its conversation, which is what the person grants a key to.
    let session = args.one("agent-session").map(str::to_owned).or_else(|| {
        if args.flag("--unsigned") {
            None
        } else {
            nightshift_infra::owner_request::app_conversation()
        }
    });
    let agent = match (session, args.one("host")) {
        (Some(session_id), host) => Some(Agent {
            session_id,
            host: host.unwrap_or_default().to_owned(),
            model: args.one("model").map(str::to_owned),
        }),
        (None, Some(_)) => return Err("--host names the agent of --agent-session".into()),
        (None, None) => None,
    };
    Ok(ActionRequest {
        action: args
            .one("action")
            .ok_or("--action names the action")?
            .to_owned(),
        targets: args.all("target"),
        outcome: args
            .one("outcome")
            .ok_or("--outcome says how it ended")?
            .to_owned(),
        role,
        action_id: args.one("action-id").map(str::to_owned),
        revision: args.one("revision").map(str::to_owned),
        run: args.one("shift").map(str::to_owned),
        actor: args.one("actor").map(str::to_owned),
        character,
        delegation: args.one("delegation").map(str::to_owned),
        agent,
    })
}

/// Checks the shift and the agent `req` names, which its record then keeps for good.
///
/// # Errors
/// The project has no such shift or agent, said with the ones it has.
fn check_names(site: &Site, req: &ActionRequest) -> Result<(), String> {
    if let Some(shift) = req.run.as_ref().filter(|_| site.keeps_shifts()) {
        site.known_shift(shift)?;
    }
    let host = req.agent.as_ref().map_or("", |agent| agent.host.as_str());
    if host.is_empty() {
        return Ok(());
    }
    let agents = cast::agents(site);
    if agents.iter().any(|agent| agent == host) {
        return Ok(());
    }
    Err(AGENT.refusal(host, agents))
}

/// `ns sign --action KEY --target ID… --outcome TEXT [options]`.
pub fn run_sign(raw: &[String]) -> u8 {
    const VERB: &str = "sign";
    if asks_help(raw) {
        print!("{SIGN_USAGE}");
        return FAILED;
    }
    let known = [
        "project",
        "action",
        "target",
        "outcome",
        "role",
        "action-id",
        "revision",
        "shift",
        "actor",
        "character",
        "character-name",
        "controlled-by",
        "delegation",
        "agent-session",
        "host",
        "model",
    ];
    let parsed =
        Args::parse(raw, &["--unsigned", "--json"]).and_then(|a| a.only(&known).map(|()| a));
    let (args, req) = match parsed.and_then(|a| request(&a).map(|r| (a, r))) {
        Ok(found) => found,
        Err(e) => return fail(VERB, FAILED, &e),
    };
    if args.flag("--unsigned") && req.agent.is_some() {
        return fail(
            VERB,
            FAILED,
            "an agent signs with its own key; --unsigned and --agent-session do not go together",
        );
    }
    let session = req.agent.as_ref().map(|a| a.session_id.clone());
    with_context(VERB, &args, |ctx| {
        if let Err(why) = check_names(ctx.site, &req) {
            return fail(VERB, REFUSED, &why);
        }
        let signer = if args.flag("--unsigned") {
            Signer::Unsigned
        } else if let Some(s) = &session {
            Signer::Agent(s)
        } else {
            match person_signer(VERB, &req) {
                Ok(signer) => signer,
                Err(code) => return code,
            }
        };
        match ops::record(ctx, signer, &req) {
            Ok(done) => {
                print_recorded(VERB, &done, args.flag("--json"));
                DONE
            }
            Err(e) => refused(VERB, &e),
        }
    })
}

/// `ns dispute <actionId> --reason TEXT`.
pub fn run_dispute(raw: &[String]) -> u8 {
    const VERB: &str = "dispute";
    if asks_help(raw) {
        print!("{DISPUTE_USAGE}");
        return FAILED;
    }
    let args = match Args::parse(raw, &[]).and_then(|a| a.only(&["project", "reason"]).map(|()| a))
    {
        Ok(a) => a,
        Err(e) => return fail(VERB, FAILED, &e),
    };
    let ([id], Some(reason)) = (args.words.as_slice(), args.one("reason")) else {
        return fail(VERB, FAILED, "name one action id and give --reason");
    };
    with_context(VERB, &args, |ctx| {
        let presence = match present(VERB, &format!("Dispute {id}: {reason}")) {
            Ok(p) => p,
            Err(code) => return code,
        };
        match ops::dispute(ctx, presence, id, reason) {
            Ok(done) => {
                println!("disputed\t{id}\t{}", done.signed.payload.action_id);
                DONE
            }
            Err(e) => refused(VERB, &e),
        }
    })
}

/// The changes `ns keys` makes.
const KEY_CHANGES: [&str; 6] = ["register", "endorse", "revoke", "rotate", "trust", "grant"];

/// Makes the change of a key `op` names, once the person confirms it: what it did, or the exit
/// status of its refusal.
fn keys_change(ctx: &Context<'_>, args: &Args, op: &str, rest: &[String]) -> Result<String, u8> {
    const VERB: &str = "keys";
    let what = match op {
        "register" => format!(
            "Register a new key for {}",
            args.one("person").unwrap_or("you")
        ),
        "grant" => format!(
            "Grant session {} a key for {}",
            args.one("agent-session").unwrap_or_default(),
            args.one("actions").unwrap_or_default()
        ),
        other => format!("{other} {}", rest.join(" ")),
    };
    let asked = || present(VERB, &what);
    let done: Result<String, AttestError> = match (op, rest) {
        ("register", []) => ops::register(
            ctx,
            asked()?,
            args.one("person"),
            args.one("label").unwrap_or("device"),
            args.one("recovery"),
        )
        .map(|k| {
            let fp = nightshift_domain::roster::fingerprint(&k.public_key).unwrap_or_default();
            format!("registered\t{}\t{fp}\ncompare\tread this fingerprint to the people who verify your work, over a channel other than this repository", k.key_id)
        }),
        ("endorse", [id]) => ops::endorse(ctx, asked()?, id).map(|_| format!("endorsed\t{id}")),
        ("revoke", [id]) => ops::revoke(ctx, asked()?, id, args.one("uncertain-since"), None)
            .map(|_| format!("revoked\t{id}")),
        ("rotate", [id]) => ops::rotate(ctx, asked()?, id).map(|k| format!("rotated\t{id}\t{}", k.key_id)),
        ("trust", [id, fp]) => ops::trust_key(ctx, asked()?, id, fp).map(|()| format!("trusted\t{id}")),
        ("grant", []) => {
            let actions: Vec<String> = args
                .one("actions")
                .unwrap_or_default()
                .split(',')
                .map(str::trim)
                .filter(|a| !a.is_empty())
                .map(str::to_owned)
                .collect();
            ops::grant(
                ctx,
                asked()?,
                &GrantRequest {
                    session: args.one("agent-session").unwrap_or_default(),
                    actions: &actions,
                    until: args.one("until"),
                    delegation: args.one("delegation"),
                },
            )
            .map(|k| format!("granted\t{}\t{}", k.key_id, k.session.unwrap_or_default()))
        }
        _ => {
            let why = if KEY_CHANGES.contains(&op) {
                format!("{op} takes other arguments; see ns keys --help")
            } else {
                super::no_action(op, &KEY_CHANGES)
            };
            return Err(fail(VERB, FAILED, &why));
        }
    };
    done.map_err(|e| refused(VERB, &e))
}

/// `ns keys [--json]`, or `ns keys register|endorse|revoke|rotate|trust|grant …`.
pub fn run_keys(raw: &[String]) -> u8 {
    const VERB: &str = "keys";
    if asks_help(raw) {
        print!("{KEYS_USAGE}");
        return FAILED;
    }
    let known = [
        "project",
        "person",
        "label",
        "recovery",
        "uncertain-since",
        "agent-session",
        "actions",
        "until",
        "delegation",
    ];
    let args = match Args::parse(raw, &["--json"]).and_then(|a| a.only(&known).map(|()| a)) {
        Ok(a) => a,
        Err(e) => return fail(VERB, FAILED, &e),
    };
    with_context(VERB, &args, |ctx| {
        if let Some((op, rest)) = args.words.split_first() {
            return match keys_change(ctx, &args, op, rest) {
                Ok(said) => {
                    println!("{said}");
                    DONE
                }
                Err(code) => code,
            };
        }
        let listed = match ops::keys(ctx) {
            Ok(v) => v,
            Err(e) => return refused(VERB, &e),
        };
        if args.flag("--json") {
            print_json(&listed);
            return DONE;
        }
        for k in listed["keys"].as_array().into_iter().flatten() {
            println!("{}", key_line(k));
        }
        DONE
    })
}
