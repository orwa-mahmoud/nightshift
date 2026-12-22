//! `ns start-preflight`: the Start skill's one preflight, one verdict per line. Exit 0 may arm,
//! 1 refused, 2 usage.

mod bind;
mod characters;
mod preflight;
mod snapshot;
mod worktree;
mod worktrees;

pub(crate) use worktrees::{branches, unready, unready_alone};

use std::path::{Path, PathBuf};

use nightshift_domain::fits;
use nightshift_domain::layout::STATE_FOLDER;
use nightshift_infra::site::Site;
use nightshift_infra::starting::{self, Busy, Held};
use nightshift_infra::verdicts::Verdicts;
use nightshift_infra::workspace::{self, LINK_FILE};
use nightshift_infra::{hosts, shifts};

const USAGE: &str = include_str!("../../../usage/start-preflight.txt");

/// What the caller asked for.
pub struct Opts {
    pub project: PathBuf,
    pub host: String,
    pub phase: Phase,
    pub dry_run: bool,
}

/// The step of Start a call runs.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Preflight,
    Snapshot,
    Worktree,
    Bind,
}

impl Phase {
    const NAMES: [&str; 4] = ["preflight", "snapshot", "worktree", "bind"];

    fn parse(name: &str) -> Option<Self> {
        match name {
            "preflight" => Some(Self::Preflight),
            "snapshot" => Some(Self::Snapshot),
            "worktree" => Some(Self::Worktree),
            "bind" => Some(Self::Bind),
            _ => None,
        }
    }
}

fn usage_error(message: &str) -> u8 {
    eprintln!("start-preflight: {message}");
    2
}

fn parse(args: &[String]) -> Result<Opts, u8> {
    let mut o = Opts {
        project: super::default_project(),
        host: String::new(),
        phase: Phase::Preflight,
        dry_run: false,
    };
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "--project" | "--host" | "--phase" => {
                let Some(v) = args.get(i + 1) else {
                    return Err(usage_error(&format!("{a} needs a value")));
                };
                match a {
                    "--project" => o.project = PathBuf::from(v),
                    "--host" => v.clone_into(&mut o.host),
                    _ => {
                        o.phase = Phase::parse(v)
                            .ok_or_else(|| usage_error(&fits::PHASE.refusal(v, Phase::NAMES)))?;
                    }
                }
                i += 2;
            }
            "--dry-run" => {
                o.dry_run = true;
                i += 1;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return Err(2);
            }
            _ => return Err(usage_error(&format!("unknown argument: {a}"))),
        }
    }
    if o.host.is_empty() {
        o.host = hosts::env_host();
    } else if !hosts::known(&o.host) {
        return Err(usage_error(&hosts::no_host(&o.host)));
    }
    Ok(o)
}

/// The keys Setup leaves behind; with none of them there is no site to run.
const SITE_KEYS: [&str; 7] = [
    "punch-list",
    "plans",
    "rules",
    "work-orders",
    "drafting-table",
    "work-mode",
    "work-target",
];

fn exists_or_link(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok()
}

/// The workspace this start acts on, refusing a project it cannot resolve, a link that names no
/// workspace, a host that opened another workspace, and a folder with no site.
fn resolve(o: &Opts, v: &mut Verdicts) -> Result<(PathBuf, PathBuf), u8> {
    let Some(host_root) = nightshift_infra::paths::resolved(&o.project)
        .ok()
        .filter(|p| p.is_dir())
    else {
        v.refuse(&format!(
            "workspace cannot resolve the project path {}",
            o.project.display()
        ));
        v.repair("invoke Start from the host-opened project folder");
        return Err(1);
    };
    let mut ws = host_root.clone();
    if exists_or_link(&host_root.join(LINK_FILE)) {
        if let Ok(folders) = workspace::folders(&host_root) {
            // A link that names the records folder itself leaves the project its own workspace.
            let named = if workspace::records_name(&host_root) == STATE_FOLDER {
                &folders.workspace
            } else {
                &folders.records
            };
            v.ok(&format!(
                "link {} -> {}",
                host_root.display(),
                named.display()
            ));
            ws = folders.workspace;
        } else {
            v.refuse(&format!(
                "link {LINK_FILE} does not name one existing Nightshift workspace"
            ));
            v.repair(&format!("rewrite {LINK_FILE} with one absolute path to a directory that already holds {STATE_FOLDER}/, or run link-workspace with an owner-provided path"));
            return Err(1);
        }
    }
    Ok((host_root, ws))
}

fn binding(host_root: &Path, ws: &Path, v: &mut Verdicts) -> Result<(), u8> {
    let Some(opened) = nightshift_infra::hosts::bound_project()
        .and_then(|p| nightshift_infra::paths::resolved(p).ok())
    else {
        return Ok(());
    };
    if opened == host_root {
        return Ok(());
    }
    let bound = if exists_or_link(&opened.join(LINK_FILE)) {
        workspace::workspace_root(&opened).unwrap_or_else(|_| opened.clone())
    } else {
        opened.clone()
    };
    if bound == ws {
        return Ok(());
    }
    v.refuse(&format!(
        "binding the host opened {} and this start was given {}, which resolve to different workspaces ({} and {})",
        opened.display(),
        host_root.display(),
        bound.display(),
        ws.display()
    ));
    v.repair("reopen the host on the project you mean, then run Start again");
    v.repair(&format!(
        "or, if {ws} is the workspace you meant, link it from this session with ns link-workspace --host-root \"{opened}\" --workspace \"{ws}\", then run the preflight and the binding probe again - this conversation carries on. The link binds the host root, not this one conversation, which is why it takes the owner's say-so",
        ws = ws.display(),
        opened = opened.display()
    ));
    Err(1)
}

fn site_check(host_root: &Path, ws: &Path, o: &Opts, v: &mut Verdicts) -> Result<Site, u8> {
    let ns = workspace::records_folder(ws);
    let is_link = std::fs::symlink_metadata(&ns).is_ok_and(|m| m.file_type().is_symlink());
    let site = (!is_link && ns.is_dir())
        .then(|| Site::open(ws, super::named_shift()).ok())
        .flatten();
    let Some(site) = site else {
        v.refuse(&format!(
            "workspace no usable {}/ at {}",
            workspace::records_name(ws),
            ws.display()
        ));
        v.repair("run Nightshift setup in this project before starting a shift");
        return Err(1);
    };
    if !SITE_KEYS
        .iter()
        .filter_map(|k| site.path(k))
        .any(|p| exists_or_link(&p))
    {
        v.refuse(&format!("workspace {} has no Nightshift site - {}/ holds no punch list, rules, staged work or work target", ws.display(), site.records_name()));
        v.repair(&format!("if the shift lives in another folder, link it from here with ns link-workspace --host-root \"{}\" --workspace <that folder>, then run Start again", host_root.display()));
        v.repair("otherwise run Nightshift setup in this project before starting a shift");
        return Err(1);
    }
    // A dry run is also made for a plan that is yet to become the shift it names.
    if !o.dry_run {
        named_shift_is_there(&site, v)?;
    }
    Ok(site)
}

/// Refuses a named shift that is not there, before anything is written under its name: a folder
/// made for it would stand in the way of the plan of that name. One another clone started is
/// refused too, before a record written into it can pass for a start of this clone's.
fn named_shift_is_there(site: &Site, v: &mut Verdicts) -> Result<(), u8> {
    let Some(name) = super::named_shift().filter(|n| !n.is_empty() && site.keeps_shifts()) else {
        return Ok(());
    };
    let Err(why) = Site::choose(site.workspace(), Some(name.clone())) else {
        if shifts::from_another_clone(site, &name) {
            v.refuse(&format!("shift {}", shifts::started_elsewhere(&name)));
            v.repair(shifts::INSTEAD);
            return Err(1);
        }
        return Ok(());
    };
    v.refuse(&format!("shift {why}"));
    if nightshift_infra::plans::list_of(site, &name).is_some() {
        v.repair(&format!(
            "{name} is a plan that waits: start it with ns start-shift --plan \"{name}\""
        ));
    } else {
        v.repair("set NIGHTSHIFT_SHIFT to one of those shifts, or leave it out to start the plan that waits");
    }
    Err(1)
}

/// The start lock of the site's shift, which a step of `ns start-shift` finds held for it. A dry
/// run changes nothing and takes none.
fn held(site: &Site, o: &Opts, v: &mut Verdicts) -> Result<Option<Held>, u8> {
    if o.dry_run {
        return Ok(None);
    }
    starting::hold(site).map(Some).map_err(|Busy(pid)| {
        v.refuse(&format!(
            "start another Start of this shift is under way (process {pid})"
        ));
        v.repair(&format!(
            "run this again once it is through; if it hangs, end process {pid} first"
        ));
        1
    })
}

/// `ns start-preflight --project DIR [--host HOST]
/// [--phase preflight|snapshot|worktree|bind] [--dry-run]`.
pub fn run(args: &[String]) -> u8 {
    let o = match parse(args) {
        Ok(o) => o,
        Err(code) => return code,
    };
    let mut v = Verdicts::default();
    let (host_root, ws) = match resolve(&o, &mut v) {
        Ok(r) => r,
        Err(code) => return code,
    };
    v.ok(&format!("host {}", o.host));
    v.ok(&format!("workspace {}", ws.display()));
    if let Err(code) = binding(&host_root, &ws, &mut v) {
        return code;
    }
    let site = match site_check(&host_root, &ws, &o, &mut v) {
        Ok(s) => s,
        Err(code) => return code,
    };
    let code = match o.phase {
        Phase::Worktree => worktree::run(&site, &o, &mut v),
        Phase::Snapshot => snapshot::run(&site, &o, &mut v),
        Phase::Bind => bind::run(&site, &o, &mut v),
        Phase::Preflight => preflight::run(site, host_root, &o, &mut v),
    };
    if v.refused && code == 0 {
        1
    } else {
        code
    }
}
