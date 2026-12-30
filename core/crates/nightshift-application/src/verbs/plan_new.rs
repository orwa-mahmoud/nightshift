//! `ns plan-new`: start a named plan from the shipped template, or from a shift's open items.

use crate::planning::plans::{start_with, Picks, Source};
use crate::project::site::Site;
use crate::project::workspace::{no_records, records_folder, workspace_root};
use crate::system::fs::OnDisk as _;
use nightshift_domain::assignment::switches;

const USAGE: &str = include_str!("../../usage/plan-new.txt");

fn fail(message: &str, code: u8) -> u8 {
    eprintln!("plan-new: {message}");
    code
}

pub fn run(args: &[String]) -> u8 {
    let asked = match parse(args) {
        Ok(asked) => asked,
        Err(code) => return code,
    };
    if asked.project.is_empty() {
        return fail("--project is required", 1);
    }
    let (name, from_run) = (
        asked.name.replace(['\r', '\n'], ""),
        asked.from_run.replace(['\r', '\n'], ""),
    );
    let source = match source(&name, &from_run, asked.from_set) {
        Ok(source) => source,
        Err(code) => return code,
    };
    let site = match site(&asked.project) {
        Ok(site) => site,
        Err(code) => return code,
    };
    let picks = Picks {
        contract: asked.contract.clone(),
        item_template: asked.item_template.clone(),
        profile: asked.profile.clone(),
        skills: match asked.skills.as_deref().map(switches).transpose() {
            Ok(skills) => skills.unwrap_or_default(),
            Err(why) => return fail(&format!("--skills: {why}"), 1),
        },
    };
    match start_with(&site, &source, &picks) {
        Ok(started) => {
            println!("{}", started.line(&site));
            0
        }
        Err((code, message)) => {
            eprintln!("refuse plan-new {message}");
            code
        }
    }
}

/// What `ns plan-new` is asked: the project, the plan's name, and the shift whose open items it
/// starts from, with whether `--from-shift` was given at all; for a new plan, the plan contract
/// and plan item template it takes, by their catalog keys; the profile it chooses; and the skills its
/// coordinator works with, in the words of its line.
struct Asked {
    project: String,
    name: String,
    from_run: String,
    from_set: bool,
    contract: Option<String>,
    item_template: Option<String>,
    profile: Option<String>,
    skills: Option<String>,
}

/// What the arguments ask; the exit status when they ask for the usage or are not ones the verb
/// takes.
fn parse(args: &[String]) -> Result<Asked, u8> {
    let mut asked = Asked {
        project: String::new(),
        name: String::new(),
        from_run: String::new(),
        from_set: false,
        contract: None,
        item_template: None,
        profile: None,
        skills: None,
    };
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--project" | "--name" | "--from-shift" | "--contract" | "--item-template"
            | "--profile" | "--skills" => {
                let Some(value) = args.get(i + 1) else {
                    return Err(fail(&format!("{arg} needs a value"), 1));
                };
                match arg {
                    "--project" => value.clone_into(&mut asked.project),
                    "--name" => value.clone_into(&mut asked.name),
                    "--contract" => asked.contract = Some(value.trim().to_owned()),
                    "--item-template" => asked.item_template = Some(value.trim().to_owned()),
                    "--profile" => asked.profile = Some(value.trim().to_owned()),
                    "--skills" => asked.skills = Some(value.trim().to_owned()),
                    _ => {
                        asked.from_set = true;
                        value.clone_into(&mut asked.from_run);
                    }
                }
                i += 2;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return Err(1);
            }
            other => return Err(fail(&format!("unknown argument: {other}"), 1)),
        }
    }
    Ok(asked)
}

/// Where the plan starts: from the shift named, or from the template under the name given; exactly
/// one of the two.
fn source<'a>(name: &'a str, from_run: &'a str, from_set: bool) -> Result<Source<'a>, u8> {
    let blank = |s: &str| s.trim().is_empty();
    if from_set && blank(from_run) {
        return Err(fail("--from-shift needs a value", 1));
    }
    if !blank(from_run) && !blank(name) {
        return Err(fail("pass --name or --from-shift, not both", 1));
    }
    if blank(from_run) && blank(name) {
        return Err(fail("--name is required", 1));
    }
    Ok(if blank(from_run) {
        Source::Name(name)
    } else {
        Source::Run(from_run)
    })
}

/// The site of the workspace at `project`, which must hold a real records folder.
fn site(project: &str) -> Result<Site, u8> {
    let workspace =
        workspace_root(std::path::Path::new(project)).map_err(|e| fail(&e.to_string(), 1))?;
    let no_state = || fail(&format!("{} — run Setup first", no_records(&workspace)), 1);
    let ns = records_folder(&workspace);
    if !ns.holds_folder() || ns.is_link() {
        return Err(no_state());
    }
    Site::open(&workspace, None)
        .map(|site| site.of_project())
        .map_err(|_| no_state())
}
