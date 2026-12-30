//! `ns sign-ask`: keep the act a chat will sign, so the person's yes can bind to it.

use crate::attestation::{self, Shown};
use crate::project::person;
use crate::project::site::Site;
use crate::project::workspace::workspace_root;

const USAGE: &str = include_str!("../../usage/sign-ask.txt");

const DONE: u8 = 0;
const FAILED: u8 = 1;
const REFUSED: u8 = 2;

fn fail(code: u8, message: &str) -> u8 {
    eprintln!("sign-ask: {message}");
    code
}

/// The arguments of one call.
struct Args {
    project: Option<String>,
    action: Option<String>,
    targets: Vec<String>,
    outcome: Option<String>,
    question: Option<String>,
    answered: bool,
    conversation: String,
}

fn parse(raw: &[String]) -> Result<Args, String> {
    let mut args = Args {
        project: None,
        action: None,
        targets: Vec::new(),
        outcome: None,
        question: None,
        answered: false,
        conversation: String::new(),
    };
    let mut i = 0;
    while i < raw.len() {
        let a = &raw[i];
        if a == "-h" || a == "--help" {
            print!("{USAGE}");
            return Err("help".into());
        }
        if a == "--answered" {
            args.answered = true;
            i += 1;
            continue;
        }
        let Some(name) = a.strip_prefix("--") else {
            return Err(format!("unknown argument: {a}"));
        };
        let value = raw
            .get(i + 1)
            .ok_or_else(|| format!("{a} needs a value"))?
            .clone();
        match name {
            "project" => args.project = Some(value),
            "action" => args.action = Some(value),
            "target" => args.targets.push(value),
            "outcome" => args.outcome = Some(value),
            "conversation" => args.conversation = value,
            "question" => args.question = Some(value),
            other => return Err(format!("unknown argument: --{other}")),
        }
        i += 2;
    }
    Ok(args)
}

fn site(project: Option<&str>) -> Result<Site, String> {
    let project = project.map_or_else(super::default_project, std::path::PathBuf::from);
    let host = crate::system::fs::resolved(&project)
        .map_err(|_| format!("cannot cd to {}", project.display()))?;
    let workspace = workspace_root(&host).map_err(|e| e.to_string())?;
    Site::open(&workspace, None).map_err(|e| format!("the layout table cannot be read: {e}"))
}

/// `ns sign-ask --answered [--conversation ID]`: sign, as the person, what they said yes to.
fn answered(args: &Args) -> u8 {
    let site = match site(args.project.as_deref()) {
        Ok(s) => s,
        Err(e) => return fail(FAILED, &e),
    };
    match attestation::sign_answered(&site, &args.conversation) {
        Ok(req) => {
            println!("ok signed {} as the person", req.targets.join(", "));
            DONE
        }
        Err(why) => fail(REFUSED, &why),
    }
}

/// `ns sign-ask --action KEY --target ID [--target ID] --outcome TEXT --question TEXT`.
pub fn run(raw: &[String]) -> u8 {
    let args = match parse(raw) {
        Ok(a) => a,
        Err(e) if e == "help" => return DONE,
        Err(e) => return fail(FAILED, &e),
    };
    if !person::signing_on() {
        return fail(
            REFUSED,
            "signing is off: nothing is asked and nothing is signed",
        );
    }
    if args.answered {
        return answered(&args);
    }
    let (Some(action), Some(outcome), Some(question)) = (
        args.action.as_deref(),
        args.outcome.as_deref(),
        args.question.as_deref(),
    ) else {
        return fail(
            FAILED,
            "needs --action, at least one --target, --outcome and --question",
        );
    };
    if args.targets.is_empty() {
        return fail(
            FAILED,
            "needs --action, at least one --target, --outcome and --question",
        );
    }
    let site = match site(args.project.as_deref()) {
        Ok(s) => s,
        Err(e) => return fail(FAILED, &e),
    };
    let shown: Shown = match attestation::shown_of(&site, action, &args.targets, outcome, question)
    {
        Ok(s) => s,
        Err(e) => return fail(REFUSED, &e),
    };
    let session = attestation::session_here().0;
    if let Err(e) = attestation::ask(&site, &session, &shown) {
        return fail(REFUSED, &e);
    }
    println!("{question}");
    DONE
}
