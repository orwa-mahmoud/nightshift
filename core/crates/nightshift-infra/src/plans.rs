//! Named plans under the site's plans folder: started from the shipped template, or from a run's
//! open items.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::naming::slug;
use nightshift_domain::plan::{self, Split};

use crate::site::Site;
use crate::state_dir::is_plain_file;
use crate::write;

/// What starting a plan did: wrote it, or kept the one already there.
#[derive(Debug, PartialEq, Eq)]
pub enum Started {
    Wrote(PathBuf),
    Kept(PathBuf),
}

impl Started {
    /// The plan file.
    #[must_use]
    pub fn file(&self) -> &Path {
        match self {
            Self::Wrote(f) | Self::Kept(f) => f,
        }
    }

    /// The line that reports it: `wrote` or `kept`, then the plan as a message names it.
    #[must_use]
    pub fn line(&self, site: &Site) -> String {
        let file = self
            .file()
            .file_name()
            .map_or_default(|n| n.to_string_lossy().into_owned());
        let word = if matches!(self, Self::Wrote(_)) {
            "wrote"
        } else {
            "kept"
        };
        format!("{word} {}/{file}", site.name("plans"))
    }
}

/// Why a plan was not started: the exit status `plan-new` gives and its message.
pub type Refusal = (u8, String);

/// Where a new plan comes from.
pub enum Source<'a> {
    /// The shipped template, under this name.
    Name(&'a str),
    /// A run's contract and open items.
    Run(&'a str),
}

/// The file a new plan's text comes from.
enum Origin {
    List(PathBuf),
    Template(PathBuf),
}

fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

fn refused(code: u8, message: &str) -> Refusal {
    (code, format!("plan-new: {message}"))
}

/// The run's punch list and the plan's name, for a plan made from a run.
fn from_run(site: &Site, run: &str) -> Result<(PathBuf, String), Refusal> {
    if !site.keeps_runs() {
        return Err(refused(
            2,
            "--from-run needs a workspace that keeps named runs",
        ));
    }
    let runs = nightshift_domain::layout::runs(site.state());
    let exists = nightshift_domain::layout::run_dir(site.state(), run)
        .is_some_and(|rel| site.state().root().join(rel).is_dir());
    if !exists {
        let list = if runs.is_empty() {
            "none".to_owned()
        } else {
            runs.join(" ")
        };
        return Err(refused(2, &format!("no run named {run}; runs: {list}")));
    }
    let one = site.for_run(run);
    if one.is_live() {
        return Err(refused(2, &format!("{run} is armed")));
    }
    let list = one
        .path("punch-list")
        .filter(|l| is_plain_file(l) && fs::metadata(l).is_ok_and(|m| m.len() > 0));
    let list = list.ok_or_else(|| refused(2, &format!("{run} has no punch list")))?;
    let name = nightshift_domain::punch::shift_name(&fs::read_to_string(&list).unwrap_or_default());
    let name = if name.is_empty() {
        run.to_owned()
    } else {
        name.replace(['\r', '\n'], "")
    };
    Ok((list, name))
}

/// Start a plan; one already under its name is kept as it is, with the run's list untouched.
///
/// # Errors
/// The refusal `plan-new` gives: no plan files, no run or an armed one, no template, no name to
/// file by, a folder or file that is not plain, or a write that failed.
pub fn start(site: &Site, source: &Source<'_>) -> Result<Started, Refusal> {
    let dir = site.path("plans").ok_or_else(|| refused(2, "this workspace keeps plans in its drafting table; ns migrate-state moves it to the layout with plan files"))?;
    let (origin, name) = origin_of(site, source)?;
    let key = slug(&name);
    if key.is_empty() {
        return Err(refused(
            1,
            &format!("{name} has no letters or digits to name a file by"),
        ));
    }
    let folder = site.name("plans");
    let rel = format!("{folder}/{key}.md");
    let file = dir.join(format!("{key}.md"));
    if is_link(&dir) || (dir.exists() && !dir.is_dir()) {
        return Err(refused(2, &format!("{folder} is not a folder")));
    }
    if file.exists() || is_link(&file) {
        if !is_plain_file(&file) {
            return Err(refused(2, &format!("{rel} is not a plain file")));
        }
        return Ok(Started::Kept(file));
    }
    fs::create_dir_all(&dir).map_err(|_| refused(1, &format!("could not create {folder}")))?;
    let wrote = plan_text(site, &origin, &name).is_ok_and(|t| write::replace(&file, &t).is_ok());
    if !wrote {
        return Err(refused(1, &format!("could not write {rel}")));
    }
    if let Origin::List(list) = origin {
        take_items(site, &list, &file, &rel)?;
    }
    Ok(Started::Wrote(file))
}

/// Where a new plan comes from and the name it is filed by.
///
/// # Errors
/// The run cannot give its list, or there is no shipped template.
fn origin_of(site: &Site, source: &Source<'_>) -> Result<(Origin, String), Refusal> {
    match source {
        Source::Run(run) => {
            let (list, name) = from_run(site, run)?;
            Ok((Origin::List(list), name))
        }
        Source::Name(name) => {
            let root = crate::plugin::root().unwrap_or_default();
            let template = root.join(crate::plugin::PUNCH_LIST_TEMPLATE);
            if !template.is_file() {
                return Err(refused(
                    1,
                    &format!("no shipped punch-list template at {}", template.display()),
                ));
            }
            Ok((Origin::Template(template), (*name).to_owned()))
        }
    }
}

/// The new plan `name`: a run list's contract and open items, or the template filled in.
fn plan_text(site: &Site, origin: &Origin, name: &str) -> std::io::Result<String> {
    match origin {
        Origin::List(list) => fs::read_to_string(list).map(|t| {
            let open = plan::split_items(&t, Split::Open);
            match (list.parent(), site.path("plans")) {
                (Some(from), Some(to)) => crate::trail::moved(site, &open, from, &to),
                _ => open,
            }
        }),
        Origin::Template(template) => fs::read_to_string(template).map(|t| {
            let ns = site.state().root().display().to_string();
            let run = if site.keeps_runs() {
                None
            } else {
                Some(ns.as_str())
            };
            plan::new_from_template(
                name,
                &plan::owner_template(&t, &site.workspace().display().to_string(), run),
            )
        }),
    }
}

/// The plan at `file` exists: its open items taken out of the run's `list`. If that fails, the
/// plan goes too, so a retry is not a kept plan that leaves the items in both places.
///
/// # Errors
/// The run's list could not be updated.
fn take_items(site: &Site, list: &Path, file: &Path, rel: &str) -> Result<(), Refusal> {
    let rest = fs::read_to_string(list).map(|t| plan::split_items(&t, Split::Rest));
    if rest.is_ok_and(|t| write::replace(list, &t).is_ok()) {
        return Ok(());
    }
    if let Err(e) = fs::remove_file(file) {
        eprintln!("plan-new: could not remove {rel}: {e}");
    }
    Err(refused(
        1,
        &format!("could not update {}", site.name("punch-list")),
    ))
}

/// Start the plan `name` from the shipped template; one already under that name is kept.
///
/// # Errors
/// The refusal message `plan-new` prints.
pub fn start_named(site: &Site, name: &str) -> Result<Started, String> {
    start(site, &Source::Name(name)).map_err(|(_, m)| m)
}
