//! `ns person`: the name the person's records carry, the name they give the computer, and whether
//! what they do is signed. All are the person's own for every project and live in their user
//! folder. Exit 0 printed or kept, 1 refused, 2 usage.

use std::path::{Path, PathBuf};

use crate::app::person::{self as app_person, PersonError};
use crate::attestation::{confirm_in_terminal, Presence};
use crate::checkout::git;
use crate::project::paths;
use crate::project::person::{self, Nameless, Setting, SignKind, SignPatch};
use crate::project::site::Site;
use crate::project::workspace::workspace_root;

const USAGE: &str = include_str!("../../usage/person.txt");

struct Args {
    project: PathBuf,
    name: Option<String>,
    computer: Option<String>,
    signing: SignPatch,
}

impl Args {
    fn changes_signing(&self) -> bool {
        self.signing.sign_what_i_do.is_some() || !self.signing.sign_kinds.is_empty()
    }
}

fn on_off(flag: &str, value: &str) -> Result<bool, u8> {
    match value {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => {
            eprintln!("person: {flag} is on or off, not {value}");
            Err(2)
        }
    }
}

fn parse(args: &[String]) -> Result<Args, u8> {
    let usage = |message: &str| {
        eprintln!("person: {message}");
        2
    };
    let mut a = Args {
        project: super::default_project(),
        name: None,
        computer: None,
        signing: SignPatch::default(),
    };
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print!("{USAGE}");
                return Err(2);
            }
            flag @ ("--project" | "--name" | "--computer" | "--sign" | "--sign-decisions"
            | "--sign-plans" | "--sign-starts" | "--sign-reviews") => {
                let value = rest
                    .next()
                    .ok_or_else(|| usage(&format!("{flag} needs a value")))?;
                match flag {
                    "--project" => a.project = value.into(),
                    "--name" => a.name = Some(value.clone()),
                    "--computer" => a.computer = Some(value.clone()),
                    "--sign" => a.signing.sign_what_i_do = Some(on_off(flag, value)?),
                    kind => {
                        let on = on_off(flag, value)?;
                        a.signing.sign_kinds.extend(
                            SignKind::ALL
                                .into_iter()
                                .filter(|k| kind.strip_prefix("--sign-") == Some(k.word()))
                                .map(|k| (k, on)),
                        );
                    }
                }
            }
            other => return Err(usage(&format!("unknown argument: {other}"))),
        }
    }
    Ok(a)
}

/// The Git user name used in `project` while no name is set.
fn git_name(project: &Path) -> String {
    workspace_root(project)
        .ok()
        .and_then(|workspace| Site::open(&workspace, None).ok())
        .map_or_else(|| git::user_name_in(project), |site| git::user_name(&site))
}

/// One value as a line: `what`, then the value or the word that says there is none.
fn say(what: &str, value: &str, none: &str) {
    println!("{what} {}", if value.is_empty() { none } else { value });
}

fn on_word(on: bool) -> &'static str {
    if on {
        "on"
    } else {
        "off"
    }
}

fn print_setting(set: &Setting, git: &str, fingerprint: &str) {
    say("name", &set.name, "not set");
    say("computer", &set.computer, "not set");
    say("git", git, "none");
    say("sign", on_word(set.sign_what_i_do), "off");
    for kind in SignKind::ALL {
        say(kind.word(), on_word(set.sign_kinds.contains(&kind)), "off");
    }
    say("fingerprint", fingerprint, "none");
}

/// The person at their own terminal, as the key commands ask.
fn present() -> Result<Presence, u8> {
    confirm_in_terminal("Change Sign what I do").ok_or_else(|| {
        super::refuse(
            "sign Sign what I do is changed only by you, at your own terminal",
            Some(
                "turn it on in the app's Settings, or run ns person --sign on in a terminal and confirm",
            ),
        )
    })
}

fn signing_refused(e: PersonError) -> u8 {
    match e {
        PersonError::Invalid(why) | PersonError::Failed(why) => {
            super::refuse(&format!("sign {why}"), None)
        }
        PersonError::NotByPerson => super::refuse(
            "sign Sign what I do is changed only by you, at your own terminal",
            Some("turn it on in the app's Settings"),
        ),
    }
}

/// `ns person`.
pub fn run(args: &[String]) -> u8 {
    let a = match parse(args) {
        Ok(a) => a,
        Err(code) => return code,
    };
    let Some(folder) = paths::user_folder() else {
        return super::refuse(
            "name there is no user folder to keep it in",
            Some("set HOME, or APPDATA on Windows"),
        );
    };
    if a.changes_signing() {
        if let Err(code) = present() {
            return code;
        }
    }
    if a.name.is_some() || a.computer.is_some() {
        if let Err(nameless) = person::change(&folder, a.name.as_deref(), a.computer.as_deref()) {
            return super::refuse(&nameless.what(), Some(nameless.repair()));
        }
    }
    let setting = if a.changes_signing() {
        match app_person::apply_signing(&a.signing, Presence::Confirmed) {
            Ok((set, made)) => {
                if made == Some(true) {
                    println!("key made");
                }
                Ok(set)
            }
            Err(e) => return signing_refused(e),
        }
    } else {
        person::read(&folder).map_err(Nameless::Failed)
    };
    match setting {
        Ok(set) => match app_person::fingerprint() {
            Ok(code) => {
                print_setting(&set, &git_name(&a.project), code.as_deref().unwrap_or(""));
                0
            }
            Err(e) => signing_refused(e),
        },
        Err(nameless) => super::refuse(&nameless.what(), Some(nameless.repair())),
    }
}
