//! `ns character`: who an agent of a shift acts as, one of its skills read when the work calls for
//! it, every agent a punch list names with what it would work as, and the person's own characters.

use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::PathBuf;

use nightshift_domain::agent_line;
use nightshift_domain::assignment::{skill_words, Assignment, Chosen};
use nightshift_domain::character::Character;
use nightshift_domain::skill::SkillRef;
use nightshift_infra::cast;
use nightshift_infra::plans;
use nightshift_infra::site::Site;
use nightshift_infra::workspace::workspace_root;

use crate::app::characters::{self, CharacterError};
use crate::app::settings;
use crate::casting;
use nightshift_domain::assignment_resolve::Problem;

const USAGE: &str = include_str!("../../usage/character.txt");

/// What the command does, by the word after its name.
const SKILL: &str = "skill";
const LIST: &str = "list";
const ALL: &str = "all";
const NEW: &str = "new";

#[derive(Default)]
struct Args {
    project: Option<String>,
    shift: Option<String>,
    plan: Option<String>,
    name: Option<String>,
    text: Option<String>,
    /// What is left: the word, then the skill and the file.
    words: Vec<String>,
}

fn usage_error(message: &str) -> u8 {
    eprintln!("character: {message}");
    2
}

fn parse(args: &[String]) -> Result<Args, u8> {
    let mut out = Args::default();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let slot = match arg.as_str() {
            "--project" => &mut out.project,
            "--shift" => &mut out.shift,
            "--plan" => &mut out.plan,
            "--name" => &mut out.name,
            "--text" => &mut out.text,
            "-h" | "--help" => {
                print!("{USAGE}");
                return Err(0);
            }
            flag if flag.starts_with("--") => {
                return Err(usage_error(&format!("unknown argument: {flag}")))
            }
            word => {
                out.words.push(word.to_owned());
                continue;
            }
        };
        let Some(value) = rest.next() else {
            return Err(usage_error(&format!("{arg} needs a value")));
        };
        *slot = Some(value.clone());
    }
    Ok(out)
}

fn refused(why: &str) -> u8 {
    eprintln!("character: {why}");
    1
}

/// The role of the agent of `site`, and who it acts as.
fn given(site: &Site) -> Result<String, String> {
    cast::may_ask(site)?;
    let name = site.selected_shift().unwrap_or_default();
    let role = match site.parent_shift() {
        Some(shift) => format!("{} in the shift {shift}", agent_line::words(&name)),
        None => format!("the Coordinator of the shift {name}"),
    };
    let brief = cast::brief(site)?;
    Ok(if brief.is_empty() {
        format!(
            "You are {role}. You act as no character here and have no skills beside your own.\n"
        )
    } else {
        format!("You are {role}.\n\n{brief}\n")
    })
}

/// The skill `named`, its instructions or one file of it, as the agent of `site` has it.
fn skill(site: &Site, named: &str, file: Option<&str>) -> Result<Vec<u8>, String> {
    cast::may_ask(site)?;
    let asked = SkillRef::read(named)
        .ok_or_else(|| format!("{named} names no skill: write its source/key"))?;
    let kept = cast::own_skill(site, &asked)?;
    if let Some(file) = file {
        return kept.file(file);
    }
    let mut out = kept.package()?.instructions + "\n";
    let files = kept.files()?;
    if !files.is_empty() {
        // Writing to a String cannot fail.
        let _ = write!(
            out,
            "\nFiles of this skill, in {}:\n",
            kept.folder.display()
        );
        for f in files {
            let _ = writeln!(out, "- {f}");
        }
    }
    Ok(out.into_bytes())
}

/// Every agent the punch list of `site`, or of the waiting plan `plan`, names.
fn list(site: &Site, plan: Option<&str>) -> Result<String, String> {
    let file = match plan {
        Some(plan) => plans::list_of(site, plan)
            .ok_or_else(|| format!("no plan called {plan} waits in this project"))?,
        None => site
            .path("punch-list")
            .ok_or("this layout keeps no punch list")?,
    };
    let text =
        fs::read_to_string(&file).map_err(|e| format!("reading {} failed: {e}", file.display()))?;
    let (seen, misread) = casting::all(site, &text, None)?;
    let mut out = String::new();
    for s in &seen {
        let who = casting::words(&s.place);
        let said = s.who.assignment().to_string();
        let said = if said.is_empty() {
            "as the Coordinator chooses".to_owned()
        } else {
            said
        };
        let _ = writeln!(out, "{who}: {said}");
        for p in s.who.problems.iter().filter(|p| **p != Problem::NoHost) {
            let _ = writeln!(out, "  problem: {p}");
        }
    }
    for m in &misread {
        let _ = writeln!(out, "problem: {m}");
    }
    if out.is_empty() {
        out.push_str("The punch list names no agent.\n");
    }
    Ok(out)
}

/// How a punch list's line names `character`.
fn named(character: &Character) -> String {
    Assignment {
        character: Some(Chosen::Character {
            id: character.id.clone(),
            name: character.name.clone(),
        }),
        ..Assignment::default()
    }
    .to_string()
}

/// The person's characters that take new work, as a line names each, and the skills they can have.
fn all() -> Result<String, String> {
    let own = casting::Own::read()?;
    let mut out = String::new();
    for c in own.book.characters.iter().filter(|c| !c.retired) {
        let _ = writeln!(out, "character\t{}", named(c));
    }
    for s in &own.skills.skills {
        let _ = writeln!(
            out,
            "skill\t{}\t{}",
            skill_words(&s.skill),
            s.description.replace(['\t', '\n'], " ")
        );
    }
    if out.is_empty() {
        out.push_str("There is no character and no skill yet.\n");
    }
    Ok(out)
}

/// Make a character of the person's own, and say how a line names it.
fn new(name: &str, text: &str) -> Result<String, String> {
    let text = if text == "-" {
        std::io::read_to_string(std::io::stdin()).map_err(|e| format!("reading the text: {e}"))?
    } else {
        text.to_owned()
    };
    let store = nightshift_infra::app_store::AppStore::open(&settings::folder()?)?;
    match characters::create_in(&store, name, text.trim()) {
        Ok(made) => Ok(format!("ok new {}\n", named(&made))),
        Err(
            CharacterError::Unknown(why)
            | CharacterError::Invalid(why)
            | CharacterError::Store(why),
        ) => Err(why),
    }
}

/// The person's own characters, which no project keeps; `None` for another word.
fn own(a: &Args) -> Option<Result<String, String>> {
    let words: Vec<&str> = a.words.iter().map(String::as_str).collect();
    match (words.as_slice(), &a.name, &a.text) {
        ([ALL], None, None) => Some(all()),
        ([NEW], Some(name), text) => Some(new(name, text.as_deref().unwrap_or_default())),
        _ => None,
    }
}

/// `ns character [skill SOURCE/KEY [FILE] | list | all | new] [--shift NAME | --plan NAME]
/// [--project DIR]`.
pub fn run(args: &[String]) -> u8 {
    let a = match parse(args) {
        Ok(a) => a,
        Err(code) => return code,
    };
    if let Some(said) = own(&a) {
        return match said {
            Ok(text) => {
                print!("{text}");
                0
            }
            Err(why) => refused(&why),
        };
    }
    if a.name.is_some() || a.text.is_some() {
        return usage_error("--name and --text go with new, which needs --name");
    }
    let project = a
        .project
        .as_ref()
        .map_or_else(super::host_project, PathBuf::from);
    let Ok(workspace) = workspace_root(&project) else {
        return refused(&format!("no workspace at {}", project.display()));
    };
    let words: Vec<&str> = a.words.iter().map(String::as_str).collect();
    if a.plan.is_some() && (words != [LIST] || a.shift.is_some()) {
        return usage_error("--plan goes with list, and without --shift");
    }
    let site = if a.plan.is_some() {
        Site::open(&workspace, None)
            .map(|s| s.for_shift(""))
            .map_err(|e| e.to_string())
    } else {
        Site::choose(&workspace, a.shift.clone())
    };
    let said = site.and_then(|site| match words.as_slice() {
        [] => given(&site).map(String::into_bytes).map(Some),
        [SKILL, named] => skill(&site, named, None).map(Some),
        [SKILL, named, file] => skill(&site, named, Some(file)).map(Some),
        [LIST] => list(&site, a.plan.as_deref())
            .map(String::into_bytes)
            .map(Some),
        _ => Ok(None),
    });
    match said {
        Ok(Some(bytes)) => match std::io::stdout().write_all(&bytes) {
            Ok(()) => 0,
            Err(e) => refused(&format!("it could not be printed: {e}")),
        },
        Ok(None) => {
            usage_error("use no word, skill SOURCE/KEY [FILE], list, all, or new --name NAME")
        }
        Err(why) => refused(&why),
    }
}
