//! `ns status`: the shift's status for the Status skill. In a workspace that keeps shifts, every shift
//! gets one line, then the facts of the shift named with `--shift`, by `NIGHTSHIFT_SHIFT`, or the only
//! one; with no shift, or several and none named, what they share and the shift lines are the report.
//! Exit 0 report printed, 1 usage.

use crate::project::site::Site;
use crate::project::workspace::{records_folder, workspace_root};
use crate::shift::status;
use crate::system::fs::OnDisk as _;

use super::asked::asked;

const USAGE: &str = include_str!("../../usage/status.txt");

fn fail(message: &str) -> u8 {
    eprintln!("status: {message}");
    1
}

/// `ns status --project DIR [--shift NAME]`.
pub fn run(args: &[String]) -> u8 {
    let asked = match asked(args, false) {
        Ok(Some(asked)) => asked,
        Ok(None) => {
            print!("{USAGE}");
            return 1;
        }
        Err(why) => return fail(&why),
    };
    let Ok(host) = crate::system::fs::resolved(&asked.project) else {
        return fail(&format!("cannot cd to {}", asked.project.display()));
    };
    let workspace = match workspace_root(&host) {
        Ok(root) => root,
        Err(e) => {
            print!("{}", status::unusable(&host, &e));
            return 0;
        }
    };
    if !records_folder(&workspace).holds_folder() {
        print!("{}", status::missing(&workspace));
        return 0;
    }
    let site = match Site::open(&workspace, None) {
        Ok(site) => site,
        Err(e) => return fail(&format!("the layout table cannot be read: {e}")),
    };
    if !site.keeps_shifts() {
        print!("{}", status::report(&site));
        return 0;
    }
    let named = asked.shift.unwrap_or_default();
    if !named.is_empty() {
        if let Err(e) = site.known_shift(&named) {
            return fail(&e);
        }
        print!("{}", status::report(&site.for_shift(&named)));
        return 0;
    }
    match site.planned_shifts().as_slice() {
        [only] => print!("{}", status::report(&site.for_shift(only))),
        _ => print!("{}", status::shifts_only(&site)),
    }
    0
}
