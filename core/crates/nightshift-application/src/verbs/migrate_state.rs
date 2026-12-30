//! `ns migrate-state`: move a workspace's state files into the current layout. Previews by default;
//! `--apply` performs exactly what the preview lists. With `--move` and `--to` it makes only the
//! moves they name, with every link that names what moves. Exit 0 previewed, applied or nothing to do, 1
//! refused, 2 unsupported state, 3 a move or write failed, 4 usage, 5 conflict.

use std::path::{Path, PathBuf};

use crate::planning::label_pages;
use crate::project::site::Site;
use crate::project::workspace::{workspace_root, WorkspaceError};
use crate::record::decision_pages;
use crate::record::migrate;
use crate::rules::catalog::copies;
use nightshift_domain::catalog_copies::Fate;
use nightshift_domain::layout::LAYOUT_VERSION;
use nightshift_domain::migrate::{render, Record};

use super::migrate_left::Left;

const USAGE: &str = include_str!("../../usage/migrate-state.txt");

fn fail(message: &str, code: u8) -> u8 {
    eprintln!("migrate-state: {message}");
    code
}

/// Write the project's index of decisions again, so its links lead to the new files.
fn list_decisions(workspace: &Path) -> Result<(), String> {
    let site =
        Site::open(workspace, None).map_err(|e| format!("the layout table cannot be read: {e}"))?;
    decision_pages::index_page(&site)
}

/// What `ns migrate-state` was asked.
struct Asked {
    project: PathBuf,
    /// Whether to make the changes.
    apply: bool,
    /// The moves somebody names, `(from, to)`; empty for the migration's own.
    moves: Vec<(String, String)>,
    /// What goes from the project's catalogs although its team gets it through Git.
    team_copies: Vec<String>,
}

/// The value that follows the flag at `at`.
fn value(args: &[String], at: usize) -> Result<&String, u8> {
    args.get(at + 1)
        .ok_or_else(|| fail(&format!("{} needs a value", args[at]), 4))
}

fn asked(args: &[String]) -> Result<Asked, u8> {
    let mut asked = Asked {
        project: super::default_project(),
        apply: false,
        moves: Vec::new(),
        team_copies: Vec::new(),
    };
    let mut from: Option<&String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--project" => asked.project = value(args, i)?.into(),
            "--team-copy" => asked.team_copies.push(value(args, i)?.clone()),
            "--move" if from.is_none() => from = Some(value(args, i)?),
            "--to" => {
                let Some(from) = from.take() else {
                    return Err(fail("--to needs the --move it ends", 4));
                };
                asked.moves.push((from.clone(), value(args, i)?.clone()));
            }
            "--apply" => {
                asked.apply = true;
                i += 1;
                continue;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return Err(4);
            }
            "--move" => break,
            other => return Err(fail(&format!("unknown argument: {other}"), 4)),
        }
        i += 2;
    }
    match from {
        Some(from) => Err(fail(&format!("--move {from} needs --to, its new place"), 4)),
        None => Ok(asked),
    }
}

/// The plan of what was asked: the moves somebody names, or the whole migration.
fn planned(site: &Site, moves: &[(String, String)]) -> Result<migrate::Migration, String> {
    if moves.is_empty() {
        return migrate::plan(site);
    }
    let place = |name: &String| {
        super::record_named(site, name)
            .trim_end_matches('/')
            .to_owned()
    };
    let named: Vec<(String, String)> = moves
        .iter()
        .map(|(from, to)| (place(from), place(to)))
        .collect();
    migrate::plan_named(site, &named)
}

/// What the project keeps of the catalogs that one set for every project makes unneeded.
#[derive(Default)]
struct Catalogs {
    root: PathBuf,
    /// What the migration says of them.
    records: Vec<Record>,
    /// Each that goes, by the project's folder and its name there.
    going: Vec<(PathBuf, String)>,
}

impl Catalogs {
    /// What `site` keeps, and what goes with the ones `picked` among those Git brings to a team.
    /// Reading them wrong stops nothing else of the migration: it is said, and they stay.
    fn of(site: &Site, picked: &[String]) -> Self {
        let Some(root) = crate::installed::plugin::root() else {
            return Self::default();
        };
        match copies::of_project(&root, site) {
            Ok(held) => {
                let (records, going) = copies::listed(&held, picked);
                Self {
                    root,
                    records,
                    going,
                }
            }
            Err(why) => Self {
                records: vec![Record::Note(format!(
                    "the project's catalogs were left as they are: {why}"
                ))],
                ..Self::default()
            },
        }
    }

    /// Take out what goes, now that the records of `workspace` are where the migration put them.
    fn settle(&self, workspace: &Path) -> Result<(), String> {
        if self.going.is_empty() {
            return Ok(());
        }
        let site = Site::open(workspace, None)
            .map_err(|e| format!("the layout table cannot be read: {e}"))?;
        let went = copies::settle(
            &self.root,
            &copies::sites(Some(&site))?,
            &self.going,
            "ns migrate-state",
        )?;
        for one in went.iter().filter(|l| l.fate == Fate::Gathered) {
            label_pages::redraw("migrate-state", &one.catalog, None, true);
        }
        Ok(())
    }
}

/// The exit status when `plan` changes nothing: a record it cannot read, two that claim one place, or
/// no `apply`. `None` when it is to be carried out.
fn changes_nothing(plan: &[Record], apply: bool) -> Option<u8> {
    if plan.iter().any(|r| matches!(r, Record::Refuse(_))) {
        Some(1)
    } else if plan.iter().any(|r| matches!(r, Record::Conflict(..))) {
        Some(5)
    } else {
        (!apply).then_some(0)
    }
}

/// Says that `plan` stopped part way at `why`, without the new version it did not reach.
fn stopped(plan: &[Record], why: &str) -> u8 {
    let unmarked: Vec<Record> = plan
        .iter()
        .filter(|r| !matches!(r, Record::Marker(..)))
        .cloned()
        .collect();
    print!("{}", render(&unmarked, false));
    eprintln!("migrate-state: {why}");
    fail(
        "stopped part way - what finished stands and state-version is unchanged; run it again to finish",
        3,
    )
}

/// Says which work `plan` leaves to a person or an agent.
fn say_what_is_left(workspace: &Path, plan: &[Record]) {
    match Left::after(workspace, plan) {
        Ok(left) => print!("{}", left.said()),
        Err(why) => eprintln!("migrate-state: the files are in place, but whether work is left cannot be told: {why}. Put right what it names, then run this again"),
    }
}

/// `ns migrate-state [--project DIR] [--team-copy CATALOG/KEY]... [--move RECORD --to PLACE]...
/// [--apply]`.
pub fn run(args: &[String]) -> u8 {
    let Asked {
        project,
        apply,
        moves,
        team_copies,
    } = match asked(args) {
        Ok(asked) => asked,
        Err(code) => return code,
    };
    let workspace = match workspace_root(&project) {
        Ok(w) => w,
        Err(WorkspaceError::Project(_)) => {
            return fail(&format!("cannot cd to {}", project.display()), 4)
        }
        Err(e) => return fail(&e.to_string(), 2),
    };
    let site = match Site::open(&workspace, None) {
        Ok(site) => site,
        Err(e) => return fail(&format!("the layout table cannot be read: {e}"), 2),
    };
    let migration = match planned(&site, &moves) {
        Ok(migration) => migration,
        Err(reason) => return fail(&reason, 2),
    };
    let catalogs = if moves.is_empty() {
        Catalogs::of(&site, &team_copies)
    } else {
        Catalogs::default()
    };
    let plan = &[migration.records.as_slice(), &catalogs.records].concat();
    let from = plan
        .iter()
        .find_map(|r| match r {
            Record::State(v) => Some(v.clone()),
            _ => None,
        })
        .unwrap_or_default();
    println!(
        "migrate-state: {} is state-version {from}; version {LAYOUT_VERSION} is the current layout",
        super::records_in(&workspace.display().to_string(), &site.records_name())
    );
    if let Some(status) = changes_nothing(plan, apply) {
        print!("{}", render(plan, false));
        return status;
    }
    if let Err(e) = migrate::apply(&site, &migration) {
        return stopped(plan, &e.to_string());
    }
    if let Err(why) = catalogs.settle(&workspace) {
        eprintln!("migrate-state: {why}");
        return fail(
            "the records are in place, but not everything the project kept of the catalogs is out of it; run it again to finish",
            3,
        );
    }
    print!("{}", render(plan, true));
    if migration.files_decisions() {
        if let Err(why) = list_decisions(&workspace) {
            eprintln!("migrate-state: every decision has its file, but the project's list of them is not up to date: {why}. Run ns pages to write it again");
        }
    }
    // Named moves are part of finishing a migration: the guide being followed runs the whole
    // migration once more at its end, which then says what is left.
    if moves.is_empty() {
        say_what_is_left(&workspace, plan);
    }
    0
}
