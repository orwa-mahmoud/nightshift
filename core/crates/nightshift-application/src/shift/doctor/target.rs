//! What Doctor says about the work target: a damaged or tracked state folder, the work mode,
//! receipts kept outside a repository, duplicate plugin copies and where the target points.

use super::{
    command, fs, is_plain_file, is_plain_folder, project_hooks, receipts, repositories,
    shift_records, status, work_target, Act, Origin, Path, PathBuf, Report, Seen, Site, WorkMode,
};
use crate::receipt::receipts_ignore;
use crate::record::said::said;
use crate::record::sharing::{self, Repo};
use crate::system::fs::OnDisk as _;
use nightshift_domain::repositories::names;

/// The archives that were cut short and the primary records of the shift that cannot be read as
/// text. Each line appears only when there is one to report.
pub(super) fn damaged(r: &mut Report, site: &Site, origin: &Origin) {
    for j in crate::filing::archive_journal::all(site) {
        let named = if j.run.is_empty() {
            said!("theShift", "the shift")
        } else {
            said!("shiftNamed", "{shift}", shift = j.run)
        };
        r.warn(said!(
            "archiveUnfinished",
            "an archive of {shift} to {path} was started and did not finish",
            shift = named,
            path = j.dest
        ));
        let mut finish = command("repair archive");
        if !j.run.is_empty() {
            finish = format!("{finish} --shift {}", j.run);
        }
        r.act(
            Act::Confirm,
            said!(
                "archiveUnfinished",
                "finish it as the same archive with {command}; it compares both sides first, and deletes nothing an archive would not",
                command = finish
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
    let mut records: Vec<PathBuf> = ["parking-lot", "snag-log", "drafting-table"]
        .iter()
        .filter_map(|key| site.path(key))
        .collect();
    records.extend(
        site.path("punch-list")
            .map_or_default(|list| crate::shift::punch_file::files(&list)),
    );
    let folders = [
        Some(receipts::dir(site)),
        site.path("drafts"),
        site.path("parked"),
        site.path("snags"),
    ];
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
        r.broken(said!(
            "recordNotText",
            "{path} cannot be read as text",
            path = shown
        ));
        r.act(
            Act::Confirm,
            said!(
                "recordNotText",
                "keep its bytes and put it back from a surviving copy with {command}; nothing is put back when the copies disagree",
                command = format!("{} --file {shown}", command("repair record"))
            ),
        );
        r.fix(&["repair", "record", "--file", &shown]);
    }
}

/// The raw data of filed shifts a repository tracks, in one line however much there is: what to do
/// about it, and what that leaves as it is. Returns the files it names.
fn tracked_raw(r: &mut Report, site: &Site) -> Vec<String> {
    let ns = site.state().root();
    let raw = receipts_ignore::tracked_raw(ns);
    if let Some(first) = raw.first() {
        let patterns: Vec<String> = receipts_ignore::raw_patterns()
            .iter()
            .map(|p| format!("'{p}'"))
            .collect();
        r.warn(said!(
            "trackedRaw",
            "Git tracks {count} files of filed shifts' raw data under {records}/, such as {path}. To stop tracking them, run {command} and commit; the files stay on disk, and what is already committed stays in Git's history",
            count = raw.len(),
            records = site.records_name(),
            path = first,
            command = format!(
                "git -C \"{}\" rm -r --cached --quiet --ignore-unmatch -- {}",
                ns.display(),
                patterns.join(" ")
            )
        ));
    }
    raw
}

/// Files Git tracks in the records folder that its ignore rules keep private, and the raw data of
/// filed shifts whatever its rules say. A private backup answers for its raw data alone.
pub(super) fn tracked(r: &mut Report, site: &Site) {
    let ns = site.state().root();
    let raw = tracked_raw(r, site);
    let repo = Repo::of(site.workspace());
    if repo.backup {
        return;
    }
    let open = sharing::is_open(&repo).unwrap_or_else(|why| {
        eprintln!("doctor: whether Git sees the records could not be asked: {why}");
        false
    });
    if open {
        r.warn(said!(
            "recordsOpen",
            "Git sees the private files of this computer in {records}/, so a commit would share them",
            records = site.records_name()
        ));
        r.act(
            Act::Confirm,
            said!(
                "recordsOpen",
                "say which records others get, in the app under Health, Sharing, or with {command}, and the private files are left out; to share nothing, add a line {records}/ to the repository's .gitignore",
                command = "ns share --set",
                records = site.records_name()
            ),
        );
    }
    let private = sharing::tracked_ignored(&repo).unwrap_or_else(|why| {
        eprintln!("doctor: the private files Git tracks could not be listed: {why}");
        std::collections::BTreeSet::new()
    });
    for file in private.iter().filter(|f| !raw.contains(f)) {
        r.warn(said!(
            "trackedPrivate",
            "Git tracks {records}/{path}, which {records}/.gitignore keeps private. To stop tracking it, run {command} and commit; the file stays on disk, and what is already committed stays in Git's history",
            records = site.records_name(),
            path = file,
            command = format!(
                "git -C \"{}\" rm --cached --quiet -- \"{file}\"",
                ns.display()
            )
        ));
    }
}

/// The work mode, artifact receipts, plugin copies and work target. Returns whether the artifact
/// receipts path is unusable.
pub(super) fn work(r: &mut Report, site: &Site, origin: &Origin, seen: &mut Seen) -> bool {
    let unusable = if let Some(mode) = work_target::work_mode(site) {
        work_mode_lines(r, site, mode)
    } else {
        r.broken(said!(
            "workModeMalformed",
            "work mode is malformed; treating the site as unusable until Setup rewrites it"
        ));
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
    r.fact(said!(
        "workMode",
        "work mode {mode}",
        mode = super::keyed(
            format!("workMode.{}", mode.as_str()),
            mode.as_str().to_owned()
        )
    ));
    let unset = site
        .path("work-mode")
        .and_then(|p| fs::metadata(p).ok())
        .is_none_or(|m| m.len() == 0);
    if unset
        && crate::project::work_mode::propose(site.workspace()).ok() == Some(WorkMode::Artifact)
    {
        r.warn(said!(
            "workModeUnset",
            "work mode is unset; Setup would propose artifact"
        ));
        r.act(
            Act::Confirm,
            said!(
                "workModeUnset",
                "persist the proposed artifact mode with Setup; Doctor does not write work-mode"
            ),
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
        Ok(chosen) => r.fact(said!(
            "repositories",
            "repositories {names}",
            names = names(&chosen)
        )),
        Err(wrong) => {
            for why in wrong {
                r.broken(said!(
                    "repositoriesUnusable",
                    "the workspace's repositories cannot be used: {why}",
                    why = why
                ));
                r.act(
                    Act::Confirm,
                    said!(
                        "repositoriesUnusable",
                        "put the repository back, or choose the repositories again with Setup; Doctor does not change the choice"
                    ),
                );
            }
        }
    }
}

/// A folder of several repositories whose shifts are recorded to write files in it, and commit
/// in none of them.
fn unused_repositories(r: &mut Report, site: &Site) {
    let whole = crate::system::fs::resolved(site.workspace()).ok();
    if whole.is_none() || work_target::work_target(site).ok() != whole {
        return;
    }
    if crate::project::work_mode::propose(site.workspace()).ok() != Some(WorkMode::Workspace) {
        return;
    }
    r.warn(said!(
        "artifactOverRepositories",
        "work mode is artifact and this folder holds several Git repositories ({names}); a shift writes files here and commits in none of them",
        names = names(&repositories::offered(site.workspace()))
    ));
    r.act(
        Act::Confirm,
        said!(
            "artifactOverRepositories",
            "to work in the repositories, run Setup again and choose workspace mode with the ones to work on, or repository mode with one; to keep writing files only, leave it as it is"
        ),
    );
}

/// An artifact shift's receipt count and latest receipt. Returns whether the receipts path is
/// unusable.
pub(super) fn artifact_receipts(r: &mut Report, site: &Site) -> bool {
    let dir = receipts::dir(site);
    let usable = is_plain_folder(&dir);
    r.fact(said!(
        "artifactReceipts",
        "artifact receipts {count}",
        count = status::receipt_count(site)
    ));
    if let Some(latest) = usable.then(|| status::latest_receipt_path(&dir)).flatten() {
        let name = latest.rsplit('/').next().unwrap_or_default().to_owned();
        r.fact(said!(
            "latestReceipt",
            "latest artifact receipt {name}",
            name = name
        ));
    }
    if !dir.is_named() || usable {
        return false;
    }
    r.broken(said!(
        "receiptsUnusable",
        "artifact receipts path is not a usable directory"
    ));
    r.act(
        Act::Confirm,
        said!(
            "receiptsUnusable",
            "replace the unusable receipts path with a real directory so receipts can land; Doctor does not rewrite it"
        ),
    );
    true
}

/// A warning for each host where more than one Nightshift copy answered one session.
pub(super) fn duplicate_copies(r: &mut Report, site: &Site) {
    for host in crate::host::hosts::names() {
        let copies = shift_records::clashing_copies(site, host, 86400);
        if copies.len() > 1 {
            let named: Vec<String> = copies
                .iter()
                .map(|(root, v)| format!("{root} ({v})"))
                .collect();
            r.warn(said!(
                "duplicateCopies",
                "{count} Nightshift copies answered one {host} session: {copies} - disable the extra copy in this host's plugin settings and leave copies installed by another host enabled",
                count = copies.len(),
                host = host,
                copies = named.join(" and ")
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
            r.fact(said!(
                "workTarget",
                "work target {path}",
                path = seen.target
            ));
        }
        Err(e) => {
            seen.target = site.workspace().display().to_string();
            match e {
                work_target::TargetError::Scratch => {
                    r.warn(said!(
                        "targetScratch",
                        "work target is a disposable scratch workspace"
                    ));
                }
                work_target::TargetError::Ambiguous => {
                    r.warn(said!(
                        "targetAmbiguous",
                        "work target is ambiguous: this folder holds several Git checkouts ({names}) and none is chosen",
                        names = child_checkouts(site)
                    ));
                    r.act(
                        Act::Confirm,
                        said!(
                            "targetAmbiguous",
                            "run Setup and choose one repository as the work target, or workspace mode with the ones to work on; Doctor does not choose"
                        ),
                    );
                }
                work_target::TargetError::Unresolved => {
                    r.warn(said!(
                        "targetUnresolved",
                        "work target could not be resolved; treating workspace as the code root"
                    ));
                }
            }
        }
    }
}
