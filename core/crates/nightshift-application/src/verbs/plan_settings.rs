//! `ns plan-settings`: how a waiting plan's shift works (its questions, checks, length, profile, and
//! whether its work is committed and pushed) and who works it, kept in the plan's own rules beside it and
//! never in its text, as the app's plan page keeps them.

use crate::crew::cast;
use crate::planning::plan_choice;
use crate::planning::plans;
use crate::project::site::Site;
use crate::project::workspace::workspace_root;
use crate::system::lock::SHORT_WAIT;
use nightshift_domain::plan_edit::{self, Edit, Refused};
use nightshift_domain::shift_choices::{
    bugs_said, bugs_words, commit_said, commit_words, length_hours, length_words, push_said,
    push_words, Checks, Choices, Questions, Setting,
};
use nightshift_domain::team;
use nightshift_domain::worker_choice::name_ok;

const USAGE: &str = include_str!("../../usage/plan-settings.txt");

/// The word that takes the plan's own choice off, so the project's answers again.
const PROJECT: &str = "project";

fn fail(message: &str, code: u8) -> u8 {
    eprintln!("plan-settings: {message}");
    code
}

/// What the arguments ask: the project, the plan, and each setting with its words.
struct Asked {
    project: String,
    plan: String,
    said: Vec<(Setting, String)>,
    /// The lines about who works it, each with its words.
    team: Vec<(&'static str, String)>,
    /// The profile the plan takes, or `project` to follow the project's.
    profile: Option<String>,
}

fn parse(args: &[String]) -> Result<Asked, u8> {
    let mut asked = Asked {
        project: String::new(),
        plan: String::new(),
        said: Vec::new(),
        team: Vec::new(),
        profile: None,
    };
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        if matches!(arg, "-h" | "--help") {
            print!("{USAGE}");
            return Err(1);
        }
        let setting = arg.strip_prefix("--").and_then(Setting::parse);
        let line = arg.strip_prefix("--").and_then(team::line_named);
        if !matches!(arg, "--project" | "--plan" | "--profile")
            && setting.is_none()
            && line.is_none()
        {
            return Err(fail(&format!("unknown argument: {arg}"), 1));
        }
        let Some(value) = args.get(i + 1) else {
            return Err(fail(&format!("{arg} needs a value"), 1));
        };
        match (arg, setting) {
            ("--project", _) => value.clone_into(&mut asked.project),
            ("--plan", _) => value.clone_into(&mut asked.plan),
            ("--profile", _) => asked.profile = Some(value.trim().to_owned()),
            (_, setting) => {
                if let Some(setting) = setting {
                    asked.said.push((setting, value.trim().to_owned()));
                } else if let Some(line) = line {
                    asked.team.push((line, value.trim().to_owned()));
                }
            }
        }
        i += 2;
    }
    if asked.project.is_empty() || asked.plan.trim().is_empty() {
        return Err(fail("--project and --plan are required", 1));
    }
    Ok(asked)
}

/// The choices the words make, and the settings they take off; the first words nobody can read
/// are refused with the words that are.
fn choices(said: &[(Setting, String)]) -> Result<(Choices, Vec<Setting>), String> {
    let mut set = Choices::default();
    let mut off = Vec::new();
    for (setting, words) in said {
        if words.eq_ignore_ascii_case(PROJECT) {
            off.push(*setting);
            continue;
        }
        let unread = || {
            match setting {
            Setting::Questions => format!("--questions {words:?} is not one: use the default and go on, or ask, wait N minutes, then use the default, leave it open and go on, or keep waiting"),
            Setting::Checks => format!("--checks {words:?} is not one: never, once, at the end, after each item, after every N items, or every N minutes"),
            Setting::Length => format!("--length {words:?} is not one: N hours, or no limit"),
            Setting::Commit => format!("--commit {words:?} is not one: commit, or leave uncommitted"),
            Setting::Push => format!("--push {words:?} is not one: push, or do not push"),
            Setting::Bugs => format!("--bugs {words:?} is not one: fix, or note"),
        }
        };
        match setting {
            Setting::Questions => set.questions = Some(Questions::parse(words).ok_or_else(unread)?),
            Setting::Checks => set.checks = Some(Checks::parse(words).ok_or_else(unread)?),
            Setting::Length => set.hours = Some(length_hours(words).ok_or_else(unread)?),
            Setting::Commit => set.commit = Some(commit_said(words).ok_or_else(unread)?),
            Setting::Push => set.push = Some(push_said(words).ok_or_else(unread)?),
            Setting::Bugs => set.bugs = Some(bugs_said(words).ok_or_else(unread)?),
        }
    }
    Ok((set, off))
}

/// The plan at `list` without the lines a plan written earlier said its settings in, so its text
/// holds only its contract's own words. Written under the site lock, and only when it changes.
fn lines_off(site: &Site, list: &std::path::Path) -> Result<(), String> {
    rewritten(site, list, |text| {
        if Choices::of(text) == Choices::default() {
            return Ok(text.to_owned());
        }
        plan_edit::apply(text, &Choices::lines_off())
            .map_err(|why| format!("{} kept its setting lines: {why:?}", list.display()))
    })
}

/// Writes the plan at `list` as `change` makes it, under the site lock, and only when it differs.
fn rewritten(
    site: &Site,
    list: &std::path::Path,
    change: impl Fn(&str) -> Result<String, String>,
) -> Result<(), String> {
    let _held = site
        .hold(SHORT_WAIT)
        .ok_or("another writer holds the site lock; run this again")?;
    let text = crate::shift::punch_file::read(list)
        .map_err(|e| format!("{} could not be read: {e}", list.display()))?;
    let next = change(&text)?;
    if next == text {
        return Ok(());
    }
    crate::shift::punch_file::change(list, &text, &next)
        .map_err(|e| format!("{} was not written: {e}", list.display()))
}

/// The edits the lines about who works the plan ask for.
fn team_edits(site: &Site, lines: &[(&'static str, String)]) -> Result<Vec<Edit>, String> {
    let known = |name: &str| cast::known(site, name);
    lines
        .iter()
        .map(|(line, words)| {
            let words = if words.eq_ignore_ascii_case(PROJECT) {
                ""
            } else {
                words
            };
            team::line_edit(line, words, &known, &name_ok)
                .map_err(|why| format!("{line} cannot be {words:?}: {why}"))
        })
        .collect()
}

/// Has the list at `list` say who works it as `edits` do.
fn keep_team(site: &Site, list: &std::path::Path, edits: &[Edit]) -> Result<(), String> {
    rewritten(site, list, |text| {
        edits.iter().try_fold(text.to_owned(), |text, edit| {
            plan_edit::apply(&text, edit).map_err(|why| match why {
                Refused::Invalid(why) => why,
                Refused::NoItem => format!("{} did not take the line", list.display()),
            })
        })
    })
}

/// The lines the list at `list` has about who works it.
fn report_team(list: &std::path::Path) -> Result<(), String> {
    let text = crate::shift::punch_file::read(list)
        .map_err(|e| format!("{} could not be read: {e}", list.display()))?;
    let (_, own) = nightshift_domain::own_parts::taken_apart(&text);
    for (name, words) in own.team {
        println!("{name}: {words}");
    }
    Ok(())
}

/// One line a setting: the plan's own words, or that the project's answer for it; then the
/// profile.
fn report(kept: &Choices, profile: Option<&str>) {
    for setting in Setting::ALL {
        let own = match setting {
            Setting::Questions => kept.questions.map(|q| q.to_string()),
            Setting::Checks => kept.checks.map(|c| c.to_string()),
            Setting::Length => kept.hours.filter(|h| *h > 0).map(length_words),
            Setting::Commit => kept.commit.map(|on| commit_words(on).to_owned()),
            Setting::Push => kept.push.map(|on| push_words(on).to_owned()),
            Setting::Bugs => kept.bugs.map(|on| bugs_words(on).to_owned()),
        };
        let words = own.unwrap_or_else(|| "the project's".to_owned());
        println!("{}: {words}", setting.name());
    }
    println!("Profile: {}", profile.unwrap_or("the project's"));
}

/// Keeps what was asked for the plan: the settings it `set`, the ones it leaves to the project, and
/// its profile.
fn keep(
    site: &Site,
    plan: &plans::Waiting,
    asked: &Asked,
    (set, off): (&Choices, &[Setting]),
) -> Result<(), String> {
    let list = plan.list(site);
    if !asked.said.is_empty() {
        let text = crate::shift::punch_file::read(&list).unwrap_or_default();
        plan_choice::keep_settings(site, &plan.key, &text, set, off)?;
        lines_off(site, &list)?;
    }
    if let Some(profile) = &asked.profile {
        let chosen = (!profile.eq_ignore_ascii_case(PROJECT)).then_some(profile.as_str());
        plan_choice::choose_profile(site, &plan.key, chosen)?;
        plan_choice::take_profile_gates(site, &plan.key)?;
    }
    Ok(())
}

/// Who works a shift that runs or is paused changes as a plan's does; its settings have verbs of their
/// own. `why` is why no waiting plan has the name.
fn of_shift(site: &Site, asked: &Asked, edits: &[Edit], why: &str) -> u8 {
    let list = super::plan_item::started_run(site, asked.plan.trim())
        .and_then(|shift| site.for_shift(&shift).path("punch-list"));
    match list {
        Some(list) if asked.said.is_empty() && asked.profile.is_none() => {
            keep_team(site, &list, edits)
                .and_then(|()| report_team(&list))
                .map_or_else(|why| fail(&why, 2), |()| 0)
        }
        _ => fail(
            &format!(
                "{why}. The settings of a shift at work change with ns set-rule and ns extend"
            ),
            2,
        ),
    }
}

pub fn run(args: &[String]) -> u8 {
    let asked = match parse(args) {
        Ok(asked) => asked,
        Err(code) => return code,
    };
    let workspace = match workspace_root(std::path::Path::new(&asked.project)) {
        Ok(workspace) => workspace,
        Err(e) => return fail(&e.to_string(), 1),
    };
    let site = match Site::open(&workspace, None) {
        Ok(site) => site.of_project(),
        Err(e) => return fail(&format!("{e}"), 1),
    };
    let edits = match team_edits(&site, &asked.team) {
        Ok(edits) => edits,
        Err(why) => return fail(&why, 1),
    };
    let plan = match plans::named(&site, asked.plan.trim()) {
        Ok(plan) => plan,
        Err(why) => return of_shift(&site, &asked, &edits, &why),
    };
    let (set, off) = match choices(&asked.said) {
        Ok(found) => found,
        Err(why) => return fail(&why, 1),
    };
    let kept = keep(&site, &plan, &asked, (&set, &off))
        .and_then(|()| keep_team(&site, &plan.list(&site), &edits))
        .and_then(|()| plan_choice::settings(&site, &plan.key));
    match kept {
        Ok(kept) => {
            report(&kept, plan_choice::profile(&site, &plan.key).as_deref());
            report_team(&plan.list(&site)).map_or_else(|why| fail(&why, 2), |()| 0)
        }
        Err(why) => fail(&why, 2),
    }
}
