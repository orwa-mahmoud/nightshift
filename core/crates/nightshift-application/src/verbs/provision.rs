//! The provisioning seatbelt. `ns provision` captures a write-surface baseline, prints what changed
//! since and restores it; `ns provision-recover` settles a transaction an install left on disk,
//! finishing its late stages or returning every path to its baseline and proving it.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::punch::digest_bytes;
use nightshift_infra::provision::{self, malformed_reply, Settled};
use nightshift_infra::site::Site;
use nightshift_infra::workspace::workspace_root;
use nightshift_infra::{work_target, write};

const PROVISION_USAGE: &str = include_str!("../../usage/provision.txt");
const RECOVER_USAGE: &str = include_str!("../../usage/provision-recover.txt");

/// The owner's state files, never a write surface.
const LOCKED: [&str; 8] = [
    "punch-list.md",
    "parking-lot.md",
    "drafting-table.md",
    "work-orders.md",
    "capability-policy.json",
    "shift-policy.json",
    "shift-defaults.json",
    "rules.json",
];

fn is_link(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink())
}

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
    if is_link(&tx) {
        return print(&malformed_reply("document"));
    }
    if !tx.is_file() {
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
    eprint!("{RECOVER_USAGE}");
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
    let Ok(host) = fs::canonicalize(&project) else {
        eprintln!("provision-recover: cannot cd to {}", project.display());
        return 1;
    };
    let workspace = if fs::symlink_metadata(host.join(nightshift_domain::layout::LINK_FILE)).is_ok()
    {
        let Ok(w) = workspace_root(&host) else {
            eprintln!("provision-recover: invalid .nightshift-link — Nightshift will not guess a workspace");
            return 1;
        };
        w
    } else {
        host
    };
    match Site::open(&workspace, super::named_run()) {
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
    if rel.is_empty() || nightshift_domain::path_text::is_absolute(rel) || rel.contains("..") {
        return None;
    }
    let rel = rel.strip_prefix("./").unwrap_or(rel);
    let rel = if rel == "." { "" } else { rel };
    if rel.is_empty() || LOCKED.contains(&rel) {
        return None;
    }
    let first = rel.split('/').next().unwrap_or_default();
    if first == nightshift_domain::layout::STATE_FOLDER || first == ".git" {
        return None;
    }
    let inside = |p: &Path| p == target || p.starts_with(target);
    let mut cur = target.to_path_buf();
    for part in rel.split('/').filter(|p| !p.is_empty() && *p != ".") {
        cur.push(part);
        if !is_link(&cur) {
            continue;
        }
        let dest = fs::read_link(&cur).ok()?;
        if dest.is_absolute() {
            match fs::canonicalize(&cur) {
                Ok(resolved) if resolved.is_dir() => {
                    if !inside(&resolved) {
                        return None;
                    }
                }
                _ => {
                    if !inside(&dest) {
                        return None;
                    }
                }
            }
        } else if cur.is_dir() && !inside(&fs::canonicalize(&cur).ok()?) {
            return None;
        }
    }
    Some(rel.to_owned())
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

struct Seatbelt {
    target: PathBuf,
    ns: PathBuf,
    base: PathBuf,
    manifest: PathBuf,
    tx: PathBuf,
}

impl Seatbelt {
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
        if let Err(e) = write::drop_path(&self.base) {
            return die(&format!("cannot clear {}: {e}", self.base.display()));
        }
        if fs::create_dir_all(&self.base).is_err() {
            return die(&format!("cannot create {}", self.base.display()));
        }
        let mut manifest = String::new();
        for rel in surfaces {
            let Some(contained) = contain(&self.target, rel) else {
                self.discard();
                return refuse(&format!("surface-escape:{rel}"));
            };
            let path = self.target.join(&contained);
            if is_link(&path) {
                self.discard();
                return refuse(&format!("surface-symlink:{rel}"));
            }
            let (existed, digest) = if path.is_file() {
                let Ok(bytes) = fs::read(&path) else {
                    self.discard();
                    return die(&format!("cannot hash {contained}"));
                };
                let digest = digest_bytes(&bytes);
                if fs::write(self.base.join(&digest), &bytes).is_err() {
                    self.discard();
                    return die("cannot store baseline blob");
                }
                (1, digest)
            } else if fs::symlink_metadata(&path).is_ok() {
                self.discard();
                return refuse(&format!("surface-not-file:{rel}"));
            } else {
                (0, "-".to_owned())
            };
            nightshift_domain::put!(manifest, "{contained}\t{existed}\t{digest}\n");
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

    fn rows(&self) -> Vec<(String, String, String)> {
        fs::read_to_string(&self.manifest)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| {
                let mut f = l.split('\t');
                let rel = f.next().filter(|r| !r.is_empty())?.to_owned();
                Some((
                    rel,
                    f.next().unwrap_or("").to_owned(),
                    f.next().unwrap_or("").to_owned(),
                ))
            })
            .collect()
    }

    fn now(&self, rel: &str) -> String {
        let path = self.target.join(rel);
        if is_link(&path) {
            "symlink".to_owned()
        } else if path.is_file() {
            fs::read(&path).map_or_else(|_| "unreadable".to_owned(), |b| digest_bytes(&b))
        } else if fs::symlink_metadata(&path).is_ok() {
            "other".to_owned()
        } else {
            "absent".to_owned()
        }
    }

    fn diff(&self) -> u8 {
        if !self.manifest.is_file() {
            return die("no provision-surface; run baseline first");
        }
        let touched: Vec<String> = self
            .rows()
            .into_iter()
            .filter(|(rel, existed, digest)| {
                let now = self.now(rel);
                if existed == "1" {
                    now != *digest
                } else {
                    now != "absent"
                }
            })
            .map(|(rel, _, _)| format!("\"{}\"", rel.replace('\\', "\\\\").replace('"', "\\\"")))
            .collect();
        println!("{{\"ok\":true,\"touched\":[{}]}}", touched.join(","));
        0
    }

    /// Unlink a path without following a link, then put back the bytes if it existed.
    fn restore_one(&self, rel: &str, existed: bool, digest: &str) -> bool {
        let path = self.target.join(rel);
        if is_link(&path) || path.is_file() {
            if fs::remove_file(&path).is_err() {
                return false;
            }
        } else if fs::symlink_metadata(&path).is_ok() {
            return false;
        }
        if !existed {
            return true;
        }
        let blob = self.base.join(digest);
        if !blob.is_file() {
            return false;
        }
        path.parent().is_none_or(|p| fs::create_dir_all(p).is_ok())
            && fs::copy(&blob, &path).is_ok()
    }

    fn restore(&self) -> u8 {
        if !self.manifest.is_file() {
            println!("{{\"detail\":\"no transaction\",\"ok\":true,\"recovered\":false}}");
            return 0;
        }
        let fail = |reason: &str| {
            println!(
                "{{\"ok\":false,\"proven\":false,\"rolledBack\":false,\"reason\":\"{reason}\"}}"
            );
            3
        };
        for (rel, existed, digest) in self.rows() {
            let first = rel.split('/').next().unwrap_or_default();
            if nightshift_domain::path_text::is_absolute(&rel)
                || rel.contains("..")
                || first == nightshift_domain::layout::STATE_FOLDER
                || first == ".git"
                || LOCKED.contains(&rel.as_str())
            {
                return fail("surface-escape");
            }
            let existed = existed == "1";
            if !self.restore_one(&rel, existed, &digest) {
                return fail("restore-failed");
            }
            let path = self.target.join(&rel);
            let proven = if existed {
                path.is_file() && fs::read(&path).is_ok_and(|b| digest_bytes(&b) == digest)
            } else {
                !path.exists()
            };
            if !proven {
                return fail("unproven");
            }
        }
        for p in [&self.base, &self.manifest, &self.tx] {
            if let Err(e) = write::drop_path(p) {
                eprintln!("provision: {} was not removed: {e}", p.display());
            }
        }
        println!("{{\"ok\":true,\"rolledBack\":true,\"recovered\":true}}");
        0
    }
}

fn provision_usage() -> u8 {
    eprint!("{PROVISION_USAGE}");
    1
}

const VERBS: [&str; 4] = ["baseline", "diff", "rollback", "recover"];

/// `ns provision --project DIR baseline --surface PATH... | diff | rollback | recover`.
pub fn run(args: &[String]) -> u8 {
    let (mut project, mut verb, mut surfaces) = (String::new(), String::new(), Vec::new());
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "--project" => {
                let Some(v) = args.get(i + 1) else {
                    return provision_usage();
                };
                v.clone_into(&mut project);
                i += 2;
            }
            "--surface" => {
                i += 1;
                let before = surfaces.len();
                while let Some(w) = args.get(i) {
                    if w.starts_with('-') || (VERBS.contains(&w.as_str()) && verb.is_empty()) {
                        break;
                    }
                    surfaces.push(w.clone());
                    i += 1;
                }
                if surfaces.len() == before {
                    return provision_usage();
                }
            }
            v if VERBS.contains(&v) => {
                if !verb.is_empty() {
                    return provision_usage();
                }
                v.clone_into(&mut verb);
                i += 1;
            }
            _ => return provision_usage(),
        }
    }
    if verb.is_empty() || project.is_empty() {
        return provision_usage();
    }
    let Ok(host) = fs::canonicalize(&project) else {
        return die(&format!("cannot cd to {project}"));
    };
    let workspace = workspace_root(&host).unwrap_or_else(|_| host.clone());
    let site = match Site::open(&workspace, super::named_run()) {
        Ok(s) => s,
        Err(e) => return die(&format!("the layout table cannot be read: {e}")),
    };
    let target = work_target::work_target(&site).unwrap_or_else(|_| workspace.clone());
    let belt = Seatbelt {
        target,
        ns: workspace.join(nightshift_domain::layout::STATE_FOLDER),
        base: site.path("provision-baseline").unwrap_or_default(),
        manifest: site.path("provision-surface").unwrap_or_default(),
        tx: site.path("provision-transaction").unwrap_or_default(),
    };
    let leftover = belt.tx.is_file() && !belt.manifest.is_file();
    match verb.as_str() {
        "recover" if leftover => settle(&site, false, false),
        "rollback" if leftover => settle(&site, true, false),
        "baseline" => belt.baseline(&surfaces),
        "diff" => belt.diff(),
        _ => belt.restore(),
    }
}
