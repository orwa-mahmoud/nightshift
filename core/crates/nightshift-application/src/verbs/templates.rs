//! `ns templates`: how each template of the person's own that the project's settings name stands
//! against the built-in file it was made from, and what the two say differently. `--seen` notes in
//! one template that the two were compared. Exit 0 done, 1 usage or refused.

use std::path::PathBuf;

use nightshift_domain::template_copy::{differing, Standing};
use nightshift_infra::site::Site;
use nightshift_infra::templates::{self, Template};
use nightshift_infra::workspace::workspace_root;

use crate::app::templates::template_json;

const USAGE: &str = include_str!("../../usage/templates.txt");

fn fail(message: &str) -> u8 {
    eprintln!("templates: {message}");
    1
}

#[derive(Default)]
struct Args {
    project: Option<PathBuf>,
    setting: Option<String>,
    seen: bool,
    json: bool,
}

fn parse(args: &[String]) -> Result<Args, String> {
    let mut a = Args::default();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--seen" => a.seen = true,
            "--json" => a.json = true,
            flag @ ("--project" | "--setting") => {
                let value = rest.next().ok_or_else(|| format!("{flag} needs a value"))?;
                if flag == "--project" {
                    a.project = Some(value.into());
                } else {
                    a.setting = Some(value.clone());
                }
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(a)
}

/// The plugin's folder and the project of a call.
pub(super) fn ground(project: Option<PathBuf>) -> Result<(PathBuf, Site), String> {
    let plugin = nightshift_infra::plugin::root()
        .ok_or("the plugin's folder is not known; run this through the plugin's own ns")?;
    let project = project.unwrap_or_else(super::host_project);
    let workspace =
        workspace_root(&project).map_err(|_| format!("no workspace at {}", project.display()))?;
    let site = Site::open(&workspace, None).map_err(|e| e.to_string())?;
    Ok((plugin, site))
}

/// What a standing means, in words.
fn meaning(standing: Standing) -> &'static str {
    match standing {
        Standing::Current => "it is up to date with the built-in version",
        Standing::Changed => {
            "the built-in version has changed since it was made; it is used as it is"
        }
        Standing::Gone => {
            "Nightshift no longer has the built-in file it was made from; it is used as it is"
        }
        Standing::Unmarked => {
            "it does not say which built-in version it was made from, so the two cannot be compared by version"
        }
        Standing::Missing => "it cannot be read in this project",
    }
}

/// A template in words: the setting and its file, how it stands, and the lines only one of the two
/// has unless they were compared already.
pub(super) fn described(own: &Template) -> String {
    let made = own.marker.as_ref().map_or_else(String::new, |m| {
        format!(" (made from version {})", m.version)
    });
    let mut lines = vec![
        format!("{} {}{made}", own.setting, own.named),
        format!("{}: {}", own.standing.key(), meaning(own.standing)),
    ];
    if own.standing != Standing::Current {
        lines.extend(differing(&own.difference).iter().map(|l| format!("  {l}")));
    }
    lines.join("\n") + "\n"
}

fn work(a: Args) -> Result<String, String> {
    if let Some(setting) = &a.setting {
        templates::check_setting(setting)?;
    }
    let (plugin, site) = ground(a.project)?;
    if a.seen {
        let setting = a
            .setting
            .ok_or("--seen needs --setting NAME, the setting that names the template")?;
        return templates::seen(&plugin, &site, &setting).map(|own| described(&own));
    }
    let mut all = templates::in_use(&plugin, &site)?;
    if let Some(setting) = a.setting {
        all.retain(|own| own.setting == setting);
    }
    if a.json {
        let all: serde_json::Value = all.iter().map(template_json).collect();
        return Ok(format!("{all}\n"));
    }
    if all.is_empty() {
        return Ok("no template of your own is named; the built-in ones are used\n".to_owned());
    }
    Ok(all.iter().map(described).collect::<Vec<_>>().join("\n"))
}

/// `ns templates [--setting NAME] [--seen] [--json] [--project DIR]`.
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
