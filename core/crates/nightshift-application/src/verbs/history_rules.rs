//! `ns history-rules`: the rules that say what History cleanup keeps and drops. It prints the ones
//! in use and where they come from, saves the project's own copy, and takes that copy away again.
//! The setting that names the copy changes as `ns set-rule` changes it, so while a shift is armed
//! that part needs the owner's request. Exit 0 done, 1 usage or refused.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use nightshift_infra::history_rules::{self, Saved, SETTING};
use nightshift_infra::paths::shown;
use nightshift_infra::site::Site;

use super::set_rule;
use super::templates::{described, ground};
use crate::app::templates::rules_json;

const USAGE: &str = include_str!("../../usage/history-rules.txt");

fn fail(message: &str) -> u8 {
    eprintln!("history-rules: {message}");
    1
}

#[derive(Default, PartialEq, Eq)]
enum Action {
    #[default]
    Show,
    Save,
    Reset,
}

#[derive(Default)]
struct Args {
    action: Action,
    project: Option<PathBuf>,
    shift: Option<String>,
    from: Option<PathBuf>,
    json: bool,
}

fn parse(args: &[String]) -> Result<Args, String> {
    let mut a = Args::default();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "save" => a.action = Action::Save,
            "reset" => a.action = Action::Reset,
            "--json" => a.json = true,
            flag @ ("--project" | "--shift" | "--from") => {
                let value = rest.next().ok_or_else(|| format!("{flag} needs a value"))?;
                match flag {
                    "--project" => a.project = Some(value.into()),
                    "--shift" => a.shift = Some(value.clone()),
                    _ => a.from = Some(value.into()),
                }
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    if a.action != Action::Show && a.shift.is_some() {
        return Err("a save or a reset is for the whole project; leave --shift out".to_owned());
    }
    if a.action != Action::Save && a.from.is_some() {
        return Err("--from goes with save, which takes the rules in full from it".to_owned());
    }
    Ok(a)
}

/// The rules in use: the file they come from, how a copy of the project's own stands, then the
/// rules themselves.
fn show(plugin: &Path, site: &Site, shift: Option<&str>, json: bool) -> Result<String, String> {
    let rules = match shift {
        Some(name) => {
            super::known_shift(site, name)?;
            history_rules::in_use_by_shift(plugin, &site.for_shift(name))?
        }
        None => history_rules::in_use(plugin, site)?,
    };
    if json {
        return Ok(format!("{}\n", rules_json(site, &rules)));
    }
    let mut out = format!("{} {}\n", rules.source.key(), shown(&rules.file));
    if let Some(copy) = &rules.copy {
        out.push_str(&described(copy));
    }
    out.push('\n');
    out.push_str(&rules.text);
    Ok(out)
}

/// Make the setting name the copy at `named`, or with `None` no copy, as the command that sets a
/// rule does; its refusal says how the owner asks for it.
fn set(site: &Site, named: Option<&str>) -> Result<String, String> {
    let project = site.workspace().display().to_string();
    let value = named.unwrap_or("--unset");
    let args = [SETTING, value, "--scope", "project", "--project", &project].map(str::to_owned);
    set_rule::work(&args)
}

fn save(plugin: &Path, site: &Site, from: &Path) -> Result<String, String> {
    let text =
        fs::read_to_string(from).map_err(|e| format!("reading {} failed: {e}", from.display()))?;
    match history_rules::write_rules(plugin, site, &text)? {
        Saved::Same => Ok("the rules in use say this already; nothing was written\n".to_owned()),
        Saved::Edited(file) => Ok(format!("wrote {}\n", shown(&file))),
        Saved::Made { file, named } => {
            let file = shown(&file);
            let said = set(site, Some(&named)).map_err(|why| {
                format!("the rules are written to {file} and are not used yet: {why}")
            })?;
            Ok(format!("wrote {file}\n{said}"))
        }
    }
}

fn reset(plugin: &Path, site: &Site) -> Result<String, String> {
    let Some(copy) = history_rules::in_use(plugin, site)?.copy else {
        return Ok("the built-in rules are in use already; nothing was changed\n".to_owned());
    };
    let mut out = set(site, None)?;
    let file = shown(&copy.file);
    if history_rules::let_go(site, &copy.file)? {
        put!(out, "removed {file}\n");
    } else if copy.file.exists() {
        put!(out, "kept {file}, which is yours and is no longer used\n");
    }
    Ok(out)
}

fn work(a: Args) -> Result<String, String> {
    let (plugin, site) = ground(a.project)?;
    match a.action {
        Action::Show => show(&plugin, &site, a.shift.as_deref(), a.json),
        Action::Save => {
            let from = a.from.ok_or("save needs --from FILE, the rules in full")?;
            save(&plugin, &site, &from)
        }
        Action::Reset => reset(&plugin, &site),
    }
}

/// `ns history-rules [save --from FILE | reset] [--shift NAME] [--json] [--project DIR]`.
pub fn run(args: &[String]) -> u8 {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("{USAGE}");
        return 1;
    }
    match parse(args).and_then(work) {
        Ok(out) => {
            print!("{out}");
            0
        }
        Err(message) => fail(&message),
    }
}
