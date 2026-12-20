//! `ns extend`: move an armed shift's deadline later, at the owner's request.
//!
//! The deadline file and the shift policy change together, and the shift log gets one line with
//! both times. What counts as the owner's request, and what it cannot prove, is
//! [`nightshift_infra::owner_request`]'s. Exit 0 extended, 1 usage or refused.

use std::path::{Path, PathBuf};

use nightshift_domain::owner_request::{self as domain, Change, Later};
use nightshift_infra::deadline::{self, Ask};
use nightshift_infra::owner_request::{self, Asked};
use nightshift_infra::site::Site;
use nightshift_infra::workspace::workspace_root;
use nightshift_infra::{clock, rule_change};

const USAGE: &str = include_str!("../../usage/extend.txt");

fn fail(message: &str) -> u8 {
    eprintln!("{}: {message}", domain::EXTEND);
    1
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Args {
    project: Option<PathBuf>,
    shift: String,
    /// How much later, and the words it was given in.
    ask: Option<(Ask, String)>,
}

/// The length `value` of `--hours`, or the moment `value` of `--until`.
pub(super) fn length_of(flag: &str, value: &str) -> Result<Ask, String> {
    if flag == "--hours" {
        return value
            .parse()
            .ok()
            .filter(|n| *n > 0)
            .map(Ask::Hours)
            .ok_or_else(|| "--hours takes a whole number of hours, at least 1".to_owned());
    }
    clock::parse_moment(value).map(Ask::Until)
}

fn parse(args: &[String]) -> Result<Args, String> {
    let mut a = Args::default();
    let mut rest = args.iter();
    while let Some(flag) = rest.next() {
        if !["--project", "--shift", "--hours", "--until"].contains(&flag.as_str()) {
            return Err(format!("unknown argument: {flag}"));
        }
        let value = rest.next().ok_or_else(|| format!("{flag} needs a value"))?;
        let ask = match flag.as_str() {
            "--project" => {
                a.project = Some(value.into());
                continue;
            }
            "--shift" => {
                value.clone_into(&mut a.shift);
                continue;
            }
            length => length_of(length, value)?,
        };
        if a.ask.replace((ask, value.clone())).is_some() {
            return Err("give --hours or --until, once".to_owned());
        }
    }
    Ok(a)
}

/// The armed shift `a` names in `workspace`, and the extension it asks for.
fn read(a: Args, workspace: &Path) -> Result<(Site, Ask, Asked), String> {
    let (ask, typed) = a
        .ask
        .ok_or("say how much later: --hours N, or --until TIME")?;
    let named = Some(a.shift).filter(|n| !n.is_empty());
    let site = rule_change::of_shift(&Site::choose(workspace, named)?);
    let plan = deadline::preview(&site, &ask)?;
    let shift = site.selected_shift().unwrap_or_default();
    let (from, to) = (deadline::spoken(plan.from), deadline::spoken(plan.to));
    let (later, longer) = match ask {
        Ask::Hours(1) => (Later::Hours(1), " by 1 hour".to_owned()),
        Ask::Hours(n) => (Later::Hours(n), format!(" by {n} hours")),
        Ask::Until(at) => (Later::Until { at, typed }, String::new()),
    };
    let asked = Asked {
        question: format!("Extend the shift {shift}{longer}, from {from} to {to}?"),
        change: Change::Extend { later, shift },
        settled: plan.finished,
    };
    Ok((site, ask, asked))
}

/// The extension `args` ask for in `workspace`, for the owner's request to be checked against.
pub(super) fn asked(args: &[String], workspace: &Path) -> Result<Asked, String> {
    read(parse(args)?, workspace).map(|(_, _, asked)| asked)
}

fn work(args: &[String]) -> Result<String, String> {
    let a = parse(args)?;
    let project = a.project.clone().unwrap_or_else(super::host_project);
    let workspace =
        workspace_root(&project).map_err(|_| format!("no workspace at {}", project.display()))?;
    let (site, ask, asked) = read(a, &workspace)?;
    let request = owner_request::proven(&site, &asked, &domain::call(domain::EXTEND, args))?;
    let done = deadline::extend(&site, &ask, &request.said)
        .inspect_err(|_| owner_request::give_back(&site, &asked, &request))?;
    let shift = site
        .selected_shift()
        .map_or_default(|s| format!("shift {s}\n"));
    let how = if done.finished {
        "the extension made before is now in both places; nothing more was added\n"
    } else {
        ""
    };
    Ok(format!(
        "{shift}deadline {} ({})\nwas {} ({})\n{how}",
        deadline::spoken(done.to),
        done.to,
        deadline::spoken(done.from),
        done.from
    ))
}

/// `ns extend (--hours N | --until TIME) [--shift NAME] [--project DIR]`.
pub fn run(args: &[String]) -> u8 {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("{USAGE}");
        return 1;
    }
    match work(args) {
        Ok(out) => {
            print!("{out}");
            0
        }
        Err(message) => fail(&message),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_length_is_taken_and_a_wrong_one_named() {
        let of = |line: &str| {
            let args: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
            parse(&args)
        };
        assert_eq!(
            of("--shift night --hours 12"),
            Ok(Args {
                shift: "night".to_owned(),
                ask: Some((Ask::Hours(12), "12".to_owned())),
                project: None
            })
        );
        for wrong in [
            "--hours 0",
            "--hours -3",
            "--hours 1.5",
            "--hours",
            "--hours 1 --until 1797724800",
            "--until tomorrow",
            "--days 2",
        ] {
            assert!(of(wrong).is_err(), "{wrong}");
        }
    }
}
