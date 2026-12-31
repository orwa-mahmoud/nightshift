//! The provisioning seatbelt. `ns provision` captures a write-surface baseline, prints what changed
//! since and restores it; `ns provision-recover` settles a transaction an install left on disk,
//! finishing its late stages or returning every path to its baseline and proving it.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use crate::checkout::provision::{self, malformed_reply, Settled, Surface};
use crate::checkout::work_target;
use crate::project::site::Site;
use crate::project::workspace::workspace_root;
use crate::system::write;
use nightshift_domain::layout::STATE_FOLDER;
use nightshift_domain::list_files::{CONTRACT_FILE, ONE_FILE_LIST};
use nightshift_domain::own_parts::GATES_FILE;

const PROVISION_USAGE: &str = include_str!("../../usage/provision.txt");
const RECOVER_USAGE: &str = include_str!("../../usage/provision-recover.txt");

/// The owner's state files, never a write surface.
const LOCKED: [&str; 10] = [
    CONTRACT_FILE,
    GATES_FILE,
    ONE_FILE_LIST,
    "parking-lot.md",
    "drafting-table.md",
    "work-orders.md",
    "capability-policy.json",
    "shift-policy.json",
    "shift-defaults.json",
    "rules.json",
];

fn print(s: &Settled) -> u8 {
    if s.code == 1 {
        eprint!("{}", s.line);
    } else {
        print!("{}", s.line);
    }
    s.code
}

// ---------------------------------------------------------------- provision-recover

/// Settle the site's transaction: `rollback` undoes it whatever stage it reached.
fn settle(site: &Site, rollback: bool, diagnose: bool) -> u8 {
    let Some(tx) = site.path("provision-transaction") else {
        println!("{{\"detail\":\"no transaction\",\"ok\":true,\"recovered\":false}}");
        return 0;
    };
    if diagnose {
        if let Some(line) = provision::diagnose(site) {
            println!("{line}");
        }
        return 0;
    }
    if tx.is_link() {
        return print(&malformed_reply("document"));
    }
    if !tx.holds_file() {
        println!("{{\"detail\":\"no transaction\",\"ok\":true,\"recovered\":false}}");
        return 0;
    }
    let target = work_target::work_target(site).unwrap_or_else(|_| site.workspace().to_path_buf());
    let text = fs::read_to_string(&tx).unwrap_or_default();
    match provision::read(&text, &target) {
        Err(field) => print(&malformed_reply(&field)),
        Ok(t) => {
            let store = site.path("provision-baseline").unwrap_or_default();
            let inventory = site.path("capabilities").unwrap_or_default();
            print(&t.settle(&tx, &store, &inventory, rollback))
        }
    }
}

fn recover_usage() -> u8 {
    eprint!("{}", super::help(RECOVER_USAGE));
    1
}

/// `ns provision-recover --project DIR [--rollback | --diagnose] [--budget-seconds N]`.
pub fn run_recover(args: &[String]) -> u8 {
    let mut project = super::default_project();
    let (mut rollback, mut diagnose) = (false, false);
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            a @ ("--project" | "--budget-seconds") => {
                let Some(v) = args.get(i + 1) else {
                    return recover_usage();
                };
                if a == "--project" {
                    project = v.into();
                } else if !v.is_empty() && !v.bytes().all(|b| b.is_ascii_digit()) {
                    return recover_usage();
                }
                i += 2;
            }
            "--rollback" => {
                (rollback, diagnose) = (true, false);
                i += 1;
            }
            "--diagnose" => {
                (rollback, diagnose) = (false, true);
                i += 1;
            }
            "-h" | "--help" => return recover_usage(),
            other => {
                eprintln!("provision-recover: unknown argument: {other}");
                return recover_usage();
            }
        }
    }
    let Ok(host) = crate::system::fs::resolved(&project) else {
        eprintln!("provision-recover: cannot cd to {}", project.display());
        return 1;
    };
    let workspace = match workspace_root(&host) {
        Ok(root) => root,
        Err(e) => {
            eprintln!("provision-recover: {e}");
            return 1;
        }
    };
    match Site::open(&workspace, super::named_shift()) {
        Ok(site) => settle(&site, rollback, diagnose),
        Err(e) => {
            eprintln!("provision-recover: the layout table cannot be read: {e}");
            1
        }
    }
}

// ---------------------------------------------------------------- provision

/// A surface path inside the work target: relative, no traversal, not the owner's state or a
/// repository's own folder, and no link along it that leaves the target. `None` refuses it.
fn contain(target: &Path, rel: &str) -> Option<String> {
    let rel = plain_surface(rel)?;
    let mut cur = target.to_path_buf();
    for part in rel.split('/').filter(|p| !p.is_empty() && *p != ".") {
        cur.push(part);
        if cur.is_link() && !link_inside(target, &cur)? {
            return None;
        }
    }
    Some(rel.to_owned())
}

/// A surface path as written: relative, no traversal, `./` dropped, and not the owner's state, a
/// locked path or a repository's own folder.
fn plain_surface(rel: &str) -> Option<&str> {
    if rel.is_empty() || nightshift_domain::path_text::is_absolute(rel) || rel.contains("..") {
        return None;
    }
    let rel = rel.strip_prefix("./").unwrap_or(rel);
    let rel = if rel == "." { "" } else { rel };
    if rel.is_empty() || LOCKED.contains(&rel) {
        return None;
    }
    let first = rel.split('/').next().unwrap_or_default();
    if first == STATE_FOLDER || first == ".git" {
        return None;
    }
    Some(rel)
}

/// Whether the link at `link` stays inside `target`: an absolute link by the folder it resolves
/// to, or by where it points when that is no folder; a relative link to a folder by where it
/// resolves. `None` when the link cannot be read.
fn link_inside(target: &Path, link: &Path) -> Option<bool> {
    let inside = |p: &Path| p == target || p.starts_with(target);
    let dest = fs::read_link(link).ok()?;
    if dest.is_absolute() {
        return Some(match crate::system::fs::resolved(link) {
            Ok(resolved) if resolved.holds_folder() => inside(&resolved),
            _ => inside(&dest),
        });
    }
    if !link.holds_folder() {
        return Some(true);
    }
    Some(inside(&crate::system::fs::resolved(link).ok()?))
}

fn refuse(reason: &str) -> u8 {
    let reason = reason.replace('\\', "\\\\").replace('"', "\\\"");
    println!("{{\"ok\":false,\"refused\":true,\"reason\":\"{reason}\"}}");
    2
}

fn die(message: &str) -> u8 {
    eprintln!("provision: {message}");
    1
}

/// What a path is when nothing is there.
const ABSENT: &str = "absent";

struct Seatbelt {
    target: PathBuf,
    ns: PathBuf,
    /// The records folder when it has another name than the default one, which no surface may open
    /// with.
    named_records: Option<PathBuf>,
    base: PathBuf,
    manifest: PathBuf,
    tx: PathBuf,
}

impl Seatbelt {
    /// Whether the surface `rel` is in the records folder of another name, or holds it. A target in
    /// that folder is a worktree kept there, and its files are no records.
    fn reaches_records(&self, rel: &str) -> bool {
        let target =
            crate::system::fs::resolved(&self.target).unwrap_or_else(|_| self.target.clone());
        let at = target.join(rel);
        self.named_records.as_ref().is_some_and(|records| {
            !target.starts_with(records) && (at.starts_with(records) || records.starts_with(&at))
        })
    }

    fn discard(&self) {
        for p in [&self.base, &self.manifest] {
            if let Err(e) = write::drop_path(p) {
                eprintln!("provision: {} was not removed: {e}", p.display());
            }
        }
    }

    fn baseline(&self, surfaces: &[String]) -> u8 {
        if surfaces.is_empty() {
            return die("baseline needs --surface PATH");
        }
        if fs::create_dir_all(&self.ns).is_err() {
            return die(&format!("cannot create {}", self.ns.display()));
        }
        // What an unsettled install changed can only be put back from the baseline there is.
        if let Some(file) = self.rows().iter().find(|file| self.changed(file)) {
            return refuse(&format!(
                "an earlier install changed {} and is not settled: run ns provision keep when it works, or ns provision rollback to undo it, then take this baseline",
                file.rel
            ));
        }
        if let Err(e) = write::drop_path(&self.base) {
            return die(&format!("cannot clear {}: {e}", self.base.display()));
        }
        if fs::create_dir_all(&self.base).is_err() {
            return die(&format!("cannot create {}", self.base.display()));
        }
        let mut manifest = String::new();
        for rel in surfaces {
            match self.baseline_entry(rel) {
                Ok(line) => manifest.push_str(&line),
                Err(code) => return code,
            }
        }
        if fs::write(&self.manifest, manifest).is_err() {
            return die(&format!("cannot write {}", self.manifest.display()));
        }
        let target = self
            .target
            .display()
            .to_string()
            .replace('\\', "\\\\")
            .replace('"', "\\\"");
        if fs::write(
            &self.tx,
            format!("{{\"schemaVersion\":1,\"stage\":\"baseline\",\"workTarget\":\"{target}\"}}\n"),
        )
        .is_err()
        {
            return die("cannot write transaction");
        }
        println!("{{\"ok\":true,\"refused\":false,\"rolledBack\":false,\"command\":\"baseline\"}}");
        0
    }

    /// The manifest line of one surface: its path, whether it existed and its digest, its bytes
    /// stored in the baseline. A surface that escapes the target, is a link or is no file is
    /// refused, and the baseline so far discarded.
    fn baseline_entry(&self, rel: &str) -> Result<String, u8> {
        let contained = contain(&self.target, rel).filter(|rel| !self.reaches_records(rel));
        let Some(contained) = contained else {
            return Err(self.abandon(|| refuse(&format!("surface-escape:{rel}"))));
        };
        let path = self.target.join(&contained);
        if path.is_link() {
            return Err(self.abandon(|| refuse(&format!("surface-symlink:{rel}"))));
        }
        let (existed, digest) = if path.holds_file() {
            let Ok(bytes) = fs::read(&path) else {
                return Err(self.abandon(|| die(&format!("cannot hash {contained}"))));
            };
            let digest = nightshift_domain::digest::sha256_hex(&bytes);
            // The copy keeps what the file may do, such as run. Files with the same bytes share one.
            let blob = self.base.join(&digest);
            if !blob.is_there() && fs::copy(&path, &blob).is_err() {
                return Err(self.abandon(|| die("cannot store baseline blob")));
            }
            (1, digest)
        } else if path.is_named() {
            return Err(self.abandon(|| refuse(&format!("surface-not-file:{rel}"))));
        } else {
            (0, "-".to_owned())
        };
        Ok(format!("{contained}\t{existed}\t{digest}\n"))
    }

    /// Discards the baseline taken so far, then answers how the command ends.
    fn abandon(&self, end: impl FnOnce() -> u8) -> u8 {
        self.discard();
        end()
    }

    fn rows(&self) -> Vec<Surface> {
        provision::surfaces(&self.manifest)
    }

    /// Whether the file is another than the baseline found.
    fn changed(&self, file: &Surface) -> bool {
        self.now(&file.rel) != file.digest.as_deref().unwrap_or(ABSENT)
    }

    fn now(&self, rel: &str) -> String {
        let path = self.target.join(rel);
        if path.is_link() {
            "symlink".to_owned()
        } else if path.holds_file() {
            fs::read(&path).map_or_else(
                |_| "unreadable".to_owned(),
                |b| nightshift_domain::digest::sha256_hex(&b),
            )
        } else if path.is_named() {
            "other".to_owned()
        } else {
            ABSENT.to_owned()
        }
    }

    fn diff(&self) -> u8 {
        if !self.manifest.holds_file() {
            return die("no provision-surface; run baseline first");
        }
        let touched: Vec<String> = self
            .rows()
            .into_iter()
            .filter(|file| self.changed(file))
            .map(|file| {
                let rel = file.rel.replace('\\', "\\\\").replace('"', "\\\"");
                format!("\"{rel}\"")
            })
            .collect();
        println!("{{\"ok\":true,\"touched\":[{}]}}", touched.join(","));
        0
    }

    /// Unlink a path without following a link, then put back the file if it existed.
    fn restore_one(&self, file: &Surface) -> bool {
        let path = self.target.join(&file.rel);
        if path.is_link() || path.holds_file() {
            if fs::remove_file(&path).is_err() {
                return false;
            }
        } else if path.is_named() {
            return false;
        }
        let Some(digest) = &file.digest else {
            return true;
        };
        let blob = self.base.join(digest);
        if !blob.holds_file() {
            return false;
        }
        path.parent().is_none_or(|p| fs::create_dir_all(p).is_ok())
            && fs::copy(&blob, &path).is_ok()
    }

    fn restore(&self) -> u8 {
        if !self.manifest.holds_file() {
            println!("{{\"detail\":\"no transaction\",\"ok\":true,\"recovered\":false}}");
            return 0;
        }
        for file in self.rows() {
            if let Err(reason) = self.restore_row(&file) {
                println!(
                    "{{\"ok\":false,\"proven\":false,\"rolledBack\":false,\"reason\":\"{reason}\"}}"
                );
                return 3;
            }
        }
        self.clear();
        println!("{{\"ok\":true,\"rolledBack\":true,\"recovered\":true}}");
        0
    }

    /// Settles an install that works: its changes stay, and what would undo them goes.
    fn keep(&self) -> u8 {
        let open = self.manifest.holds_file();
        if open && !self.clear() {
            return 1;
        }
        println!("{{\"ok\":true,\"kept\":{open}}}");
        0
    }

    /// Takes the baseline and its record away. Answers whether all of it went.
    fn clear(&self) -> bool {
        let mut all = true;
        for p in [&self.base, &self.manifest, &self.tx] {
            if let Err(e) = write::drop_path(p) {
                eprintln!("provision: {} was not removed: {e}", p.display());
                all = false;
            }
        }
        all
    }

    /// Puts one file back and proves it: its bytes match its digest, or it is gone when it did not
    /// exist. The error names why the row was refused.
    fn restore_row(&self, file: &Surface) -> Result<(), &'static str> {
        let rel = file.rel.as_str();
        let first = rel.split('/').next().unwrap_or_default();
        if nightshift_domain::path_text::is_absolute(rel)
            || rel.contains("..")
            || first == STATE_FOLDER
            || first == ".git"
            || LOCKED.contains(&rel)
            || self.reaches_records(rel)
        {
            return Err("surface-escape");
        }
        if self.changed(file) && !self.restore_one(file) {
            return Err("restore-failed");
        }
        if self.changed(file) {
            Err("unproven")
        } else {
            Ok(())
        }
    }
}

fn provision_usage() -> u8 {
    eprint!("{PROVISION_USAGE}");
    1
}

const VERBS: [&str; 5] = ["baseline", "diff", "keep", "rollback", "recover"];

/// `ns provision --project DIR baseline --surface PATH... | diff | keep | rollback | recover`.
pub fn run(args: &[String]) -> u8 {
    let Some((project, verb, surfaces)) = parse(args) else {
        return provision_usage();
    };
    let Ok(host) = crate::system::fs::resolved(&project) else {
        return die(&format!("cannot cd to {project}"));
    };
    let workspace = match workspace_root(&host) {
        Ok(root) => root,
        Err(e) => return die(&e.to_string()),
    };
    let site = match Site::open(&workspace, super::named_shift()) {
        Ok(s) => s,
        Err(e) => return die(&format!("the layout table cannot be read: {e}")),
    };
    let target = work_target::work_target(&site).unwrap_or_else(|_| workspace.clone());
    let records = site.state().root().to_path_buf();
    let belt = Seatbelt {
        target,
        ns: records.clone(),
        named_records: (site.records_name() != STATE_FOLDER).then_some(records),
        base: site.path("provision-baseline").unwrap_or_default(),
        manifest: site.path("provision-surface").unwrap_or_default(),
        tx: site.path("provision-transaction").unwrap_or_default(),
    };
    let leftover = belt.tx.holds_file() && !belt.manifest.holds_file();
    match verb.as_str() {
        "recover" if leftover => settle(&site, false, false),
        "rollback" if leftover => settle(&site, true, false),
        "baseline" => belt.baseline(&surfaces),
        "diff" => belt.diff(),
        "keep" if leftover => refuse("an older record is open: run ns provision recover"),
        "keep" => belt.keep(),
        _ => belt.restore(),
    }
}

/// The project, the verb and the surfaces the arguments name; `None` when they are not ones
/// `ns provision` takes, or name no project or verb.
fn parse(args: &[String]) -> Option<(String, String, Vec<String>)> {
    let (mut project, mut verb, mut surfaces) = (String::new(), String::new(), Vec::new());
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "--project" => {
                args.get(i + 1)?.clone_into(&mut project);
                i += 2;
            }
            "--surface" => {
                let taken = surfaces_at(&args[i + 1..], verb.is_empty());
                if taken.is_empty() {
                    return None;
                }
                i += 1 + taken.len();
                surfaces.extend(taken);
            }
            v if VERBS.contains(&v) && verb.is_empty() => {
                v.clone_into(&mut verb);
                i += 1;
            }
            _ => return None,
        }
    }
    (!verb.is_empty() && !project.is_empty()).then_some((project, verb, surfaces))
}

/// The surfaces that follow `--surface`: every word up to the next flag, or up to a verb while
/// none is named yet.
fn surfaces_at(words: &[String], no_verb: bool) -> Vec<String> {
    words
        .iter()
        .take_while(|w| !w.starts_with('-') && (!no_verb || !VERBS.contains(&w.as_str())))
        .cloned()
        .collect()
}
