//! `ns retain-history`: preview, or with `--apply` perform, history retention. The preview lists
//! storage by category, each candidate the owner's policies expire with its rule, reason, size,
//! dependencies, Git tracking and recoverability, and each item kept anyway with why. `--apply`
//! removes only the candidates named with `--approve`, each checked again under the site lock,
//! and only while no shift is armed; `--export` writes them to a verified archive first, and
//! `--restore` puts one back. Exit 0 previewed, applied, exported or restored; 1 usage; 2 armed or
//! refused; 3 a removal failed or an export or restore did not verify.

use std::path::{Path, PathBuf};

use crate::checkout::project_disk;
use crate::filing::retention::{
    self, Applied, Basis, Exported, Judged, Left, Missing, Preview, Restored, Standing,
};
use crate::project::site::Site;
use crate::project::state_dir::kind;
use crate::project::workspace::{no_records, workspace_root};
use crate::record::said::said;
use crate::record::said::Said;
use crate::system::lock::{PidLock, SHORT_WAIT};
use nightshift_domain::bytes::size;
use nightshift_domain::retention::Category;
use nightshift_domain::state_kind::{refuse_message, StateKind};
use serde_json::{json, Value};

const USAGE: &str = include_str!("../../usage/retain-history.txt");
/// The field of a `--json` answer that says in English why nothing was done; `words` holds what a
/// page words it from.
pub(crate) const REFUSED: &str = "refused";

fn fail(message: &str, code: u8) -> u8 {
    eprintln!("retain-history: {message}");
    code
}

/// Says why nothing, or not all, of what was asked was done: on stderr, and as the JSON answer when
/// one is wanted.
fn refuse(as_json: bool, why: &Said, code: u8) -> u8 {
    if as_json {
        println!(
            "{}",
            json!({ REFUSED: why.text, "words": why.words.json() })
        );
    }
    fail(&why.text, code)
}

/// What `ns retain-history` was asked.
#[derive(Default)]
struct Asked {
    project: PathBuf,
    json: bool,
    basis: Basis,
    /// One filed shift's archive folder; every other shift is left out.
    shift: Option<String>,
    /// Each link to a record that is gone is wanted, not only how many there are.
    links: bool,
    apply: bool,
    approved: Vec<(String, String)>,
    export: Option<PathBuf>,
    restore: Option<PathBuf>,
    /// How many of `--condensed`, `--raw` and `--logs` were named.
    bases: u8,
}

/// The flags that take a value.
const VALUED: [&str; 5] = ["--project", "--approve", "--export", "--restore", "--shift"];

impl Asked {
    /// Takes `v`, the value given to `flag`, one of [`VALUED`].
    fn value(&mut self, flag: &str, v: &str) -> Result<(), u8> {
        match flag {
            "--project" => self.project = v.into(),
            "--export" => self.export = Some(v.into()),
            "--restore" => self.restore = Some(v.into()),
            "--shift" => {
                if v.is_empty() || v.contains(['/', '\\']) {
                    return Err(fail(
                        "--shift takes one filed shift's archive folder name, not a path",
                        1,
                    ));
                }
                self.shift = Some(v.to_owned());
            }
            _ => {
                let Some((fingerprint, path)) = v.split_once(':') else {
                    return Err(fail(
                        &format!(
                            "--approve takes FINGERPRINT:PATH as the preview prints it, not {v}"
                        ),
                        1,
                    ));
                };
                self.approved
                    .push((path.to_owned(), fingerprint.to_owned()));
            }
        }
        Ok(())
    }

    /// Takes `flag`, which stands alone.
    fn switch(&mut self, flag: &str) -> Result<(), u8> {
        match flag {
            "--apply" => self.apply = true,
            "--json" => self.json = true,
            "--condensed" => self.base(Basis::Condensed),
            "--raw" => self.base(Basis::Raw),
            "--logs" => self.base(Basis::Logs),
            "--links" => self.links = true,
            "-h" | "--help" => {
                print!("{USAGE}");
                return Err(1);
            }
            other => return Err(fail(&format!("unknown argument: {other}"), 1)),
        }
        Ok(())
    }

    fn base(&mut self, basis: Basis) {
        self.basis = basis;
        self.bases += 1;
    }

    /// Whether what was asked goes together.
    fn checked(self) -> Result<Self, u8> {
        if self.apply && self.approved.is_empty() {
            return Err(fail(
                "--apply removes only what you approved: name each candidate with --approve as the preview prints it",
                1,
            ));
        }
        if self.restore.is_some() && (self.apply || self.export.is_some()) {
            return Err(fail("--restore stands alone", 1));
        }
        if self.bases > 1 {
            return Err(fail("use only one of --condensed, --raw and --logs", 1));
        }
        Ok(self)
    }
}

fn parse(args: &[String]) -> Result<Asked, u8> {
    let mut asked = Asked {
        project: super::default_project(),
        ..Asked::default()
    };
    let mut args = args.iter();
    while let Some(flag) = args.next() {
        if VALUED.contains(&flag.as_str()) {
            let Some(v) = args.next() else {
                return Err(fail(&format!("{flag} needs a value"), 1));
            };
            asked.value(flag, v)?;
        } else {
            asked.switch(flag)?;
        }
    }
    asked.checked()
}

fn open_site(project: &Path) -> Result<Site, u8> {
    let Ok(host) = crate::system::fs::resolved(project) else {
        return Err(fail(&format!("cannot cd to {}", project.display()), 1));
    };
    let workspace = workspace_root(&host).map_err(|e| fail(&e.to_string(), 2))?;
    match kind(&workspace) {
        k @ (StateKind::Malformed | StateKind::Future) => return Err(fail(&refuse_message(k), 2)),
        StateKind::Absent => return Err(fail(&no_records(&workspace), 2)),
        _ => {}
    }
    Site::open(&workspace, None)
        .map(|site| site.of_project())
        .map_err(|e| fail(&format!("the layout table cannot be read: {e}"), 2))
}

/// `ns retain-history [--project DIR] [--json] [--condensed | --raw | --logs] [--shift FOLDER] [--links]
/// [--apply --approve FINGERPRINT:PATH ...] [--export DIR] [--restore ARCHIVE]`.
pub fn run(args: &[String]) -> u8 {
    let asked = match parse(args) {
        Ok(a) => a,
        Err(code) => return code,
    };
    let site = match open_site(&asked.project) {
        Ok(s) => s,
        Err(code) => return code,
    };
    if asked.restore.is_none() && !asked.apply && asked.export.is_none() {
        let preview = retention::preview_in(&site, asked.basis, asked.shift.as_deref());
        if asked.json {
            println!("{}", preview_json(&site, &preview, asked.basis));
        } else {
            print_preview(&site, &preview, &asked);
        }
        return 0;
    }
    let Some(lock) = site.path("lock") else {
        return fail("this workspace keeps no site lock", 2);
    };
    let Some(held) = PidLock::acquire(&lock, SHORT_WAIT) else {
        let why = said!(
            "historyBusy",
            "another writer holds the site lock; nothing was changed"
        );
        return refuse(asked.json, &why, 2);
    };
    if let Some(archive) = &asked.restore {
        return restore(&site, &held, archive, asked.json);
    }
    if asked.apply {
        return apply(&site, &held, &asked);
    }
    export_only(&site, &held, &asked)
}

fn abs(site: &Site, rel: &str) -> String {
    site.state().root().join(rel).display().to_string()
}

/// The candidates in the order they are offered: by path, and raw data the biggest first.
fn offered(p: &Preview, basis: Basis) -> Vec<&Judged> {
    let mut all: Vec<&Judged> = p.candidates().collect();
    if basis == Basis::Raw || basis == Basis::Logs {
        all.sort_by_key(|j| std::cmp::Reverse(j.unit.bytes));
    }
    all
}

fn category_of(j: &Judged) -> &'static str {
    j.unit.category.word()
}

/// Several sentences as one line of English.
fn line_of(said: &[Said]) -> String {
    let all: Vec<&str> = said.iter().map(|one| one.text.as_str()).collect();
    all.join("; ")
}

/// What a page words each of several sentences from.
fn words_of(said: &[Said]) -> Vec<Value> {
    said.iter().map(|one| one.words.json()).collect()
}

fn candidate_json(site: &Site, p: &Preview, j: &Judged) -> Value {
    let (rules, reasons): (&[String], &[Said]) = match &j.standing {
        Standing::Candidate { rules, reasons } => (rules, reasons),
        _ => (&[], &[]),
    };
    let repos = p.tracked_in(&j.unit);
    let collaborators = p.collaborators(&j.unit);
    let held = p.export_of(&j.unit);
    json!({
        "path": abs(site, &j.unit.rel),
        "folder": p.folder_of(&j.unit),
        "category": category_of(j),
        "rule": rules.join(", "),
        "reason": line_of(reasons),
        "reasonWords": words_of(reasons),
        "bytes": j.unit.bytes,
        "freed": crate::system::disk_use::freed_by(&j.unit.path).json(),
        "files": j.unit.files.len(),
        "contents": j.unit.files.iter().map(|(rel, _, _)| abs(site, rel)).collect::<Vec<_>>(),
        "ageDays": j.unit.age.map(|a| a.0),
        "ageFrom": j.unit.age.map(|a| a.1.word()),
        "fingerprint": j.unit.fingerprint,
        "dependencies": j.dependencies.iter().map(|d| abs(site, d)).collect::<Vec<_>>(),
        "tracked": !repos.is_empty(),
        "trackedIn": repos.iter().map(|r| r.name.text.as_str()).collect::<Vec<_>>(),
        "collaborators": line_of(&collaborators),
        "collaboratorWords": words_of(&collaborators),
        "recoverable": p.recoverable(&j.unit),
        "exported": held.is_some(),
        "exportedTo": held.map(|h| h.archive.clone()),
    })
}

fn preview_json(site: &Site, p: &Preview, basis: Basis) -> Value {
    let s = &p.settings;
    let policies: Vec<Value> = s
        .policies
        .iter()
        .map(|policy| {
            json!({
                "name": policy.name,
                "category": policy.category.word(),
                "scope": policy.scope.clone().unwrap_or_else(|| "*".to_owned()),
                "maxAgeDays": policy.max_age_days,
                "maxBytes": policy.max_bytes,
                "maxCount": policy.max_count,
            })
        })
        .collect();
    let storage: Vec<Value> = Category::ALL
        .iter()
        .map(|c| {
            let of: Vec<&Judged> = p.judged.iter().filter(|j| j.unit.category == *c).collect();
            json!({
                "category": c.word(),
                "items": of.len(),
                "files": of.iter().map(|j| j.unit.files.len()).sum::<usize>(),
                "bytes": of.iter().map(|j| j.unit.bytes).sum::<u64>(),
            })
        })
        .collect();
    let mut protected = Vec::new();
    let mut excluded = Vec::new();
    for j in &p.judged {
        if let Standing::Protected { why, detail, .. } = &j.standing {
            protected.push(json!({
                "path": abs(site, &j.unit.rel), "folder": p.folder_of(&j.unit), "category": category_of(j), "why": why.word(),
                "detail": detail.text, "words": detail.words.json(),
            }));
        }
    }
    for (j, pattern) in p.excluded() {
        excluded.push(json!({ "path": abs(site, &j.unit.rel), "category": category_of(j), "pattern": pattern }));
    }
    json!({
        "armed": p.armed,
        "settings": {
            "runtimeLogDays": s.runtime_log_days,
            "archiveDays": s.archive_days,
            "policies": policies,
            "exclude": s.exclude,
            "pin": s.pin,
        },
        "problems": s.problems.iter().map(|problem| problem.text.as_str()).collect::<Vec<_>>(),
        "problemWords": words_of(&s.problems),
        "storage": storage,
        "room": p.room(site).iter().map(|(what, files, bytes)| json!({ "what": what, "files": files, "bytes": bytes })).collect::<Vec<_>>(),
        "candidates": offered(p, basis).into_iter().map(|j| candidate_json(site, p, j)).collect::<Vec<_>>(),
        "protected": protected,
        "excluded": excluded,
        "skipped": left_json(site, &p.skipped),
        "missing": p.missing.iter().map(|m| json!({ "from": abs(site, &m.from), "to": abs(site, &m.to), "expiredOn": m.expired_on })).collect::<Vec<_>>(),
    })
}

/// Each path left, why in English, and what a page words that from.
fn left_json(site: &Site, left: &[Left]) -> Vec<Value> {
    left.iter()
        .map(|(rel, why)| json!({ "path": abs(site, rel), "reason": why.text, "words": why.words.json() }))
        .collect()
}

/// The limits the preview was judged by, and what is wrong with them.
fn print_settings(site: &Site, p: &Preview) {
    let s = &p.settings;
    println!("Nightshift retention preview");
    println!("Workspace:      {}", site.workspace().display());
    println!("runtimeLogDays: {}", s.runtime_log_days);
    println!("archiveDays:    {}", s.archive_days);
    for policy in s.policies.iter().filter(|p| p.name.contains('[')) {
        println!(
            "{}:    {} scope={} maxAgeDays={} maxBytes={} maxCount={}",
            policy.name,
            policy.category.word(),
            policy.scope.as_deref().unwrap_or("*"),
            policy.max_age_days,
            policy.max_bytes,
            policy.max_count
        );
    }
    for (label, list) in [("exclude", &s.exclude), ("pin", &s.pin)] {
        if !list.is_empty() {
            println!("{label}:{}{}", " ".repeat(15 - label.len()), list.join(" "));
        }
    }
    match &p.armed {
        Some(run) => {
            println!("Armed:          yes ({run}) — deletion is refused until no shift is armed");
        }
        None => println!("Armed:          no"),
    }
    println!("Precedence:     pins and protections, then exclusions, then the strictest policy; 0 or none keeps everything");
    for problem in &s.problems {
        println!("Problem:        {}", problem.text);
    }
}

/// Why nothing can go.
fn print_why_none(p: &Preview, basis: Basis) {
    match basis {
        Basis::Raw => {
            println!("No filed shift holds raw data that can go; the written records stay.");
        }
        Basis::Logs => println!(
            "No filed shift holds logs that can go; the written records and the evidence stay."
        ),
        Basis::Policies | Basis::Condensed => {
            let mut limits = p.settings.policies.iter();
            if limits.all(|p| p.max_age_days == 0 && p.max_bytes == 0 && p.max_count == 0) {
                println!(
                    "Every limit is 0 (keep forever). Nothing is eligible until the owner sets one."
                );
            }
        }
    }
}

fn print_preview(site: &Site, p: &Preview, asked: &Asked) {
    let basis = asked.basis;
    print_settings(site, p);
    if basis == Basis::Raw {
        println!("\nWhat takes room in the filed shifts, the biggest first");
        for (what, files, bytes) in p.room(site) {
            println!("  {:>10}  {files} file(s)  {what}", size(bytes));
        }
    }
    println!("\nStorage");
    for c in Category::ALL {
        let of: Vec<&Judged> = p.judged.iter().filter(|j| j.unit.category == c).collect();
        println!(
            "  {:<14} {} item(s), {} file(s), {} bytes",
            c.word(),
            of.len(),
            of.iter().map(|j| j.unit.files.len()).sum::<usize>(),
            of.iter().map(|j| j.unit.bytes).sum::<u64>()
        );
    }
    let candidates = offered(p, basis);
    println!();
    if candidates.is_empty() {
        println!("Eligible: none");
        print_why_none(p, basis);
    } else {
        println!("Eligible");
        for j in &candidates {
            print_candidate(p, j);
        }
    }
    print_kept(p);
    print_gone(&p.missing, asked.links);
    if !candidates.is_empty() {
        print_how_to_apply(asked, &candidates);
    }
}

/// The command that removes exactly the `candidates`, and how to keep a copy.
fn print_how_to_apply(asked: &Asked, candidates: &[&Judged]) {
    println!(
        "\nPreview only. After explicit confirmation, remove exactly the approved candidates with:"
    );
    let approvals: Vec<String> = candidates
        .iter()
        .map(|j| {
            let approved = format!("{}:{}", j.unit.fingerprint, j.unit.rel);
            format!("--approve {}", super::quoted(&approved))
        })
        .collect();
    let flag = match asked.basis {
        Basis::Policies => "",
        Basis::Condensed => "--condensed ",
        Basis::Raw => "--raw ",
        Basis::Logs => "--logs ",
    };
    let shift = asked
        .shift
        .as_ref()
        .map_or_default(|folder| format!("--shift {} ", super::quoted(folder)));
    println!(
        "  ns retain-history {flag}{shift}--apply {}",
        approvals.join(" ")
    );
    println!("Add --export DIR, a folder outside the workspace, to keep a copy: it is written and checked first, and nothing is removed unless the copy is whole.");
}

fn print_candidate(p: &Preview, j: &Judged) {
    let Standing::Candidate { rules, reasons } = &j.standing else {
        return;
    };
    let age = j.unit.age.map_or_else(
        || "age unknown".to_owned(),
        |(d, from)| format!("age={d}d {}", from.said()),
    );
    println!(
        "  {}  {}  {age}  rule={}  bytes={}",
        j.unit.rel,
        j.unit.category.word(),
        rules.join(","),
        j.unit.bytes
    );
    println!("    why:        {}", line_of(reasons));
    if !j.dependencies.is_empty() {
        println!("    linked from: {}", j.dependencies.join(" "));
    }
    println!("    git:        {}", line_of(&p.collaborators(&j.unit)));
    println!("    can come back: {}", p.recoverable(&j.unit));
}

fn print_kept(p: &Preview) {
    let protected: Vec<&Judged> = p
        .judged
        .iter()
        .filter(|j| matches!(j.standing, Standing::Protected { .. }))
        .collect();
    if !protected.is_empty() {
        println!("\nProtected");
        for j in protected {
            if let Standing::Protected { why, detail, rules } = &j.standing {
                println!(
                    "  {}  {}  {}: {} (would expire by {})",
                    j.unit.rel,
                    j.unit.category.word(),
                    why.word(),
                    detail.text,
                    rules.join(",")
                );
            }
        }
    }
    for (j, pattern) in p.excluded() {
        println!("Excluded  {}  by {pattern}", j.unit.rel);
    }
    for (rel, why) in &p.skipped {
        println!("Skipped   {rel}: {}", why.text);
    }
}

/// The links to records that are gone: how many there are, and each one when it is `asked` for.
fn print_gone(missing: &[Missing], asked: bool) {
    if missing.is_empty() {
        return;
    }
    let expired = missing.iter().filter(|m| m.expired_on.is_some()).count();
    println!(
        "\nLinks to records that are gone: {}, {expired} of them removed by retention.{}",
        missing.len(),
        if asked { "" } else { " --links lists them." }
    );
    for m in missing.iter().filter(|_| asked) {
        match &m.expired_on {
            Some(on) => println!(
                "Expired   {} links to {}, expired by retention {on}",
                m.from, m.to
            ),
            None => println!(
                "Missing   {} links to {}, which is gone and was never expired by retention",
                m.from, m.to
            ),
        }
    }
}

fn applied_json(site: &Site, done: &Applied) -> Value {
    json!({
        "removed": done.removed.iter().map(|(rel, freed, _, missing)| json!({ "path": abs(site, rel), "freed": freed.json(), "missing": missing })).collect::<Vec<_>>(),
        "skipped": left_json(site, &done.skipped),
        "failed": done.failed.iter().map(|(rel, why)| json!({ "path": abs(site, rel), "error": why.text, "words": why.words.json() })).collect::<Vec<_>>(),
        "export": done.exported.as_ref().map(|e| exported_json(site, e)),
    })
}

fn exported_json(site: &Site, e: &Exported) -> Value {
    json!({
        "archive": e.archive,
        "files": e.files,
        "verified": !e.archive.is_empty(),
        "items": e.items.iter().map(|r| abs(site, r)).collect::<Vec<_>>(),
        "skipped": left_json(site, &e.skipped),
    })
}

fn restored_json(site: &Site, r: &Restored) -> Value {
    json!({
        "archive": r.archive,
        "files": r.files,
        "verified": true,
        "restored": r.restored.iter().map(|rel| abs(site, rel)).collect::<Vec<_>>(),
        "skipped": left_json(site, &r.skipped),
    })
}

fn print_exported(e: &Exported) {
    for (rel, why) in &e.skipped {
        println!("not exported\t{rel}\t{}", why.text);
    }
    if e.archive.is_empty() {
        println!("exported nothing: no item could be exported");
    } else {
        println!(
            "exported\t{} item(s), {} file(s), verified against its manifest\t{}",
            e.items.len(),
            e.files,
            e.archive
        );
    }
}

/// Prints what an apply did, line by line, and how it went against the `approved` count.
fn print_applied(done: &Applied, approved: usize) {
    if let Some(e) = &done.exported {
        print_exported(e);
    }
    for (rel, freed, _, missing) in &done.removed {
        if *missing {
            println!(
                "missing\t{rel}\talready gone before the apply; recorded as missing, not expired"
            );
        } else {
            println!("expired\t{rel}\t{}", freed.most);
        }
    }
    for (rel, why) in &done.skipped {
        println!("skipped\t{rel}\t{}", why.text);
    }
    for (rel, why) in &done.failed {
        println!("failed\t{rel}\t{}", why.text);
    }
    println!(
        "removed {} of {approved} approved; skipped {}, failed {}; each is recorded in the retention log. {}",
        done.removed.iter().filter(|r| !r.3).count(),
        done.skipped.len(),
        done.failed.len(),
        done.exported.as_ref().filter(|e| !e.archive.is_empty()).map_or_else(
            || "No copy was made, so what no commit and no earlier copy holds is gone for good.".to_owned(),
            |e| format!("The checked copy is at {}; ns retain-history --restore brings it back.", e.archive)
        )
    );
}

/// Has the project's size measured again. What was asked is done either way, so a failure is only said.
fn measure_again(site: &Site) {
    if let Err(e) = project_disk::outdate(site) {
        eprintln!("retain-history: the project's size could not be marked out of date: {e}");
    }
}

fn apply(site: &Site, held: &PidLock, asked: &Asked) -> u8 {
    match retention::apply_in(
        site,
        held,
        &asked.approved,
        asked.basis,
        asked.export.as_deref(),
        asked.shift.as_deref(),
    ) {
        Ok(done) => {
            measure_again(site);
            if asked.json {
                println!("{}", applied_json(site, &done));
            } else {
                print_applied(&done, asked.approved.len());
            }
            u8::from(!done.failed.is_empty()) * 3
        }
        Err(why) => refuse(asked.json, &why, 2),
    }
}

fn export_only(site: &Site, held: &PidLock, asked: &Asked) -> u8 {
    let Some(dir) = &asked.export else {
        return fail("nothing to do", 1);
    };
    let preview = retention::preview_in(site, asked.basis, asked.shift.as_deref());
    let chosen: Vec<&crate::filing::retention::Unit> = preview
        .candidates()
        .filter(|j| {
            asked.approved.is_empty()
                || asked.approved.iter().any(|(path, fp)| {
                    retention::state_rel(site, path).as_deref() == Some(j.unit.rel.as_str())
                        && *fp == j.unit.fingerprint
                })
        })
        .map(|j| &j.unit)
        .collect();
    match retention::export(site, held, &chosen, dir) {
        Ok(e) => {
            if asked.json {
                println!("{}", exported_json(site, &e));
            } else {
                print_exported(&e);
            }
            0
        }
        Err(why) => refuse(asked.json, &why, 3),
    }
}

fn restore(site: &Site, held: &PidLock, archive: &Path, as_json: bool) -> u8 {
    match retention::restore(site, held, archive) {
        Ok(r) => {
            measure_again(site);
            if as_json {
                println!("{}", restored_json(site, &r));
            } else {
                for rel in &r.restored {
                    println!("restored\t{rel}");
                }
                for (rel, why) in &r.skipped {
                    println!("skipped\t{rel}\t{}", why.text);
                }
                println!(
                    "restored {} of {} file(s) from {}, each verified against its manifest",
                    r.restored.len(),
                    r.files,
                    r.archive
                );
            }
            0
        }
        Err(why) => refuse(as_json, &why, 3),
    }
}
