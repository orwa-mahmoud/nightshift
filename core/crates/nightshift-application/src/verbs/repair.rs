//! `ns repair`: the scoped repairs Doctor points at, for the terminal, the model and the app's
//! Health page alike. Each one completes or restores from what is intact and never invents what
//! is missing: an interrupted archive is finished as the archive it was, an unreadable record is
//! put back only from a surviving copy that leaves no doubt, and a host's hooks are installed
//! with the host's own commands. Exit 0 done or nothing to do, 1 usage, 2 refused, 3 the owner
//! must choose.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use nightshift_infra::archive_journal::{self, Journal};
use nightshift_infra::site::Site;
use nightshift_infra::state_dir::{is_plain_file, is_plain_folder};
use nightshift_infra::workspace::workspace_root;
use nightshift_infra::{clock, lease, write};

const USAGE: &str = include_str!("../../usage/repair.txt");
const PREFIX: &str = "repair";

enum Stop {
    Usage(String),
    Refuse(String, String),
    /// The owner has to choose; what to choose between was printed.
    Choose,
}

fn refuse(what: impl Into<String>, repair: impl Into<String>) -> Stop {
    Stop::Refuse(what.into(), repair.into())
}

#[derive(Default)]
struct Args {
    action: String,
    project: Option<PathBuf>,
    run: String,
    file: String,
    host: String,
    check: bool,
}

fn parse(args: &[String]) -> Result<Args, Stop> {
    let mut a = Args::default();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "-h" | "--help" => {
                print!("{USAGE}");
                return Err(Stop::Usage(String::new()));
            }
            "--check" => a.check = true,
            word if !word.starts_with("--") => {
                if !a.action.is_empty() {
                    return Err(Stop::Usage(format!("unknown argument: {word}")));
                }
                word.clone_into(&mut a.action);
            }
            _ => {
                let value = args
                    .get(i + 1)
                    .cloned()
                    .ok_or_else(|| Stop::Usage(format!("{arg} needs a value")))?;
                match arg {
                    "--project" => a.project = Some(value.into()),
                    "--shift" => a.run = value,
                    "--file" => a.file = value,
                    "--host" => a.host = value,
                    other => return Err(Stop::Usage(format!("unknown argument: {other}"))),
                }
                i += 1;
            }
        }
        i += 1;
    }
    Ok(a)
}

fn workspace(a: &Args) -> Result<PathBuf, Stop> {
    let project = a.project.clone().unwrap_or_else(super::host_project);
    workspace_root(&project).map_err(|_| {
        refuse(
            format!("workspace no workspace at {}", project.display()),
            "run Setup in the project first",
        )
    })
}

/// Every plain file under `dir`, relative to it, in name order. Links are not followed.
fn files_under(dir: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, base: &Path, out: &mut Vec<PathBuf>) {
        let mut entries: Vec<PathBuf> = fs::read_dir(dir)
            .map_or_default(|e| e.filter_map(Result::ok).map(|e| e.path()).collect());
        entries.sort();
        for path in entries {
            if is_plain_folder(&path) {
                walk(&path, base, out);
            } else if is_plain_file(&path) {
                if let Ok(rel) = path.strip_prefix(base) {
                    out.push(rel.to_path_buf());
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out
}

/// How the two sides of an interrupted archive stand.
#[derive(Default)]
struct Reconciled {
    /// Records in the archive folder.
    filed: usize,
    /// Records still live in the shift's folder.
    live: usize,
    /// Records on both sides that read the same.
    same: usize,
    /// Records on both sides that differ, relative to the shift's folder.
    differ: Vec<String>,
}

fn reconcile(dest: &Path, run_dir: &Path) -> Reconciled {
    // What only the runtime keeps, a hidden marker, is never filed.
    let hidden = |rel: &Path| {
        rel.components()
            .any(|c| c.as_os_str().to_string_lossy().starts_with('.'))
    };
    let mut r = Reconciled {
        filed: files_under(dest).iter().filter(|rel| !hidden(rel)).count(),
        ..Reconciled::default()
    };
    for rel in files_under(run_dir) {
        if hidden(&rel) {
            continue;
        }
        r.live += 1;
        let filed = dest.join(&rel);
        if !is_plain_file(&filed) {
            continue;
        }
        if fs::read(&filed).ok() == fs::read(run_dir.join(&rel)).ok() {
            r.same += 1;
        } else {
            r.differ.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
    r
}

/// Why an interrupted archive of the journal's shift cannot be touched now: a live writer.
fn live_writer(site: &Site) -> Option<String> {
    if site.path("armed").is_some_and(|p| p.exists()) {
        return Some("its shift is armed".to_owned());
    }
    if site.path("stop").is_some_and(|p| p.exists()) {
        return Some("a stop-work order stands on it".to_owned());
    }
    lease::load(site)
        .filter(nightshift_infra::fence::lease_pid_live)
        .map(|l| format!("process {} still holds its lease", l.pid))
}

/// Run the same archive again, with what it was first asked: it files what is left, and keeps
/// both sides of a record that differs. The last thing it said, when it did not finish.
fn rerun(ws: &Path, site: &Site, j: &Journal) -> Result<(), String> {
    let exe = std::env::current_exe().unwrap_or_default();
    let mut cmd = Command::new(exe);
    cmd.args(["archive-receipts", "--project"]).arg(ws);
    if !j.date.is_empty() {
        cmd.args(["--date", &j.date]);
    }
    for name in &j.retire {
        cmd.args(["--retire", name]);
    }
    if j.carry {
        cmd.arg("--carry-forward");
    }
    if j.run.is_empty() {
        cmd.env_remove("NIGHTSHIFT_SHIFT");
    } else {
        cmd.env("NIGHTSHIFT_SHIFT", &j.run);
    }
    let done = cmd
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("it could not start: {e}"))?;
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&done.stdout),
        String::from_utf8_lossy(&done.stderr)
    );
    if done.status.success() && archive_journal::of(site, &j.run).is_none() {
        Ok(())
    } else {
        Err(said
            .trim()
            .lines()
            .last()
            .unwrap_or("it stopped with no message")
            .to_owned())
    }
}

fn resume_one(ws: &Path, site: &Site, j: &Journal, check: bool) -> Result<String, Stop> {
    let named = if j.run.is_empty() {
        "the shift"
    } else {
        j.run.as_str()
    };
    let state = site.state().root().to_path_buf();
    let dest = state.join(&j.dest);
    let run_dir = if j.run.is_empty() {
        state.clone()
    } else {
        nightshift_domain::layout::shift_dir(site.state(), &j.run).map_or_else(
            || {
                state
                    .join(nightshift_domain::layout::SHIFTS_FOLDER)
                    .join(&j.run)
            },
            |rel| state.join(rel),
        )
    };
    let own = if j.run.is_empty() {
        site.for_shift("")
    } else {
        site.for_shift(&j.run)
    };
    if !j.run.is_empty() && !run_dir.is_dir() {
        return already_filed(site, j, (named, &dest), check);
    }
    if let Some(why) = live_writer(&own) {
        return Err(refuse(
            format!("archive of {named} is not resumed: {why}"),
            "let the shift end, or stop it with ns stop-shift, then run ns repair archive again",
        ));
    }
    // A shift's records are filed directly in its archive folder, at the paths they have inside
    // the shift's folder.
    let filed = run_dir.strip_prefix(&state).map_or_else(
        |_| dest.clone(),
        |rel| {
            let probe = format!("{}/.", rel.to_string_lossy().replace('\\', "/"));
            let inside = nightshift_domain::layout::filed_rel(&probe);
            dest.join(inside.strip_suffix('.').unwrap_or(inside))
        },
    );
    let before = reconcile(&filed, &run_dir);
    let mut out = format!(
        "ok archive of {named} to {} was cut short: {} records are filed, {} are still live, {} of those are already filed and read the same\n",
        j.dest, before.filed, before.live, before.same
    );
    for rel in &before.differ {
        put!(
            out,
            "ok archive {rel} differs between the two sides; both are kept\n"
        );
    }
    if check {
        return Ok(out);
    }
    if let Err(said) = rerun(ws, site, j) {
        print!("{out}");
        return Err(refuse(
            format!("archive of {named} did not finish: {said}"),
            "fix what it names, then run ns repair archive again; what was filed stays filed and what is live stays live",
        ));
    }
    let after = files_under(&dest).len();
    put!(
        out,
        "ok archive of {named} is complete: {} records were filed now, {after} are in {}\n",
        after.saturating_sub(before.filed),
        j.dest
    );
    Ok(out)
}

/// The archive of a shift whose folder is gone: every record left before the note was cleared, so
/// only the note is left, and it is cleared unless this is a check. A shift whose archive folder
/// is gone as well is refused.
fn already_filed(
    site: &Site,
    j: &Journal,
    (named, dest): (&str, &Path),
    check: bool,
) -> Result<String, Stop> {
    if !is_plain_folder(dest) {
        return Err(refuse(
            format!(
                "archive of {named} names {} and neither it nor the shift's folder is there",
                j.dest
            ),
            "look for the shift's records by hand; nothing was changed",
        ));
    }
    if check {
        return Ok(format!(
            "ok archive of {named} had finished; {} records are in {}; only its note is left\n",
            files_under(dest).len(),
            j.dest
        ));
    }
    archive_journal::close(site, &j.run);
    Ok(format!(
        "ok archive of {named} had finished; {} records are in {}; its note is cleared\n",
        files_under(dest).len(),
        j.dest
    ))
}

fn archive(a: &Args) -> Result<String, Stop> {
    let ws = workspace(a)?;
    let site =
        Site::open(&ws, None).map_err(|e| refuse(format!("workspace {e}"), "run ns doctor"))?;
    let journals: Vec<Journal> = archive_journal::all(&site)
        .into_iter()
        .filter(|j| a.run.is_empty() || j.run == a.run)
        .collect();
    if journals.is_empty() {
        return Ok(if a.run.is_empty() {
            "ok archive nothing was interrupted; nothing changed\n".to_owned()
        } else {
            format!(
                "ok archive nothing was interrupted for {}; nothing changed\n",
                a.run
            )
        });
    }
    let mut out = String::new();
    for j in &journals {
        out.push_str(&resume_one(&ws, &site, j, a.check)?);
    }
    Ok(out)
}

/// `path` inside the workspace's state folder, with no link on the way.
fn record_path(ws: &Path, state: &Path, given: &str) -> Result<PathBuf, Stop> {
    let asked = Path::new(given);
    let full = if asked.is_absolute() {
        asked.to_path_buf()
    } else {
        ws.join(asked)
    };
    let inside = full.strip_prefix(state).map_err(|_| {
        refuse(
            format!("record {given} is not one of the project's Nightshift records"),
            format!("name a file under {}", state.display()),
        )
    })?;
    if inside
        .components()
        .any(|c| !matches!(c, std::path::Component::Normal(_)))
    {
        return Err(refuse(
            format!("record {given} is not a plain path"),
            "name the file by its path",
        ));
    }
    let mut at = state.to_path_buf();
    for part in inside.components() {
        at.push(part);
        if fs::symlink_metadata(&at).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(refuse(
                format!("record {} is a link", at.display()),
                "repair the file it points at by hand",
            ));
        }
    }
    Ok(full)
}

fn git(ws: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let out = Command::new("git")
        .arg("-C")
        .arg(ws)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status.success().then_some(out.stdout)
}

/// The versions of a record that survive in Git and read as text: the one of the last commit
/// that touched it, then the staged one, each with where it came from. Versions that agree are
/// one, named for the commit.
fn surviving(ws: &Path, file: &Path) -> Vec<(String, String)> {
    let Some(rel) = file
        .strip_prefix(ws)
        .ok()
        .map(|r| r.to_string_lossy().replace('\\', "/"))
    else {
        return Vec::new();
    };
    let mut found: Vec<(String, String)> = Vec::new();
    let mut take = |source: String, bytes: Option<Vec<u8>>| {
        let Some(text) = bytes
            .and_then(|b| String::from_utf8(b).ok())
            .filter(|t| !t.trim().is_empty())
        else {
            return;
        };
        if !found.iter().any(|(_, known)| *known == text) {
            found.push((source, text));
        }
    };
    let commit = git(ws, &["log", "-n", "1", "--format=%H", "--", &rel])
        .and_then(|b| String::from_utf8(b).ok())
        .map(|h| h.trim().to_owned())
        .filter(|h| !h.is_empty());
    if let Some(commit) = commit {
        let short: String = commit.chars().take(8).collect();
        take(
            format!("commit {short}"),
            git(ws, &["show", &format!("{commit}:{rel}")]),
        );
    }
    take(
        "what Git has staged".to_owned(),
        git(ws, &["show", &format!(":{rel}")]),
    );
    found
}

fn record(a: &Args) -> Result<String, Stop> {
    if a.file.is_empty() {
        return Err(Stop::Usage("record needs --file".into()));
    }
    let ws = workspace(a)?;
    let site =
        Site::open(&ws, None).map_err(|e| refuse(format!("workspace {e}"), "run ns doctor"))?;
    let file = record_path(&ws, site.state().root(), &a.file)?;
    let bytes = if is_plain_file(&file) {
        fs::read(&file).ok()
    } else {
        None
    };
    let reads = bytes
        .as_ref()
        .is_some_and(|b| std::str::from_utf8(b).is_ok_and(|t| !t.trim().is_empty()));
    if reads {
        return Ok(format!(
            "ok record {} reads as text; nothing to repair\n",
            a.file
        ));
    }
    let mut out = String::new();
    // What is there is kept first, byte for byte, before anything else is written.
    if let Some(bytes) = bytes.as_ref().filter(|b| !b.is_empty()) {
        let kept = PathBuf::from(format!("{}.damaged-{}", file.display(), clock::epoch_now()));
        if fs::symlink_metadata(&kept).is_ok() {
            return Err(refuse(
                format!("record {} is already there", kept.display()),
                "run this again in a moment",
            ));
        }
        write::replace_bytes(&kept, bytes).map_err(|e| {
            refuse(
                format!(
                    "record the damaged bytes could not be kept at {}: {e}",
                    kept.display()
                ),
                "free space or fix the folder's permissions; nothing was changed",
            )
        })?;
        put!(
            out,
            "ok record the bytes that were there are kept at {}\n",
            kept.display()
        );
    } else {
        put!(out, "ok record {} is not there, or holds nothing\n", a.file);
    }
    put_back(a, &file, &surviving(&ws, &file), out)
}

/// Put a record back from the copies that survive: the one there is, or none when there is
/// none or they disagree. `out` is what was said so far.
fn put_back(
    a: &Args,
    file: &Path,
    copies: &[(String, String)],
    mut out: String,
) -> Result<String, Stop> {
    match copies {
        [] => {
            print!("{out}");
            Err(refuse(
                format!("record {} has no surviving copy in Git", a.file),
                "restore it from a backup, or write it again from what you know; nothing was put back, and nothing is assumed about what it held",
            ))
        }
        [(source, text)] => {
            if let Some(dir) = file.parent() {
                fs::create_dir_all(dir).map_err(|e| {
                    refuse(
                        format!("record the folder {} was not made: {e}", dir.display()),
                        "fix the folder's permissions",
                    )
                })?;
            }
            write::replace(file, text).map_err(|e| {
                refuse(
                    format!("record {} was not written: {e}", a.file),
                    "fix the folder's permissions and run this again; the kept bytes are untouched",
                )
            })?;
            let back = fs::read_to_string(file).is_ok_and(|now| now == *text);
            if !back {
                return Err(refuse(
                    format!("record {} does not read back as written", a.file),
                    "check the disk, then run this again",
                ));
            }
            put!(out, "ok record {} is put back from {source} and reads back; anything written after that is only in the kept bytes: compare the two\n",
                a.file
            );
            Ok(out)
        }
        several => {
            for (n, (source, text)) in several.iter().enumerate() {
                let candidate = PathBuf::from(format!("{}.candidate-{}", file.display(), n + 1));
                write::replace(&candidate, text).map_err(|e| {
                    refuse(
                        format!("record {} was not written: {e}", candidate.display()),
                        "fix the folder's permissions",
                    )
                })?;
                put!(
                    out,
                    "ok record {} is the version from {source}\n",
                    candidate.display()
                );
            }
            put!(out, "ok record the surviving versions of {} disagree, so none was put back: read them, keep the right one as {}, and delete the others\n",
                a.file, a.file
            );
            print!("{out}");
            Err(Stop::Choose)
        }
    }
}

fn hooks(a: &Args) -> Result<String, Stop> {
    if a.host.is_empty() {
        return Err(Stop::Usage("hooks needs --host".into()));
    }
    match crate::app::agents::install_plugin(&a.host) {
        Ok(agent) => {
            let hooks = agent["plugin"]["hooks"]
                .as_str()
                .unwrap_or("unknown")
                .to_owned();
            let hint = agent["plugin"]["hooksHint"]
                .as_str()
                .unwrap_or("")
                .to_owned();
            let mut out = format!(
                "ok hooks the plugin is installed for {}; its hooks read {hooks}\n",
                a.host
            );
            if hooks != "on" && !hint.is_empty() {
                put!(out, "ok hooks {hint}\n");
            }
            Ok(out)
        }
        Err(
            crate::app::agents::AgentError::Invalid(_, why)
            | crate::app::agents::AgentError::Failed(why),
        ) => Err(refuse(
            format!("hooks {why}"),
            "install the plugin from the host's own guide, then run ns doctor",
        )),
    }
}

/// `ns repair archive|record|hooks ...`.
pub fn run(args: &[String]) -> u8 {
    let done = parse(args).and_then(|a| match a.action.as_str() {
        "archive" => archive(&a),
        "record" => record(&a),
        "hooks" => hooks(&a),
        "" => Err(Stop::Usage(
            "an action is required: archive, record or hooks".into(),
        )),
        other => Err(Stop::Usage(format!("unknown action: {other}"))),
    });
    match done {
        Ok(text) => {
            print!("{text}");
            0
        }
        Err(Stop::Usage(message)) => {
            if !message.is_empty() {
                eprintln!("{PREFIX}: {message}");
            }
            1
        }
        Err(Stop::Refuse(what, repair)) => {
            println!("refuse {what}\nrepair {repair}");
            2
        }
        Err(Stop::Choose) => 3,
    }
}
