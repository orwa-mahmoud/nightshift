//! `ns evidence-archive`: file tonight's findings ledger into the shift's archive folder, at the
//! path the ledger has live, and leave the live file empty. Records move through a staged file
//! beside the ledger, so an archive interrupted anywhere and run again files each record once.
//! Exit 0 filed or nothing to do, 1 usage, 2 a contract failure.

use std::fs;
use std::path::Path;

use nightshift_infra::lock::PidLock;
use nightshift_infra::site::Site;
use nightshift_infra::state_dir::is_plain_file;
use nightshift_infra::workspace::workspace_root;
use nightshift_infra::{archive, archive_files, clock, evidence_compare, work_target};

const USAGE: &str = include_str!("../../usage/evidence-archive.txt");

fn die(message: &str, code: u8) -> u8 {
    eprintln!("evidence-archive: {message}");
    code
}

fn usage() -> u8 {
    eprint!("{USAGE}");
    1
}

/// Append the staged records to the filed ledger once, then remove the stage.
fn file_stage(stage: &Path, dest: &Path) -> Result<(), String> {
    if !is_plain_file(stage) {
        return Ok(());
    }
    let staged = fs::read(stage).map_err(|e| format!("cannot read {}: {e}", stage.display()))?;
    let filed = if is_plain_file(dest) {
        fs::read(dest).unwrap_or_default()
    } else {
        Vec::new()
    };
    if !(is_plain_file(dest) && filed.ends_with(&staged)) {
        let mut all = filed;
        all.extend_from_slice(&staged);
        nightshift_infra::write::replace_bytes(dest, &all).map_err(|e| {
            format!(
                "cannot append {} to {}: {e}",
                stage.display(),
                dest.display()
            )
        })?;
    }
    fs::remove_file(stage).map_err(|e| format!("cannot remove {}: {e}", stage.display()))
}

/// `ns evidence-archive --project DIR [--shift-id ID]`.
pub fn run(args: &[String]) -> u8 {
    let (mut project, mut shift) = (super::default_project(), String::new());
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            a @ ("--project" | "--shift-id") => {
                let Some(v) = args.get(i + 1) else {
                    return usage();
                };
                if a == "--project" {
                    project = v.into();
                } else {
                    v.clone_into(&mut shift);
                }
                i += 2;
            }
            "-h" | "--help" => return usage(),
            other => return die(&format!("unknown argument: {other}"), 1),
        }
    }
    let ws = workspace_root(&project).unwrap_or_else(|_| project.clone());
    let Ok(site) = Site::open(&ws, super::named_run()) else {
        return 0;
    };
    let Some(ledger) = evidence_compare::ledger_path(&site) else {
        return 0;
    };
    let name = ledger.file_name().unwrap_or_default().to_string_lossy();
    let stage = ledger.with_file_name(format!("{name}.archiving"));
    let lock = ledger.with_file_name(format!("{name}.lock"));
    let live = is_plain_file(&ledger) && fs::metadata(&ledger).is_ok_and(|m| m.len() > 0);
    if !live && !is_plain_file(&stage) {
        return 0;
    }
    if shift.is_empty() {
        shift = work_target::policy_shift_id(&site).unwrap_or_default();
    }
    if shift.is_empty() {
        "unknown".clone_into(&mut shift);
    }
    let Ok(dated) = archive::group(&site, &clock::today(), &shift) else {
        return die("archive.root must name a directory inside .nightshift/", 2);
    };
    if fs::symlink_metadata(&dated).is_ok_and(|m| m.file_type().is_symlink()) {
        return die("refuse to write through a symlink archive path", 2);
    }
    let rel = site.layout().relative("evidence", "").unwrap_or_default();
    let dest = dated
        .join(rel)
        .join(nightshift_domain::layout::FINDINGS_FILE);
    if !archive_files::dest_ok(&dest) {
        return die(&format!("refuse to write through {}", dest.display()), 2);
    }
    if let Some(parent) = dest.parent() {
        if let Err(e) = fs::create_dir_all(parent) {
            return die(&format!("cannot create {}: {e}", parent.display()), 2);
        }
    }
    let Some(_held) = PidLock::acquire(&lock, 50) else {
        return die(
            &format!(
                "the ledger {} stayed locked by another writer for ten seconds",
                ledger.display()
            ),
            2,
        );
    };
    if let Err(e) = file_stage(&stage, &dest) {
        return die(&e, 2);
    }
    if is_plain_file(&ledger) && fs::metadata(&ledger).is_ok_and(|m| m.len() > 0) {
        if let Err(e) = fs::rename(&ledger, &stage) {
            return die(&format!("cannot stage {}: {e}", ledger.display()), 2);
        }
        if let Err(e) = fs::write(&ledger, "") {
            return die(&format!("cannot empty {}: {e}", ledger.display()), 2);
        }
        if let Err(e) = file_stage(&stage, &dest) {
            return die(&e, 2);
        }
    }
    println!("{}", dest.display());
    0
}
