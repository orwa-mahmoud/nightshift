//! What a record is by the place it is kept in: evidence, which no migration writes again, and the
//! settings and agent records a shift keeps of its own.

use std::path::Path;

use nightshift_domain::layout::{
    AGENTS_FOLDER, LAYOUT_3_AGENTS_FOLDER, LAYOUT_3_RUNTIME_FOLDER, LAYOUT_3_SHIFTS_FOLDER,
    RUNTIME_FOLDER, SHIFTS_FOLDER, STATE_FOLDER,
};

use super::layout4::{OLD_ACCOUNTS, OLD_RECORD};
use super::walk;
use crate::project::state_dir::is_plain_file;
use nightshift_domain::path_text::under;

/// The folder a shift's evidence is kept in, inside its runtime folder.
const EVIDENCE: &str = "evidence";
/// The evidence folder's one neighbour an early layout kept a catalog in.
const EVIDENCE_KINDS: &str = "evidence/kinds";
/// The folder a shift's receipts are kept in, each item's evidence in a folder beside its receipt.
const RECEIPTS: &str = "receipts";
/// A competition's record beside its item's receipt, in either layout.
const COMPETITIONS: [&str; 2] = [OLD_RECORD, crate::crew::competition::FILE];
/// The folder of the accounts of its candidates, in either layout.
const ACCOUNTS: [&str; 2] = [OLD_ACCOUNTS, crate::crew::competition::FOLDER];

/// The part of `rel` after the folder named by one of `roots` and one folder inside it.
fn past<'r>(rel: &'r str, roots: &[&str]) -> Option<&'r str> {
    let (root, rest) = rel.split_once('/')?;
    roots.contains(&root).then_some(())?;
    rest.split_once('/').map(|(_, inside)| inside)
}

/// Where `rel` is inside the folder of the shift, live or filed under `archive`, or of the agent
/// it belongs to; `None` for a record of the whole project.
fn inside_shift<'r>(rel: &'r str, archive: &str) -> Option<&'r str> {
    let shifts = [LAYOUT_3_SHIFTS_FOLDER, SHIFTS_FOLDER];
    let filed = rel
        .strip_prefix(archive)
        .filter(|_| !archive.is_empty())
        .and_then(|r| r.strip_prefix('/'))
        .and_then(|r| r.split_once('/'))
        .map(|(_, inside)| past(inside, &shifts).unwrap_or(inside));
    let shift = filed.or_else(|| past(rel, &shifts))?;
    Some(past(shift, &[LAYOUT_3_AGENTS_FOLDER, AGENTS_FOLDER]).unwrap_or(shift))
}

/// `rel` without the runtime folder it opens with.
fn past_runtime(rel: &str) -> Option<&str> {
    [LAYOUT_3_RUNTIME_FOLDER, RUNTIME_FOLDER]
        .iter()
        .find_map(|r| rel.strip_prefix(r)?.strip_prefix('/'))
}

/// Whether a folder called `name` holds what was saved as proof, or a project saved whole.
pub(super) fn is_proof_folder(name: &str) -> bool {
    [EVIDENCE, RECEIPTS, STATE_FOLDER].contains(&name)
}

/// Whether the record at `rel` is evidence: a file of a shift's evidence folder, or one kept
/// beside a receipt, other than a competition's record and the accounts of its candidates.
pub(super) fn is_evidence(rel: &str, archive: &str) -> bool {
    let shift = inside_shift(rel, archive);
    let inside = shift.unwrap_or(rel);
    if shift.is_none() && rel.starts_with(&format!("{EVIDENCE_KINDS}/")) {
        return false;
    }
    let kept = |dir: &str, path: &str| path.split_once('/').is_some_and(|(d, _)| d == dir);
    if kept(EVIDENCE, inside) || past_runtime(inside).is_some_and(|r| kept(EVIDENCE, r)) {
        return true;
    }
    let Some(beside) = past(inside, &[RECEIPTS]) else {
        return false;
    };
    let account = beside
        .split_once('/')
        .is_some_and(|(folder, file)| ACCOUNTS.contains(&folder) && !file.contains('/'));
    !COMPETITIONS.contains(&beside) && !account
}

/// Whether the file at `rel` is the record `name` of a shift or an agent, live or filed, or of a
/// project whose one shift an early layout kept at the top; in the runtime folder, or, as the
/// earliest layout filed it, beside the punch list.
pub(super) fn is_shift_record(rel: &str, archive: &str, name: &str) -> bool {
    let inside = inside_shift(rel, archive).unwrap_or(rel);
    inside == name || past_runtime(inside) == Some(name)
}

/// The folders under `root` that hold a project saved in a record: a state folder, or a folder
/// with a state version of its own.
pub(super) fn samples(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    walk(root, root, &mut |rel, is_file| {
        let (dir, name) = rel.rsplit_once('/').unwrap_or(("", rel));
        if is_file && name == "state-version" && !dir.is_empty() {
            out.push(dir.to_owned());
        } else if !is_file && name == STATE_FOLDER && !is_plain_file(&root.join(rel)) {
            out.push(under(dir, name));
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::{is_evidence, is_shift_record};

    #[test]
    fn evidence_is_known_by_its_place() {
        for rel in [
            "runs/night/run/evidence/a.md",
            "shifts/night/runtime/evidence/deep/a.md",
            "runs/night/helpers/helper-ab12/run/evidence/a.md",
            "runs/night/receipts/01-one-ab12/sample/README.md",
            "archive/2026-12-01/runs/night/run/evidence/a.md",
            "archive/night/receipts/01-one-ab12/notes.md",
            "run/evidence/a.md",
            "evidence/a.md",
        ] {
            assert!(is_evidence(rel, "archive"), "{rel}");
        }
        for rel in [
            "runs/night/receipts/01-one-ab12.md",
            "runs/night/receipts/02-two-cd34/attempts.md",
            "archive/night/receipts/02-two-cd34/attempts/attempt-2.md",
            "shifts/night/receipts/02-two-cd34/competition.md",
            "shifts/night/receipts/02-two-cd34/candidates/candidate-2.md",
            "archive/history-index.md",
            "evidence/kinds/a.md",
            "catalogs/evidence/a.md",
            "inbox/decisions/evidence.md",
        ] {
            assert!(!is_evidence(rel, "archive"), "{rel}");
        }
    }

    #[test]
    fn a_shift_record_is_known_by_its_place() {
        for rel in [
            "runs/night/run/shift-policy.json",
            "shifts/night/agents/builder-ab12/runtime/shift-policy.json",
            "filed/2026-12-01/runs/night/run/shift-policy.json",
            "filed/2026-10-01/shift-policy.json",
            "run/shift-policy.json",
            "shift-policy.json",
        ] {
            assert!(is_shift_record(rel, "filed", "shift-policy.json"), "{rel}");
        }
        for rel in [
            "runs/night/receipts/01-one-ab12/sample/shift-policy.json",
            "runs/night/run/evidence/shift-policy.json",
            "runs/night/work/run/shift-policy.json",
        ] {
            assert!(!is_shift_record(rel, "filed", "shift-policy.json"), "{rel}");
        }
    }
}
