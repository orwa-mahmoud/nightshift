//! `ns continuity-handoff fence-check --project DIR`: whether a worker may take over the shift,
//! read from the lease, the session record and their processes on disk. `--input` is accepted so
//! older callers fail closed; its flags never grant takeover. Exit 0 proceed, 1 refuse or usage,
//! 2 the fence is missing or unreadable, or a retired subcommand.

use nightshift_infra::fence::{self, Fence};
use nightshift_infra::site::Site;
use nightshift_infra::work_target::msys_path;
use nightshift_infra::workspace::workspace_root;

const USAGE: &str = include_str!("../../usage/continuity-handoff.txt");

fn usage() -> u8 {
    eprint!("{USAGE}");
    1
}

/// The state folder's site for `project`, when the fence can be read there at all.
fn site_of(project: &str) -> Option<Site> {
    let host = nightshift_infra::paths::resolved(msys_path(project)).ok()?;
    let ws = workspace_root(&host).ok()?;
    let ns = ws.join(nightshift_domain::layout::STATE_FOLDER);
    let link = std::fs::symlink_metadata(&ns).is_ok_and(|m| m.file_type().is_symlink());
    if !ns.is_dir() || link {
        return None;
    }
    Site::open(&ws, super::named_shift()).ok()
}

/// `ns continuity-handoff <subcommand> [--project DIR] [--input PATH]`.
pub fn run(args: &[String]) -> u8 {
    let (mut command, mut project) = (String::new(), String::new());
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            c
            @ ("handoff-package" | "fence-check" | "campaign-sequence" | "transition-history") => {
                c.clone_into(&mut command);
                i += 1;
            }
            "--input" | "--project" => {
                let Some(v) = args.get(i + 1) else {
                    return usage();
                };
                if args[i] == "--project" {
                    v.clone_into(&mut project);
                }
                i += 2;
            }
            "-h" | "--help" => return usage(),
            other => {
                eprintln!("continuity-handoff: unknown argument: {other}");
                return 1;
            }
        }
    }
    if command.is_empty() {
        return usage();
    }
    if command != "fence-check" {
        eprintln!(
            "continuity-handoff: {command} is unused; summarize from shift-log.md in the skill"
        );
        return 2;
    }
    let reading = if project.is_empty() {
        None
    } else {
        site_of(&project).map(|s| fence::read(&s))
    };
    let Some(reading) = reading else {
        print!("{}", fence::Reading::unavailable().json());
        return 2;
    };
    print!("{}", reading.json());
    match reading.verdict {
        Fence::Proceed => 0,
        Fence::Refuse => 1,
        Fence::Unavailable => 2,
    }
}
