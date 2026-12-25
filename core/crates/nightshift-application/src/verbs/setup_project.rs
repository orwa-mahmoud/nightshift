//! `ns setup-project`: Setup's mechanical steps in one command, with the shipped value for every
//! choice not named: the scaffold, the rules file from its template, the work target and mode,
//! and the composition defaults. Each step is the verb a person would run, so the app's setup
//! screen and a terminal set a project up the same way. Exit 0 set up, 1 usage, 2 a step refused.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_infra::repositories::{choose, Chosen};
use nightshift_infra::rule_change::{self, Scope};
use nightshift_infra::site::Site;
use nightshift_infra::work_mode::{propose, ProposeError, WorkMode};
use nightshift_infra::worktree_cleanup;

const USAGE: &str = include_str!("../../usage/setup-project.txt");
const PREFIX: &str = "setup-project";

#[derive(Default)]
struct Opts {
    project: PathBuf,
    /// The folder a new project keeps its records in, as `ns scaffold` takes it.
    records: String,
    mode: String,
    /// The repositories a workspace works on, as `ns work-target` takes each.
    repositories: Vec<String>,
    profile: String,
    hours: String,
    execution: String,
    tooling: String,
    worktree: bool,
    /// Keep a Builder's worktree after its work is merged.
    keep_merged: bool,
}

/// Whether a yes-or-no flag is yes.
fn yes_or_no(flag: &str, value: &str) -> Result<bool, String> {
    match value {
        "yes" => Ok(true),
        "no" => Ok(false),
        other => Err(format!("{flag} is yes or no, not {other}")),
    }
}

fn parse(args: &[String]) -> Result<Opts, String> {
    let mut o = Opts::default();
    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        if matches!(flag, "-h" | "--help") {
            print!("{USAGE}");
            return Err(String::new());
        }
        let value = args
            .get(i + 1)
            .cloned()
            .ok_or_else(|| format!("{flag} needs a value"))?;
        match flag {
            "--project" => o.project = value.into(),
            "--records-folder" => o.records = value,
            "--mode" => o.mode = value,
            "--repository" => o.repositories.push(value),
            "--verificationProfile" => o.profile = value,
            "--hours" => o.hours = value,
            "--execution" => o.execution = value,
            "--toolingPolicy" => o.tooling = value,
            "--worktree" => o.worktree = yes_or_no("--worktree", &value)?,
            "--autoRemoveMergedWorktrees" => o.keep_merged = !yes_or_no(flag, &value)?,
            other => return Err(format!("unknown argument: {other}")),
        }
        i += 2;
    }
    if o.project.as_os_str().is_empty() {
        return Err("--project is required".into());
    }
    known(&o)?;
    if !o.repositories.is_empty() {
        let workspace = WorkMode::Workspace.as_str();
        if !(o.mode.is_empty() || o.mode == workspace) {
            return Err(format!("--repository goes with --mode {workspace}"));
        }
        workspace.clone_into(&mut o.mode);
    }
    Ok(o)
}

/// Every named choice is one the steps accept, so a wrong one is refused before anything is written.
fn known(o: &Opts) -> Result<(), String> {
    use nightshift_domain::defaults::{EXECUTIONS, PROFILES, TOOLING};
    let checks: [(&str, &str, &[&str]); 4] = [
        ("--mode", &o.mode, &WorkMode::ALL.map(WorkMode::as_str)),
        ("--verificationProfile", &o.profile, &PROFILES),
        ("--execution", &o.execution, &EXECUTIONS),
        ("--toolingPolicy", &o.tooling, &TOOLING),
    ];
    for (flag, given, allowed) in checks {
        if !given.is_empty() && !allowed.contains(&given) {
            return Err(format!(
                "{flag} is one of {}, not {given}",
                allowed.join(", ")
            ));
        }
    }
    if !(o.hours.is_empty() || o.hours == "null" || o.hours.bytes().all(|b| b.is_ascii_digit())) {
        return Err(format!(
            "--hours is a whole number of hours or null, not {}",
            o.hours
        ));
    }
    Ok(())
}

/// Run one verb of this same program as a step; its lines print as it runs.
fn step(verb: &str, args: &[String]) -> Result<(), String> {
    let run = super::find(verb).ok_or_else(|| format!("this core has no {verb}"))?;
    match run(args) {
        0 => Ok(()),
        code => Err(format!("{verb} refused (exit {code})")),
    }
}

/// Write the rules file from the shipped template when the project has none. Whether this command
/// wrote it.
fn rules(site: &Site) -> Result<bool, String> {
    let wrote = nightshift_infra::scaffold::rules(site)?;
    println!("{} rules.json", if wrote { "wrote" } else { "kept" });
    Ok(wrote)
}

/// Turn the shift's own worktree on in a rules file this command just wrote from the template.
fn isolate(site: &Site) -> Result<(), String> {
    const OFF: &str = "\"isolation\": \"none\"";
    let file = site.path("rules").unwrap_or_default();
    let text = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    if text.matches(OFF).count() != 1 {
        return Err("the rules file names shift.isolation in no one place; set it by hand".into());
    }
    nightshift_infra::write::replace(&file, &text.replace(OFF, "\"isolation\": \"worktree\""))
        .map_err(|e| format!("{}: {e}", file.display()))?;
    println!("set shift.isolation worktree");
    Ok(())
}

/// The choice `given` names, or `shipped` when it names none.
fn pick(given: &str, shipped: &str) -> String {
    if given.is_empty() {
        shipped.to_owned()
    } else {
        given.to_owned()
    }
}

/// The way of working asked for, or the one that fits the folder.
fn mode_of(o: &Opts, project: &Path) -> Result<String, String> {
    if !o.mode.is_empty() {
        return Ok(o.mode.clone());
    }
    propose(project)
        .map(|m| m.as_str().to_owned())
        .map_err(|e| match e {
            ProposeError::Refused(at, why) => format!(
                "Git does not work in the repository {}: {why}",
                at.display()
            ),
            ProposeError::Scratch | ProposeError::Unreadable => format!(
                "{} is a disposable scratch folder, or cannot be read",
                project.display()
            ),
        })
}

/// The verification profile and the tooling policy a project of `mode` starts with.
fn checks_of(o: &Opts, mode: &str) -> (String, String) {
    // A folder of notes has no repository toolchain: it keeps the fast profile and its own tools.
    if mode == WorkMode::Artifact.as_str() {
        return ("fast".to_owned(), "existing-tools".to_owned());
    }
    (pick(&o.profile, "fast"), pick(&o.tooling, "auto-add"))
}

fn work(o: &Opts) -> Result<PathBuf, String> {
    let project = nightshift_infra::paths::resolved(&o.project)
        .map_err(|_| format!("{} is not a folder", o.project.display()))?;
    let at = project.display().to_string();
    let mode = mode_of(o, &project)?;
    let own = |words: &[&str]| -> Vec<String> { words.iter().map(|w| (*w).to_owned()).collect() };
    let workspace = mode == WorkMode::Workspace.as_str();
    if workspace {
        let chosen: Vec<Chosen> = o.repositories.iter().map(|r| Chosen::parse(r)).collect();
        choose(&project, &chosen).map_err(|wrong| wrong.join("; "))?;
    }
    let mut scaffold = own(&["--project", &at]);
    if !o.records.is_empty() {
        scaffold.extend(own(&["--records-folder", &o.records]));
    }
    step("scaffold", &scaffold)?;
    let site = Site::open(&project, None).map_err(|e| e.to_string())?;
    let wrote_rules = rules(&site)?;
    let mut target = own(&["--project", &at, "--mode", &mode]);
    if workspace {
        for repository in &o.repositories {
            target.extend(own(&["--repository", repository]));
        }
    } else {
        target.extend(own(&["--path", &at]));
    }
    step("work-target", &target)?;
    let (profile, tooling) = checks_of(o, &mode);
    step(
        "shift-policy",
        &own(&[
            "--project",
            &at,
            "defaults-set",
            "--verificationProfile",
            &profile,
            "--hours",
            &pick(&o.hours, "null"),
            "--execution",
            &pick(&o.execution, "run-direct"),
            "--toolingPolicy",
            &tooling,
        ]),
    )?;
    if o.worktree {
        if !wrote_rules {
            return Err(
                "the project already has a rules file: set shift.isolation to worktree in it"
                    .into(),
            );
        }
        isolate(&site)?;
    }
    if o.keep_merged {
        let rule = worktree_cleanup::rule();
        rule_change::change(
            &site,
            &rule,
            Some("false"),
            Scope::Project,
            "chosen at setup",
        )?;
        println!("set {rule} false");
    }
    Ok(Path::new(&at).to_path_buf())
}

/// `ns setup-project --project DIR [choices]`.
pub fn run(args: &[String]) -> u8 {
    let o = match parse(args) {
        Ok(o) => o,
        Err(why) => {
            if !why.is_empty() {
                eprintln!("{PREFIX}: {why}");
            }
            return 1;
        }
    };
    match work(&o) {
        Ok(workspace) => {
            println!("ok setup {}", workspace.display());
            0
        }
        Err(why) => {
            println!("refuse setup {why}");
            eprintln!("{PREFIX}: {why}");
            2
        }
    }
}
