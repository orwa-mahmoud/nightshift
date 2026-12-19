//! `ns extend`: move an armed shift's deadline later, at the owner's request.
//!
//! The deadline file and the shift policy change together, and the shift log gets one line with
//! both times. What counts as the owner's request, and what it cannot prove, is
//! [`nightshift_infra::owner_request`]'s. Exit 0 extended, 1 usage or refused.

use std::path::PathBuf;

use nightshift_domain::owner_request as domain;
use nightshift_infra::deadline::{self, Ask};
use nightshift_infra::site::Site;
use nightshift_infra::workspace::workspace_root;
use nightshift_infra::{clock, owner_request, rule_change};

const USAGE: &str = include_str!("../../usage/extend.txt");

fn fail(message: &str) -> u8 {
    eprintln!("{}: {message}", domain::EXTEND);
    1
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Args {
    project: Option<PathBuf>,
    run: String,
    ask: Option<Ask>,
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
                value.clone_into(&mut a.run);
                continue;
            }
            "--hours" => value
                .parse()
                .ok()
                .filter(|n| *n > 0)
                .map(Ask::Hours)
                .ok_or("--hours takes a whole number of hours, at least 1")?,
            _ => Ask::Until(clock::parse_moment(value)?),
        };
        if a.ask.replace(ask).is_some() {
            return Err("give --hours or --until, once".to_owned());
        }
    }
    Ok(a)
}

fn work(args: &[String]) -> Result<String, String> {
    let a = parse(args)?;
    let ask = a
        .ask
        .ok_or("say how much later: --hours N, or --until TIME")?;
    let project = a.project.unwrap_or_else(super::host_project);
    let workspace =
        workspace_root(&project).map_err(|_| format!("no workspace at {}", project.display()))?;
    let named = Some(a.run).filter(|n| !n.is_empty());
    let site = rule_change::of_shift(&Site::choose(&workspace, named)?);
    let request = owner_request::proven(&site, &domain::call(domain::EXTEND, args))?;
    let done = deadline::extend(&site, &ask, &request.said)?;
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
                run: "night".to_owned(),
                ask: Some(Ask::Hours(12)),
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
