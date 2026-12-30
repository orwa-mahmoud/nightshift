//! The evidence check: whether the files an item's `- Evidence:` lines name, and the files its
//! catalog kinds ask for, are present beside its receipt and of the type they claim. The check only
//! confirms presence; it never claims the work is right.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use nightshift_domain::snag::Snag;
use std::cell::LazyCell;
use std::path::{Path, PathBuf};

use nightshift_domain::catalog::evidence_block;
use nightshift_domain::evidence as ev;
use nightshift_domain::line_ends::without_mark;
use nightshift_domain::punch;

use crate::project::site::Site;
use crate::project::state_dir::{is_plain_file, is_plain_folder};
use crate::receipt::receipt_files::write_block;

const UNAVAILABLE_MARK: &str = "<!-- nightshift:evidence-unavailable -->";

fn punch_text(site: &Site) -> Option<String> {
    site.path("punch-list")
        .filter(|p| is_plain_file(p))
        .and_then(|p| crate::shift::punch_file::read(&p).ok())
}

fn shift_value(site: &Site, key: &str) -> String {
    crate::rules::prefs::pref(site, "receipts", &format!("evidence.{key}"))
}

/// The item's setting in force for `field`.
#[must_use]
pub fn effective(site: &Site, line: &str, field: &str) -> String {
    ev::effective(line, field, &|key| shift_value(site, key))
}

fn kind_file(site: &Site, kind: &str) -> Option<PathBuf> {
    crate::rules::catalog::file(
        "evidence-check",
        &crate::installed::plugin::root()?,
        Some(site),
        "evidence",
        kind,
    )
}

fn typed(path: &Path, kind: &str) -> bool {
    match kind {
        "image" => fs::read(path).is_ok_and(|b| ev::is_image(&b)),
        "json" => {
            let text = fs::read_to_string(path);
            text.is_ok_and(|t| serde_json::from_str::<serde_json::Value>(without_mark(&t)).is_ok())
        }
        "text" | "any" => true,
        _ => false,
    }
}

/// Why one named file does not count: missing, a link or not a file, empty, or not its type.
#[must_use]
pub fn file_problem(dir: &Path, name: &str) -> Option<String> {
    let path = dir.join(name);
    if !path.is_there() && !path.is_link() {
        return Some(format!("missing {name}"));
    }
    if path.is_link() || !path.holds_file() {
        return Some(format!("link {name}"));
    }
    if fs::metadata(&path).is_ok_and(|m| m.len() == 0) {
        return Some(format!("empty {name}"));
    }
    (!typed(&path, ev::type_of(name))).then(|| format!("type {name}"))
}

/// A shell glob of `*`, `?` and `[…]` against one file name; a leading dot is matched only by a
/// leading dot.
#[must_use]
pub fn glob(pattern: &str, name: &str) -> bool {
    if name.starts_with('.') && !pattern.starts_with('.') {
        return false;
    }
    let p: Vec<char> = pattern.chars().collect();
    let n: Vec<char> = name.chars().collect();
    glob_chars(&p, &n)
}

/// `glob` over characters.
fn glob_chars(p: &[char], n: &[char]) -> bool {
    match p.first() {
        None => n.is_empty(),
        Some('*') => (0..=n.len()).any(|i| glob_chars(&p[1..], &n[i..])),
        Some('?') => !n.is_empty() && glob_chars(&p[1..], &n[1..]),
        Some('[') => {
            let Some(close) = p.iter().skip(1).position(|c| *c == ']').map(|i| i + 1) else {
                return n.first() == Some(&'[') && glob_chars(&p[1..], &n[1..]);
            };
            let Some(c) = n.first() else { return false };
            let set = &p[1..close];
            let (negate, set) = match set.first() {
                Some('!' | '^') => (true, &set[1..]),
                _ => (false, set),
            };
            let mut hit = false;
            let mut i = 0;
            while i < set.len() {
                if i + 2 < set.len() && set[i + 1] == '-' {
                    hit |= (set[i]..=set[i + 2]).contains(c);
                    i += 3;
                } else {
                    hit |= set[i] == *c;
                    i += 1;
                }
            }
            hit != negate && glob_chars(&p[close + 1..], &n[1..])
        }
        Some(ch) => n.first() == Some(ch) && glob_chars(&p[1..], &n[1..]),
    }
}

/// The files a kind asks for, as the agent that owes them reads it: `command.txt`, or
/// `2 files matching *.png (image)`.
fn wanted(files: &str, min: usize, kind_type: &str) -> String {
    let named = match min {
        1 if !files.contains(['*', '?', '[']) => files.to_owned(),
        1 => format!("a file matching {files}"),
        _ => format!("{min} files matching {files}"),
    };
    match kind_type {
        "image" | "json" => format!("{named} ({kind_type})"),
        _ => named,
    }
}

/// Why a kind's files do not count: the kind is unknown, its entry cannot be checked, or the files it
/// asks for are not there, each named.
fn kind_problem(site: &Site, dir: &Path, kind: &str) -> Option<String> {
    if kind_file(site, kind).is_none() {
        return Some(format!("missing kind {kind}"));
    }
    let (files, min, kind_type) = kind_block(site, kind)?;
    if !usable(&files, min, &kind_type) {
        return Some(format!(
            "{kind} has an evidence-check block that cannot be used: files: is one file name or pattern, min: is 1 or more, type: is image, text, json or any"
        ));
    }
    let count = if is_plain_folder(dir) {
        fs::read_dir(dir).map_or(0, |e| {
            e.filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| {
                    p.file_name()
                        .is_some_and(|n| glob(&files, &n.to_string_lossy()))
                })
                .filter(|p| {
                    is_plain_file(p)
                        && fs::metadata(p).is_ok_and(|m| m.len() > 0)
                        && typed(p, &kind_type)
                })
                .count()
        })
    } else {
        0
    };
    (count < min).then(|| format!("{kind} needs {}", wanted(&files, min, &kind_type)))
}

/// The files a kind's `evidence-check` block asks for, how many, and their type; `None` when its
/// entry holds no such block.
fn kind_block(site: &Site, kind: &str) -> Option<(String, usize, String)> {
    let file = kind_file(site, kind)?;
    let (files, min, kind_type) = evidence_block(&fs::read_to_string(file).unwrap_or_default())?;
    Some((files, min.parse::<usize>().unwrap_or(0), kind_type))
}

/// Whether a kind's block asks for something that can be looked for.
fn usable(files: &str, min: usize, kind_type: &str) -> bool {
    !files.is_empty()
        && !files.contains('/')
        && !files.contains("..")
        && min > 0
        && matches!(kind_type, "image" | "text" | "json" | "any")
}

/// The file each of an item's evidence kinds asks for, as the hold says it, for the notice at the
/// item's start: `code/cli-or-tooling/command needs command.txt`. A kind whose entry is missing, or
/// cannot be used, is left out: the check names it.
#[must_use]
pub fn kind_wants(site: &Site, line: &str) -> Vec<String> {
    ev::kinds(line)
        .iter()
        .filter_map(|kind| {
            let (files, min, kind_type) = kind_block(site, kind)?;
            usable(&files, min, &kind_type)
                .then(|| format!("{kind} needs {}", wanted(&files, min, &kind_type)))
        })
        .collect()
}

/// What is missing or wrong in an item's evidence, one line each; nothing when the check is off or
/// the receipt marks the evidence unavailable.
///
/// # Errors
/// The receipt, or an owner's evidence kind the item names, could not be read.
pub fn problems(site: &Site, punch_text: &str, label: &str) -> Result<Vec<String>, String> {
    let line = punch::item_evidence(punch_text, label);
    if effective(site, &line, "check") == "off" {
        return Ok(Vec::new());
    }
    let id = punch::item_id_for(punch_text, label);
    let receipt =
        crate::receipt::receipts::path(site, label, (!id.is_empty()).then_some(id.as_str()));
    let text = if is_plain_file(&receipt) {
        Some(fs::read_to_string(&receipt).map_err(|e| format!("{}: {e}", receipt.display()))?)
    } else {
        None
    };
    if text
        .as_deref()
        .is_some_and(|t| t.lines().any(|l| l == UNAVAILABLE_MARK))
    {
        return Ok(Vec::new());
    }
    let dir = receipt.with_extension("");
    let mut out: Vec<String> = ev::files(&line)
        .iter()
        .filter_map(|f| file_problem(&dir, f))
        .collect();
    if text.as_deref().is_some_and(|t| {
        t.lines()
            .any(|l| nightshift_domain::line_ends::bare(l) == "## Database changes")
    }) {
        out.extend(file_problem(
            &dir,
            crate::receipt::receipts_index::DATABASE_FACTS,
        ));
    }
    for kind in ev::kinds(&line) {
        let locked = crate::installed::plugin::root().and_then(|root| {
            crate::rules::catalog::unreadable(&root, Some(site), "evidence", &kind)
        });
        if let Some(file) = locked {
            return Err(format!("{}: cannot be read", file.display()));
        }
        out.extend(kind_problem(site, &dir, &kind));
    }
    Ok(out)
}

fn mechanical(site: &Site, line: &str) -> bool {
    if !ev::files(line).is_empty() {
        return true;
    }
    ev::kinds(line).iter().any(|k| {
        kind_file(site, k)
            .is_none_or(|f| evidence_block(&fs::read_to_string(f).unwrap_or_default()).is_some())
    })
}

/// The receipt's evidence block for an item, or `None` when the check is off.
#[must_use]
pub fn receipt_text(site: &Site, punch_text: &str, label: &str) -> Option<String> {
    let line = punch::item_evidence(punch_text, label);
    if effective(site, &line, "check") == "off" {
        return None;
    }
    let problems = match problems(site, punch_text, label) {
        Ok(p) => p,
        Err(why) => return Some(format!("Evidence could not be checked: {why}\n")),
    };
    let list = problems.iter().fold(String::new(), |out, p| out + p + "\n");
    Some(if mechanical(site, &line) {
        if problems.is_empty() {
            "present\n".to_owned()
        } else {
            list
        }
    } else {
        format!("Nothing mechanical to check.\n{list}")
    })
}

/// Record the item's evidence check in its receipt at its tick.
///
/// # Errors
/// The receipt's block could not be written.
pub fn record(site: &Site, label: &str) -> std::io::Result<()> {
    if !crate::shift::shift_records::receipts_enabled(site) {
        return Ok(());
    }
    let Some(punch_text) = punch_text(site) else {
        return Ok(());
    };
    let Some(text) = receipt_text(site, &punch_text, label) else {
        return Ok(());
    };
    let receipt = crate::receipt::receipts::path(site, label, None);
    if !is_plain_file(&receipt)
        || fs::read_to_string(&receipt).is_ok_and(|t| t.lines().any(|l| l == UNAVAILABLE_MARK))
    {
        return Ok(());
    }
    write_block(&receipt, "evidence-check", &text)
}

fn ticked(punch_text: &str) -> Vec<String> {
    punch::items(punch_text)
        .into_iter()
        .filter(|i| i.state.as_str() == "ticked")
        .map(|i| i.label)
        .collect()
}

/// A ticked item whose blocking evidence is not there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lacking {
    pub label: String,
    /// What is missing or wrong, as [`problems`] says it.
    pub problems: Vec<String>,
}

/// Each item of `punch_text` ticked since the shift came to this computer whose blocking evidence is not there, in list
/// order, looked for only as far as it is asked. Evidence Git does not share stays where it was made.
fn lacking_in<'a>(site: &'a Site, punch_text: &'a str) -> impl Iterator<Item = Lacking> + 'a {
    let of_shift = LazyCell::new(|| shift_value(site, "check"));
    let before = crate::checkout::shared_shift::done_before(site);
    let here = ticked(punch_text)
        .into_iter()
        .filter(move |label| !before.contains(label));
    here.filter_map(move |label| {
        let line = punch::item_evidence(punch_text, &label);
        if ev::effective(&line, "check", &|_| of_shift.clone()) != "block" {
            return None;
        }
        let problems = problems(site, punch_text, &label)
            .ok()
            .filter(|p| !p.is_empty())?;
        Some(Lacking { label, problems })
    })
}

/// The ticked items whose blocking evidence is not there, in list order.
#[must_use]
pub fn lacking(site: &Site) -> Vec<Lacking> {
    let Some(punch_text) = punch_text(site) else {
        return Vec::new();
    };
    lacking_in(site, &punch_text).collect()
}

/// The clock-out hold: the first ticked item whose blocking evidence is not there.
#[must_use]
pub fn hold(site: &Site) -> Option<String> {
    let punch_text = punch_text(site)?;
    let Lacking { label, problems } = lacking_in(site, &punch_text).next()?;
    Some(format!(
        "DO NOT STOP — {label} is ticked and its evidence is not present: {}. A present file is a regular, non-empty file of the type it claims. The tick stands once those files are there.\n",
        problems.join(", ")
    ))
}

fn park(site: &Site, title: &str, default: &str, reason: &str) -> bool {
    if let Some(lot) = crate::shift::shift_page::parking_entries(site).filter(|l| is_plain_file(l))
    {
        if fs::read_to_string(lot).is_ok_and(|t| t.contains(title)) {
            return true;
        }
    }
    crate::record::decisions::parking_add(site, &format!("- {title} · {default} · {reason}"))
        .is_ok()
}

/// Park each ticked item whose blocking evidence could not be checked, and say which.
///
/// # Errors
/// A parking entry could not be written; the message names the items.
pub fn park_unreadable(site: &Site) -> Result<String, String> {
    let Some(punch_text) = punch_text(site) else {
        return Ok(String::new());
    };
    let (mut parked, mut failed) = (Vec::new(), Vec::new());
    for label in ticked(&punch_text) {
        let line = punch::item_evidence(&punch_text, &label);
        if effective(site, &line, "check") != "block" {
            continue;
        }
        let Err(why) = problems(site, &punch_text, &label) else {
            continue;
        };
        let reason = why.lines().next().unwrap_or("").replace(['\t', '\r'], " ");
        let reason = if reason.is_empty() {
            "the item receipt could not be read".to_owned()
        } else {
            reason
        };
        if park(
            site,
            &format!("Evidence for {label} could not be checked"),
            "restore read access to its receipt; the tick stands",
            &reason,
        ) {
            parked.push(label);
        } else {
            failed.push(label);
        }
    }
    let mut out = String::new();
    if !parked.is_empty() {
        for part in [
            "evidence could not be checked for ",
            &parked.join(", "),
            "; parked for the owner, the tick stands\n",
        ] {
            out.push_str(part);
        }
    }
    if failed.is_empty() {
        return Ok(out);
    }
    for part in [
        "evidence could not be checked for ",
        &failed.join(", "),
        ", and its parking entry could not be written; the tick stands\n",
    ] {
        out.push_str(part);
    }
    Err(out)
}

/// Record that an item's evidence could not be produced, and act on the item's setting: `hold`
/// closes it as stopped with an accepted-tradeoff snag, `park` parks a decision and leaves it
/// open, `note` ticks it. Returns the mode acted on; `None` for an unknown item or a write that
/// failed.
#[must_use]
pub fn unavailable(site: &Site, label: &str, reason: &str) -> Option<String> {
    let punch_file = site.path("punch-list").filter(|p| is_plain_file(p))?;
    let text = crate::shift::punch_file::read(&punch_file).ok()?;
    if !punch::items(&text).iter().any(|i| i.label == label) {
        return None;
    }
    let reason = one_line(reason);
    let line = punch::item_evidence(&text, label);
    let mode = effective(site, &line, "unavailable");
    if mode == "hold" || mode == "note" {
        record_unavailable(site, label, &ev::unavailable_text(&line, &reason))?;
    }
    match mode.as_str() {
        "hold" => {
            crate::shift::punch_file::change(
                &punch_file,
                &text,
                &punch::set_box(&text, label, '-'),
            )
            .ok()?;
            log_tradeoff(site, label, &reason)?;
        }
        "park" => {
            if !park(
                site,
                &format!("Evidence for {label} could not be produced"),
                "leave the item open and keep working",
                &reason,
            ) {
                return None;
            }
        }
        _ => {
            crate::shift::punch_file::change(
                &punch_file,
                &text,
                &punch::set_box(&text, label, 'x'),
            )
            .ok()?;
        }
    }
    Some(mode)
}

/// A reason on one line with single spaces, `not produced` when it is blank.
fn one_line(reason: &str) -> String {
    let reason = nightshift_domain::line_ends::one_line(reason);
    if reason.is_empty() {
        "not produced".to_owned()
    } else {
        reason
    }
}

/// The `evidence-unavailable` block written into the item's receipt, which is made when absent.
/// `None` when the receipt is a link or a write failed.
fn record_unavailable(site: &Site, label: &str, block: &str) -> Option<()> {
    let receipt = crate::receipt::receipts::path(site, label, None);
    if receipt.is_link() {
        return None;
    }
    if !receipt.holds_file() {
        fs::create_dir_all(receipt.parent()?).ok()?;
        fs::write(&receipt, format!("# {label}\n")).ok()?;
    }
    write_block(&receipt, "evidence-unavailable", block).ok()
}

/// A snag for the held item, settled as an accepted trade-off.
fn log_tradeoff(site: &Site, label: &str, reason: &str) -> Option<()> {
    let mut snag = Snag::found(label, reason);
    let today = crate::system::clock::today();
    snag.created.clone_from(&today);
    snag.item = crate::record::decisions::item_words(label);
    snag.settle("accepted-tradeoff", &today);
    crate::record::snags::add(site, site.at_work().as_ref(), snag)
        .inspect_err(|why| eprintln!("ns: the trade-off was not recorded as a snag: {why}"))
        .ok()
        .map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_saved_with_a_byte_order_mark_counts_as_json() {
        let scratch =
            crate::project::scratch::Scratch::new(&std::env::temp_dir()).expect("a folder");
        let put = |name: &str, bytes: &[u8]| {
            fs::write(scratch.path().join(name), bytes).expect("the evidence is written");
        };
        put("marked.json", b"\xef\xbb\xbf{\"passed\": 12}\r\n");
        put("broken.json", b"\xef\xbb\xbf{\"passed\": ");
        assert_eq!(file_problem(scratch.path(), "marked.json"), None);
        assert_eq!(
            file_problem(scratch.path(), "broken.json").as_deref(),
            Some("type broken.json")
        );
    }
}
