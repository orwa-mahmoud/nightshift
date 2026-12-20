//! What Doctor says about the work target: a damaged or tracked state folder, the work mode,
//! receipts kept outside a repository, duplicate plugin copies and where the target points.

use super::{
    command, fs, is_plain_file, is_plain_folder, project_hooks, receipts, repositories,
    shift_records, status, work_target, Act, Origin, Path, PathBuf, Report, Seen, Site, WorkMode,
};
use nightshift_domain::repositories::names;

/// The archives that were cut short and the primary records of the shift that cannot be read as
/// text. Each line appears only when there is one to report.
pub(super) fn damaged(r: &mut Report, site: &Site, origin: &Origin) {
    for j in crate::archive_journal::all(site) {
        let named = if j.run.is_empty() {
            "the shift".to_owned()
        } else {
            j.run.clone()
        };
        r.warn(format!(
            "an archive of {named} to {} was started and did not finish",
            j.dest
        ));
        let run_flag = if j.run.is_empty() {
            String::new()
        } else {
            format!(" --shift {}", j.run)
        };
        r.act(
            Act::Confirm,
            format!(
                "finish it as the same archive with {}{run_flag}; it compares both sides first, and deletes nothing an archive would not",
                command("repair archive")
            ),
        );
        let mut fix = vec!["repair", "archive"];
        if !j.run.is_empty() {
            fix.extend(["--shift", j.run.as_str()]);
        }
        r.fix(&fix);
    }
    let unreadable = |file: &Path| {
        is_plain_file(file)
            && fs::read(file).is_ok_and(|bytes| std::str::from_utf8(&bytes).is_err())
    };
    let mut records: Vec<PathBuf> = ["punch-list", "parking-lot", "snag-log", "drafting-table"]
        .iter()
        .filter_map(|key| site.path(key))
        .collect();
    let folders = [Some(receipts::dir(site)), site.path("drafts")];
    for entries in folders
        .iter()
        .flatten()
        .filter_map(|d| fs::read_dir(d).ok())
    {
        let mut pages: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "md"))
            .collect();
        pages.sort();
        records.extend(pages);
    }
    for file in records.iter().filter(|f| unreadable(f)) {
        let shown = file
            .strip_prefix(&origin.workspace)
            .unwrap_or(file)
            .to_string_lossy()
            .replace('\\', "/");
        r.broken(format!("{shown} cannot be read as text"));
        r.act(
            Act::Confirm,
            format!(
                "keep its bytes and put it back from a surviving copy with {} --file {shown}; nothing is put back when the copies disagree",
                command("repair record")
            ),
        );
        r.fix(&["repair", "record", "--file", &shown]);
    }
}

/// Files Git tracks under `.nightshift/` that its ignore rules keep private.
pub(super) fn tracked(r: &mut Report, ns: &Path) {
    if fs::symlink_metadata(ns.join(".git")).is_ok() {
        return;
    }
    let inside = std::process::Command::new("git")
        .arg("-C")
        .arg(ns)
        .args(["rev-parse", "--is-inside-work-tree"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !inside {
        return;
    }
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(ns)
        .args(["ls-files", "-ci", "--exclude-standard", "--", "."])
        .stderr(std::process::Stdio::null())
        .output()
        .map_or_default(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    for file in out.lines().filter(|l| !l.is_empty()) {
        r.warn(format!("Git tracks .nightshift/{file}, which .nightshift/.gitignore keeps private; untrack it with git rm --cached"));
    }
}

/// The work mode, artifact receipts, plugin copies and work target. Returns whether the artifact
/// receipts path is unusable.
pub(super) fn work(r: &mut Report, site: &Site, origin: &Origin, seen: &mut Seen) -> bool {
    let unusable = if let Some(mode) = work_target::work_mode(site) {
        work_mode_lines(r, site, mode)
    } else {
        r.broken("work mode is malformed; treating the site as unusable until Setup rewrites it");
        false
    };
    duplicate_copies(r, site);
    target_lines(r, site, seen);
    project_hooks(r, origin, site, &seen.target);
    unusable
}

/// The work mode, whether Setup would propose another, and an artifact shift's receipts. Returns
/// whether the artifact receipts path is unusable.
pub(super) fn work_mode_lines(r: &mut Report, site: &Site, mode: WorkMode) -> bool {
    r.fact(format!("work mode {}", mode.as_str()));
    let unset = site
        .path("work-mode")
        .and_then(|p| fs::metadata(p).ok())
        .is_none_or(|m| m.len() == 0);
    if unset && crate::work_mode::propose(site.workspace()).ok() == Some(WorkMode::Artifact) {
        r.warn("work mode is unset; Setup would propose artifact");
        r.act(
            Act::Confirm,
            "persist the proposed artifact mode with Setup; Doctor does not write work-mode",
        );
    }
    match mode {
        WorkMode::Workspace => chosen_repositories(r, site),
        WorkMode::Artifact if !unset => unused_repositories(r, site),
        _ => {}
    }
    mode == WorkMode::Artifact && artifact_receipts(r, site)
}

/// The repositories a workspace works on, or what is wrong with the choice on record.
fn chosen_repositories(r: &mut Report, site: &Site) {
    match repositories::selected(site) {
        Ok(chosen) => r.fact(format!("repositories {}", names(&chosen))),
        Err(wrong) => {
            for why in wrong {
                r.broken(format!(
                    "the workspace's repositories cannot be used: {why}"
                ));
                r.act(
                    Act::Confirm,
                    "put the repository back, or choose the repositories again with Setup; Doctor does not change the choice",
                );
            }
        }
    }
}

/// A folder of several repositories whose shifts are recorded to write files in it, and commit
/// in none of them.
fn unused_repositories(r: &mut Report, site: &Site) {
    let whole = crate::paths::resolved(site.workspace()).ok();
    if whole.is_none() || work_target::work_target(site).ok() != whole {
        return;
    }
    if crate::work_mode::propose(site.workspace()).ok() != Some(WorkMode::Workspace) {
        return;
    }
    r.warn(format!(
        "work mode is artifact and this folder holds several Git repositories ({}); a shift writes files here and commits in none of them",
        names(&repositories::offered(site.workspace()))
    ));
    r.act(
        Act::Confirm,
        "to work in the repositories, run Setup again and choose workspace mode with the ones to work on, or repository mode with one; to keep writing files only, leave it as it is",
    );
}

/// An artifact shift's receipt count and latest receipt. Returns whether the receipts path is
/// unusable.
pub(super) fn artifact_receipts(r: &mut Report, site: &Site) -> bool {
    let dir = receipts::dir(site);
    let usable = is_plain_folder(&dir);
    r.fact(format!("artifact receipts {}", status::receipt_count(site)));
    if let Some(latest) = usable.then(|| status::latest_receipt_path(&dir)).flatten() {
        let name = latest.rsplit('/').next().unwrap_or_default().to_owned();
        r.fact(format!("latest artifact receipt {name}"));
    }
    if fs::symlink_metadata(&dir).is_err() || usable {
        return false;
    }
    r.broken("artifact receipts path is not a usable directory");
    r.act(Act::Confirm, "replace the unusable receipts path with a real directory so receipts can land; Doctor does not rewrite it");
    true
}

/// A warning for each host where more than one Nightshift copy answered one session.
pub(super) fn duplicate_copies(r: &mut Report, site: &Site) {
    for host in crate::hosts::names() {
        let copies = shift_records::hook_copies(site, host, 86400);
        if copies.len() > 1 {
            let named: Vec<String> = copies
                .iter()
                .map(|(root, v)| format!("{root} ({v})"))
                .collect();
            r.warn(format!(
                "{} Nightshift copies answered one {host} session: {} - disable the extra copy in this host's plugin settings and leave copies installed by another host enabled",
                copies.len(),
                named.join(" and ")
            ));
        }
    }
}

/// The folders of the checkouts in the workspace, linked worktrees included, for a person to read.
fn child_checkouts(site: &Site) -> String {
    repositories::children(site.workspace())
        .unwrap_or_default()
        .iter()
        .filter_map(|top| top.file_name())
        .map(|name| name.to_string_lossy())
        .collect::<Vec<_>>()
        .join(", ")
}

/// The work target, the workspace standing in when it cannot be resolved.
pub(super) fn target_lines(r: &mut Report, site: &Site, seen: &mut Seen) {
    match work_target::work_target(site) {
        Ok(t) => {
            seen.target = t.display().to_string();
            r.fact(format!("work target {}", seen.target));
        }
        Err(e) => {
            seen.target = site.workspace().display().to_string();
            match e {
                work_target::TargetError::Scratch => {
                    r.warn("work target is a disposable scratch workspace");
                }
                work_target::TargetError::Ambiguous => {
                    r.warn(format!(
                        "work target is ambiguous: this folder holds several Git checkouts ({}) and none is chosen",
                        child_checkouts(site)
                    ));
                    r.act(
                        Act::Confirm,
                        "run Setup and choose one repository as the work target, or workspace mode with the ones to work on; Doctor does not choose",
                    );
                }
                work_target::TargetError::Unresolved => {
                    r.warn(
                        "work target could not be resolved; treating workspace as the code root",
                    );
                }
            }
        }
    }
}
