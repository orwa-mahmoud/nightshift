//! The planning records an earlier layout kept outside a plan's folder, as `ns repair archive`
//! lists them, files the ones of one shift with it, and files one where the owner says.

use std::fmt::Write as _;

use nightshift_domain::layout::STATE_FOLDER;
use nightshift_domain::state_kind::StateKind;
use nightshift_infra::older_records::{self, settle};
use nightshift_infra::site::Site;
use nightshift_infra::state_dir;

use super::repair::{refuse, Stop};

/// What was said about the older records.
#[derive(Default)]
pub(super) struct Older {
    pub said: String,
    /// One that belongs to a shift is still where it was.
    pub left: bool,
    /// One is the owner's to decide.
    pub unsure: bool,
}

impl Older {
    /// How the repair ends: something left, a choice for the owner when nothing else was asked
    /// for, or done.
    pub(super) fn ended(self, alone: bool) -> Result<String, Stop> {
        if self.left {
            print!("{}", self.said);
            return Err(Stop::Incomplete);
        }
        if alone && self.unsure {
            print!("{}", self.said);
            return Err(Stop::Choose);
        }
        Ok(self.said)
    }
}

fn cannot(why: &str) -> Stop {
    refuse(
        format!("archive the older planning records were not settled: {why}"),
        "put right what it names, then run this again; nothing is lost",
    )
}

fn current(site: &Site) -> bool {
    state_dir::kind(site.workspace()) == StateKind::Current
}

/// File the older records of the shifts in the folders `of`, or of every shift when `shift` names
/// none.
fn settle_all(site: &Site, shift: &str, of: &[&str], out: &mut Older) -> Result<(), Stop> {
    let only: Vec<Option<&str>> = if shift.is_empty() {
        vec![None]
    } else {
        of.iter().map(|dir| Some(*dir)).collect()
    };
    for dir in only {
        let done = settle::settle(site, dir).map_err(|e| cannot(&e))?;
        for line in done.lines {
            put!(out.said, "ok archive {line}\n");
        }
        for why in done.left {
            put!(out.said, "ok archive {why}\n");
            out.left = true;
        }
    }
    Ok(())
}

/// File the older records of the shift called `shift`, or of every shift when it names none, and
/// say what the others belong to. With `check`, only say it.
pub(super) fn file(site: &Site, shift: &str, check: bool) -> Result<Older, Stop> {
    let mut out = Older::default();
    let known = older_records::shifts(site);
    let of: Vec<&str> = older_records::named(&known, shift)
        .iter()
        .map(|s| s.dir.as_str())
        .collect();
    let asked =
        |one: &older_records::Older| shift.is_empty() || of.iter().any(|dir| one.concerns(dir));
    let files = !check && current(site);
    if files {
        settle_all(site, shift, &of, &mut out)?;
    }
    let migrate = if current(site) {
        ""
    } else {
        "; run ns migrate-state --apply first"
    };
    for one in older_records::read(site).map_err(|e| cannot(&e))? {
        // One that could not be filed is named above, with why.
        if !asked(&one) || files && one.shift().is_some() {
            continue;
        }
        put!(
            out.said,
            "ok archive {}{migrate}\n",
            one.said(&str::to_owned)
        );
        out.left |= one.shift().is_some();
        out.unsure |= one.unsure();
    }
    Ok(out)
}

/// File the one record called `name` with the shift the owner names.
pub(super) fn choose(
    site: &Site,
    (name, shift): (&str, &str),
    check: bool,
) -> Result<String, Stop> {
    let name = super::from_records(site, name);
    let name = name
        .strip_prefix(STATE_FOLDER)
        .and_then(|rest| rest.strip_prefix('/'))
        .unwrap_or(name);
    if shift.is_empty() {
        return Err(Stop::Usage(
            "archive --file needs --shift, the shift the record is of".into(),
        ));
    }
    if !current(site) {
        return Err(cannot(
            "the state files are in an earlier layout; run ns migrate-state --apply",
        ));
    }
    if check {
        let all = older_records::read(site).map_err(|e| cannot(&e))?;
        return match all.iter().find(|o| o.name() == name) {
            Some(one) => Ok(format!("ok archive {}\n", one.said(&str::to_owned))),
            None => Err(cannot(&format!("{name} is no older planning record"))),
        };
    }
    settle::choose(site, name, shift)
        .map(|line| format!("ok archive {line}\n"))
        .map_err(|e| cannot(&e))
}
