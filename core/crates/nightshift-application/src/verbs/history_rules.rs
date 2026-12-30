//! `ns history-rules`: the rules that say what History cleanup keeps and drops. It prints the ones
//! in use, with the line a report names them by, and the extra ones on top of them; it saves the
//! project's own copy or its extra rules, and takes either away again. The setting that names the
//! copy changes as `ns set-rule` changes it, so while a shift is armed that part needs the owner's
//! request. Exit 0 done, 1 usage or refused.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use crate::installed::plugin;
use crate::project::paths::shown;
use crate::project::site::Site;
use crate::rules::history_rules::{self, InUse, Saved, Source, SETTING};

use super::set_rule;
use super::templates::{described, ground};
use crate::app::templates::rules_json;

const USAGE: &str = include_str!("../../usage/history-rules.txt");
/// What opens the extra rules, below the ones they are followed on top of.
const EXTRA_OPENS: &str = "# Extra rules

The project's own, on top of the rules above. Where the two disagree, these win. They never approve
a deletion, and they cannot drop a `Removed:` line.
";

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
    SaveExtra,
    RemoveExtra,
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
            "save-extra" => a.action = Action::SaveExtra,
            "remove-extra" => a.action = Action::RemoveExtra,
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
        return Err("a change is for the whole project; leave --shift out".to_owned());
    }
    if !matches!(a.action, Action::Save | Action::SaveExtra) && a.from.is_some() {
        return Err("--from goes with save or save-extra, which take the rules from it".to_owned());
    }
    Ok(a)
}

/// The rules a clean-up follows in one line, as its report names them: the built-in ones or the
/// project's copy, and the extra ones.
fn used(plugin: &Path, rules: &InUse) -> String {
    let built_in = || format!("built-in (Nightshift {})", plugin::version(plugin, None));
    let base = match &rules.copy {
        Some(copy) if rules.source == Source::Copy => format!("your copy ({})", copy.named),
        Some(copy) => format!("{}, as your copy {} cannot be read", built_in(), copy.named),
        None => built_in(),
    };
    let extra = rules.extra.as_ref().map_or_else(
        || "no extra rules".to_owned(),
        |extra| format!("your extra rules ({})", extra.named),
    );
    format!("Rules used: {base}; {extra}\n")
}

/// The rules in use: the line that names them, the file they come from and how a copy of the
/// project's own stands, then the rules themselves and the extra ones on top of them.
fn show(plugin: &Path, site: &Site, shift: Option<&str>, json: bool) -> Result<String, String> {
    let rules = match shift {
        Some(name) => {
            site.known_shift(name)?;
            history_rules::in_use_by_shift(plugin, &site.for_shift(name))?
        }
        None => history_rules::in_use(plugin, site)?,
    };
    if json {
        return Ok(format!("{}\n", rules_json(site, &rules)));
    }
    let mut out = used(plugin, &rules);
    put!(out, "file {}\n", shown(&rules.file));
    if let Some(copy) = &rules.copy {
        out.push_str(&described(copy));
    }
    out.push('\n');
    out.push_str(&rules.text);
    if let Some(extra) = &rules.extra {
        let parted = if rules.text.ends_with('\n') { "" } else { "\n" };
        put!(out, "{parted}\n{EXTRA_OPENS}\n{}", extra.text);
    }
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

/// The rules the file at `--from` holds.
fn given(from: Option<&Path>) -> Result<String, String> {
    let from = from.ok_or("save and save-extra need --from FILE, the rules in full")?;
    fs::read_to_string(from).map_err(|e| format!("reading {} failed: {e}", from.display()))
}

fn save(plugin: &Path, site: &Site, text: &str) -> Result<String, String> {
    match history_rules::write_rules(plugin, site, text)? {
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
    } else if copy.file.is_there() {
        put!(out, "kept {file}, which is yours and is no longer used\n");
    }
    Ok(out)
}

fn save_extra(site: &Site, text: &str) -> Result<String, String> {
    Ok(if history_rules::save_extra(site, text)? {
        format!("wrote {}\n", history_rules::extra_named(site))
    } else {
        "the extra rules say this already; nothing was written\n".to_owned()
    })
}

fn remove_extra(site: &Site) -> Result<String, String> {
    Ok(if history_rules::remove_extra(site)? {
        format!("removed {}\n", history_rules::extra_named(site))
    } else {
        "there are no extra rules; nothing was changed\n".to_owned()
    })
}

fn work(a: Args) -> Result<String, String> {
    let (plugin, site) = ground(a.project)?;
    let from = a.from.as_deref();
    match a.action {
        Action::Show => show(&plugin, &site, a.shift.as_deref(), a.json),
        Action::Save => save(&plugin, &site, &given(from)?),
        Action::Reset => reset(&plugin, &site),
        Action::SaveExtra => save_extra(&site, &given(from)?),
        Action::RemoveExtra => remove_extra(&site),
    }
}

/// `ns history-rules [save --from FILE | reset | save-extra --from FILE | remove-extra]
/// [--shift NAME] [--json] [--project DIR]`.
pub fn run(args: &[String]) -> u8 {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("{}", super::help(USAGE));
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
