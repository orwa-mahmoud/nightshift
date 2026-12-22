//! What the guard resolves on disk: the canonical path a write lands on, the shift's control
//! files in every shift, and whether a tool call's targets reach the rules, the control files, the
//! lease or the plan room. A path is a hit only when its canonical absolute form is the file's own,
//! so `//`, `/./`, `/../`, backslashes and symlinks on the way cannot slip past.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use nightshift_domain::hardhat_heredoc::scrub;
use nightshift_domain::hardhat_lex::command_write_targets;
use nightshift_domain::hardhat_text::{self as text, normalize};
use regex::Regex;
use serde_json::Value;

use crate::site::Site;

/// The control files a shift guards, by layout key.
pub const CONTROL_KEYS: &[&str] = &[
    "stop",
    "armed",
    "ended",
    "session",
    "worker",
    "work-target",
    "work-mode",
    "shift-policy",
    "shift-defaults",
    "deadline",
    "budget",
    "punch-list",
    "deadline-change",
];
/// The folders a shift guards with everything in them, by layout key.
const CONTROL_FOLDERS: [&str; 2] = ["item-sessions", "owner-requests"];
/// Tools that only read.
pub const READONLY_TOOLS: &[&str] = &[
    "Read",
    "Grep",
    "Glob",
    "LS",
    "NotebookRead",
    "TodoWrite",
    "WebFetch",
    "WebSearch",
    "ToolSearch",
    "Skill",
];

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a fixed pattern compiles")
}

static CONTROL_PREFILTER: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(STOP|\.shift-armed|\.ended|\.shift-session|\.shift-worker|work-target|work-mode|shift-policy\.json|shift-defaults\.json|deadline|punch-list\.md|owner-requests|\.?budget\.tsv|\.?item-sessions)",
    )
});
static DELETE_VERB: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(^|[;&|()[:space:]])(rm|rmdir|unlink|mv|Remove-Item|Move-Item|Rename-Item)([[:space:]]|$)")
});
static RULES_NAME: LazyLock<Regex> =
    LazyLock::new(|| re(r"(^|/)\.?nightshift/rules\.json$|(^|/)nightshift-rules\.json$"));
static RULES_ANYWHERE: LazyLock<Regex> =
    LazyLock::new(|| re(r"\.nightshift/rules\.json|nightshift-rules\.json"));
static PLAN_ROOM: LazyLock<Regex> =
    LazyLock::new(|| re(r"(^|[/[:space:]])\.?plan-room($|[^[:alnum:]_.-])"));
static PLAN_EXIT: LazyLock<Regex> =
    LazyLock::new(|| re(r"(^|[^[:alnum:]_-])plan-exit(\.sh|\.ps1)?($|[^[:alnum:]_./-])"));
static PATH_KEY: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)((^|_)(path|filepath|file|filename|directory|dir|uri|name)$|^(target|destination|dest|source|src)$)",
    )
});
static COMMAND_KEY: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)(^|_)(command|cmd|script)$"));
static DIR_KEY: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(directory|dir)$"));
static NAME_KEY: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(name|filename|file)$"));

/// A file tool's targets, as its payload names them: paths, and commands to read as commands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Path(String),
    Command(String),
}

/// The guard's view of one hook call's site.
pub struct Guard<'a> {
    pub site: &'a Site,
    /// The payload's working folder, empty when it named none.
    pub cwd: String,
    pub host: &'a str,
    dirs: RefCell<HashMap<PathBuf, Option<PathBuf>>>,
    control: RefCell<Option<Control>>,
}

/// Every guarded shift's control files, item-sessions folders and the folders that hold them.
#[derive(Default)]
struct Control {
    files: Vec<(String, PathBuf)>,
    prefixes: Vec<PathBuf>,
    dirs: Vec<PathBuf>,
}

/// Whether `p`, written with `/`, starts at a Windows drive's root: `C:/` or just `C:`.
fn drive_rooted(p: &str) -> bool {
    let b = p.as_bytes();
    b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b.len() == 2 || b[2] == b'/')
}

/// A path as the guard reads it: on Windows with `/` between folders and without the `//?/` in
/// front that a resolved path carries; elsewhere as it is, since a backslash is part of a name.
fn slashed(p: &str) -> String {
    if !cfg!(windows) {
        return p.to_owned();
    }
    let p = p.replace('\\', "/");
    p.strip_prefix("//?/")
        .map_or_else(|| p.clone(), str::to_owned)
}

/// Whether `p`, written with `/`, is absolute: from `/`, or on Windows from a drive's root.
fn absolute(p: &str) -> bool {
    p.starts_with('/') || (cfg!(windows) && drive_rooted(p))
}

/// An absolute path, from `/` or from a drive's root, with its `.` and `..` steps taken.
fn lex_abs(p: &str) -> Option<String> {
    let (root, rest) = if let Some(rest) = p.strip_prefix('/') {
        ("", rest)
    } else if drive_rooted(p) {
        (&p[..2], p[2..].trim_start_matches('/'))
    } else {
        return None;
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in rest.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    Some(format!("{root}/{}", parts.join("/")))
}

fn all_strings(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) => out.push(s.clone()),
        Value::Array(a) => a.iter().for_each(|x| all_strings(x, out)),
        Value::Object(o) => o.values().for_each(|x| all_strings(x, out)),
        _ => {}
    }
}

fn objects<'v>(v: &'v Value, out: &mut Vec<&'v serde_json::Map<String, Value>>) {
    match v {
        Value::Object(o) => {
            out.push(o);
            o.values().for_each(|x| objects(x, out));
        }
        Value::Array(a) => a.iter().for_each(|x| objects(x, out)),
        _ => {}
    }
}

/// A file tool's targets from its payload's tool input at `input_path`: every value of a
/// path-like key, every value of a command-like key, and each directory joined with each name,
/// object by object in document order. `None` for a payload that is not JSON.
#[must_use]
pub fn payload_targets(raw: &str, input_path: &str) -> Option<Vec<Target>> {
    let doc: Value = serde_json::from_str(raw).ok()?;
    let Some(at) = input_path
        .trim_start_matches('.')
        .split('.')
        .filter(|k| !k.is_empty())
        .try_fold(&doc, |at, key| at.get(key))
    else {
        return Some(Vec::new());
    };
    let mut objs = Vec::new();
    objects(at, &mut objs);
    let mut out = Vec::new();
    for o in objs {
        out.extend(keyed_strings(o, &PATH_KEY).into_iter().map(Target::Path));
        out.extend(
            keyed_strings(o, &COMMAND_KEY)
                .into_iter()
                .map(Target::Command),
        );
        let (dirs, names) = (keyed_strings(o, &DIR_KEY), keyed_strings(o, &NAME_KEY));
        for d in &dirs {
            out.extend(names.iter().map(|n| Target::Path(format!("{d}/{n}"))));
        }
    }
    Some(out)
}

/// Every text a tool call's payload hands its tool.
#[must_use]
pub fn payload_texts(raw: &str, host: &str) -> Vec<String> {
    let input = crate::hosts::field(host, "IN_TOOL_INPUT")
        .filter(|f| !f.is_empty())
        .unwrap_or_else(|| ".tool_input".into());
    let mut out = Vec::new();
    if let Ok(doc) = serde_json::from_str::<Value>(raw) {
        let at = input
            .trim_start_matches('.')
            .split('.')
            .filter(|k| !k.is_empty())
            .try_fold(&doc, |at, key| at.get(key));
        if let Some(at) = at {
            all_strings(at, &mut out);
        }
    }
    out
}

/// Every string under the keys of `o` that `re` matches, in document order.
fn keyed_strings(o: &serde_json::Map<String, Value>, re: &Regex) -> Vec<String> {
    let mut v = Vec::new();
    for (_, val) in o.iter().filter(|(k, _)| re.is_match(k)) {
        all_strings(val, &mut v);
    }
    v
}

/// Why a check could not run on a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unreadable;

impl<'a> Guard<'a> {
    #[must_use]
    pub fn new(site: &'a Site, cwd: &str, host: &'a str) -> Self {
        Self {
            site,
            cwd: slashed(cwd),
            host,
            dirs: RefCell::new(HashMap::new()),
            control: RefCell::new(None),
        }
    }

    fn ns(&self) -> PathBuf {
        self.site.state().root().to_path_buf()
    }

    fn ns_text(&self) -> String {
        slashed(&self.ns().display().to_string())
    }

    fn run_rel(&self) -> Option<String> {
        self.site.layout().relative("runtime", "")
    }

    /// The folder of the state folder that holds the shifts, as this project's layout names it.
    fn shifts_rel(&self) -> &'static str {
        nightshift_domain::layout::shifts_folder(self.site.state())
    }

    /// Whether `tool` is one of the host's that run a shell command.
    #[must_use]
    pub fn shell_tool(&self, tool: &str) -> bool {
        crate::hook_io::listed(self.host, "SHELL_TOOLS", tool)
    }

    fn question_tool(&self, tool: &str) -> bool {
        crate::hook_io::listed(self.host, "QUESTION_TOOLS", tool)
    }

    /// The absolute lexical path of a write target, against the payload's folder, else the
    /// workspace. Symlinks are not followed.
    #[must_use]
    pub fn lex_target(&self, raw: &str) -> Option<String> {
        let p = slashed(&raw.replace('\\', "/")).replace(['"', '\''], "");
        if p.is_empty() {
            return None;
        }
        if absolute(&p) {
            return lex_abs(&p);
        }
        let ws = slashed(&self.site.workspace().display().to_string());
        let base = if self.cwd.is_empty() {
            ws.clone()
        } else {
            self.cwd.clone()
        };
        let base = if absolute(&base) {
            base
        } else {
            format!("{}/{base}", ws.trim_end_matches('/'))
        };
        lex_abs(&format!("{}/{p}", base.trim_end_matches('/')))
    }

    /// The canonical absolute path of a write target: its folder resolved through symlinks (the
    /// leaf need not exist). `None` when the folder cannot be resolved.
    #[must_use]
    pub fn canon(&self, raw: &str) -> Option<PathBuf> {
        let lexical = self.lex_target(raw)?;
        if lexical == "/" {
            return Some(PathBuf::from("/"));
        }
        let (dir, leaf) = lexical.rsplit_once('/')?;
        // A drive's own root is `C:/`; `C:` alone is the drive's current folder.
        let dir = PathBuf::from(match dir {
            "" => "/".to_owned(),
            d if d.ends_with(':') => format!("{d}/"),
            d => d.to_owned(),
        });
        let resolved = self
            .dirs
            .borrow_mut()
            .entry(dir.clone())
            .or_insert_with(|| crate::paths::resolved(&dir).ok())
            .clone()?;
        Some(resolved.join(leaf))
    }

    fn follow_symlink(&self, p: &Path) -> Option<PathBuf> {
        let dest = fs::read_link(p).ok()?;
        if dest.as_os_str().is_empty() {
            return None;
        }
        if dest.is_absolute() {
            self.canon(&dest.display().to_string())
        } else {
            let dir = p.parent().unwrap_or(Path::new("/"));
            self.canon(&dir.join(dest).display().to_string())
        }
    }

    /// Whether this write target, or any symlink on the way to it, is the rules file.
    #[must_use]
    pub fn reaches_rules(&self, raw: &str) -> bool {
        let Some(rules) = self
            .site
            .path("rules")
            .and_then(|r| self.canon(&r.display().to_string()))
        else {
            return false;
        };
        let Some(canon) = self.canon(raw) else {
            return false;
        };
        if canon == rules || self.follow_symlink(&canon).as_ref() == Some(&rules) {
            return true;
        }
        let Some(lexical) = self.lex_target(raw) else {
            return false;
        };
        let mut acc = String::new();
        for part in lexical.trim_start_matches('/').split('/') {
            match part {
                "" | "." => continue,
                ".." => {
                    if let Some((head, _)) = acc.rsplit_once('/') {
                        acc = head.to_owned();
                    }
                }
                other => {
                    acc.push('/');
                    acc.push_str(other);
                }
            }
            let at = if acc.is_empty() { "/" } else { &acc };
            if self.follow_symlink(Path::new(at)).as_ref() == Some(&rules) {
                return true;
            }
        }
        false
    }

    /// Whether the sole target is the live parking lot, or a file under its decisions folder, with
    /// nothing on the way reaching the rules file.
    #[must_use]
    pub fn is_real_parking_lot(&self, raw: &str) -> bool {
        if self.reaches_rules(raw) {
            return false;
        }
        let Some(canon) = self.canon(raw) else {
            return false;
        };
        let lot = self
            .site
            .path("parking-lot")
            .and_then(|p| self.canon(&p.display().to_string()));
        if lot.as_ref() == Some(&canon) {
            return true;
        }
        self.site
            .path("parked")
            .and_then(|p| self.canon(&p.display().to_string()))
            .is_some_and(|parked| canon == parked || canon.starts_with(&parked))
    }

    fn control(&self) -> std::cell::Ref<'_, Control> {
        if self.control.borrow().is_none() {
            *self.control.borrow_mut() = Some(self.load_control());
        }
        std::cell::Ref::map(self.control.borrow(), |c| c.as_ref().expect("loaded above"))
    }

    /// Every shift whose control files are guarded: each shift folder of a workspace that keeps shifts,
    /// and the shift this session works on; the one place of an earlier layout.
    fn guarded_shifts(&self) -> Vec<Option<String>> {
        if !self.site.keeps_shifts() {
            return vec![None];
        }
        let mut runs: Vec<String> = nightshift_domain::layout::shifts(self.site.state());
        if let Some(r) = self.site.selected_shift() {
            runs.push(r);
        }
        runs.sort();
        runs.dedup();
        runs.into_iter().map(Some).collect()
    }

    fn load_control(&self) -> Control {
        let mut c = Control::default();
        let ns = self.ns();
        for run in self.guarded_shifts() {
            self.run_control(run.as_deref(), &ns, &mut c);
        }
        let shared = [
            self.run_rel().map(|rel| ns.join(rel)),
            self.site.keeps_shifts().then(|| ns.join(self.shifts_rel())),
        ];
        c.dirs.extend(
            shared
                .into_iter()
                .flatten()
                .filter_map(|d| self.canon(&d.display().to_string())),
        );
        c
    }

    /// The control files, session prefixes and shift folders of one guarded shift, `None` being the
    /// site's own, added to `c`.
    fn run_control(&self, run: Option<&str>, ns: &Path, c: &mut Control) {
        let site = run.map_or_else(|| self.site.clone(), |r| self.site.for_shift(r));
        for key in CONTROL_KEYS.iter().chain(&CONTROL_FOLDERS) {
            let Some(canon) = site
                .path(key)
                .and_then(|path| self.canon(&path.display().to_string()))
            else {
                continue;
            };
            if CONTROL_FOLDERS.contains(key) {
                c.prefixes.push(canon);
            } else {
                c.files.push(((*key).to_owned(), canon));
            }
        }
        let Some(run) = run else {
            return;
        };
        let dir = nightshift_domain::layout::shift_dir(self.site.state(), run)
            .unwrap_or_else(|| format!("{}/{run}", self.shifts_rel()));
        let dir = ns.join(dir);
        let runtime = self.run_rel().map(|rel| dir.join(rel));
        for d in std::iter::once(dir).chain(runtime) {
            if let Some(canon) = self.canon(&d.display().to_string()) {
                c.dirs.push(canon);
            }
        }
    }

    fn control_matches(&self, canon: &Path, key: &str) -> bool {
        self.control()
            .files
            .iter()
            .any(|(k, p)| k == key && p == canon)
    }

    fn control_rewrite_hit(&self, canon: &Path) -> bool {
        let c = self.control();
        c.prefixes
            .iter()
            .any(|p| canon == p || canon.starts_with(p))
            || c.files.iter().any(|(k, p)| k != "punch-list" && p == canon)
    }

    fn control_dir_hit(&self, canon: &Path) -> bool {
        self.control().dirs.iter().any(|d| d == canon)
    }

    fn in_state_dir(&self, cmd: &str) -> bool {
        text::in_state_dir(cmd, &self.cwd, &self.ns_text())
    }

    /// Whether the command names the runtime folder, or the shifts folder or a path in it.
    fn control_dir_word_in(&self, cmd: &str) -> bool {
        let named = |folder: &str, then: &str| {
            Regex::new(&format!(
                r"(^|[/[:space:];&|()]){}{then}",
                regex::escape(folder)
            ))
            .is_ok_and(|r| r.is_match(cmd))
        };
        self.run_rel()
            .is_some_and(|rel| named(&rel, r"/?([[:space:];&|()]|$)"))
            || (self.site.keeps_shifts() && named(self.shifts_rel(), r"(/|[[:space:];&|()]|$)"))
    }

    fn control_prefilter(&self, cmd: &str) -> bool {
        CONTROL_PREFILTER.is_match(cmd)
            || (self.control_dir_word_in(cmd) && DELETE_VERB.is_match(cmd))
    }

    fn candidate_hits(&self, cand: &str, full: &str) -> bool {
        let leaf = cand.rsplit('/').next().unwrap_or("");
        let leaf = leaf.strip_prefix("./").unwrap_or(leaf);
        let bare = cand.strip_prefix("./").unwrap_or(cand);
        let canon = if control_key(bare).is_some() && self.in_state_dir(full) {
            control_key(leaf)
                .and_then(|k| self.site.path(k))
                .and_then(|p| self.canon(&p.display().to_string()))
        } else if self
            .run_rel()
            .is_some_and(|rel| bare.trim_end_matches('/') == rel)
            && self.in_state_dir(full)
        {
            self.run_rel()
                .and_then(|rel| self.canon(&self.ns().join(rel).display().to_string()))
        } else if self.site.keeps_shifts()
            && Path::new(bare).starts_with(self.shifts_rel())
            && text::enters_state_dir(full)
        {
            self.canon(&self.ns().join(bare).display().to_string())
        } else {
            // A folder the same command makes first is not there to be resolved yet.
            self.canon(cand).or_else(|| {
                self.lex_target(cand)
                    .map(|path| crate::paths::resolved_as_far(Path::new(&path)))
            })
        };
        let Some(canon) = canon else {
            return false;
        };
        if self.control_rewrite_hit(&canon) {
            return true;
        }
        (self.control_matches(&canon, "punch-list") || self.control_dir_hit(&canon))
            && DELETE_VERB.is_match(full)
    }

    fn control_write_hit(&self, target: &str, full: &str) -> bool {
        if target.contains(['$', '`']) {
            let leaf = target.rsplit('/').next().unwrap_or("");
            let leaf = leaf
                .strip_prefix("./")
                .unwrap_or(leaf)
                .trim_end_matches('/');
            if leaf == "punch-list.md" {
                return DELETE_VERB.is_match(full);
            }
            return control_key(leaf).is_some();
        }
        self.candidate_hits(target, full)
    }

    /// Whether a command forges or deletes a control file of any guarded shift, deletes or moves
    /// the punch list, or deletes a folder that holds control files.
    #[must_use]
    pub fn control_targeted(&self, cmd: &str) -> bool {
        let normalized = cmd.replace('\\', "/").replace(['"', '\''], "");
        if !self.control_prefilter(&normalized) {
            return false;
        }
        command_write_targets(cmd)
            .into_iter()
            .map(|t| t.replace('\\', "/").replace(['"', '\''], ""))
            .filter(|t| !t.is_empty())
            .any(|t| self.control_write_hit(&t, &normalized))
    }

    fn rules_write_hit(&self, target: &str, full: &str) -> bool {
        let normalized = target.replace('\\', "/").replace(['"', '\''], "");
        if normalized.is_empty() {
            return false;
        }
        let leaf_is_rules = |s: &str| {
            let leaf = s.rsplit('/').next().unwrap_or("");
            let leaf = leaf.strip_prefix("./").unwrap_or(leaf);
            matches!(leaf, "rules.json" | "nightshift-rules.json")
        };
        if normalized.contains(['$', '`']) {
            return leaf_is_rules(&normalized);
        }
        if RULES_NAME.is_match(&normalized) || RULES_ANYWHERE.is_match(&normalized) {
            return true;
        }
        if (self.in_state_dir(full) || self.in_state_dir(&normalized)) && leaf_is_rules(&normalized)
        {
            return true;
        }
        self.reaches_rules(&normalized)
    }

    /// Whether a command writes the rules file.
    #[must_use]
    pub fn rules_targeted(&self, cmd: &str) -> bool {
        command_write_targets(cmd)
            .iter()
            .filter(|t| !t.is_empty())
            .any(|t| self.rules_write_hit(t, cmd))
    }

    /// Whether a command reads or rewrites the lease beyond listing or testing it.
    #[must_use]
    pub fn lease_targeted(&self, cmd: &str) -> bool {
        let (cwd, ns, rel) = (self.cwd.as_str(), self.ns_text(), self.run_rel());
        text::lease_mentioned(cmd, cwd, &ns, rel.as_deref())
            && !text::lease_metadata_only(cmd, cwd, &ns, rel.as_deref())
    }

    /// Whether a command touches the plan-room marker or its exit, or deletes the state folder.
    #[must_use]
    pub fn plan_room_targeted(&self, cmd: &str) -> bool {
        let normalized = normalize(cmd);
        if PLAN_ROOM.is_match(&normalized) || PLAN_EXIT.is_match(&normalized) {
            return true;
        }
        if DELETE_VERB.is_match(&normalized) && self.deletes_state(&normalized) {
            return true;
        }
        if !self.in_state_dir(&normalized) {
            return false;
        }
        if [
            "plan-*",
            "plan-?",
            "plan-[",
            "plan-{",
            ".nightshift/*",
            ".nightshift/.*",
        ]
        .iter()
        .any(|g| normalized.contains(g))
        {
            return true;
        }
        self.run_rel().is_some_and(|rel| {
            normalized.contains(&format!("{rel}/*")) || normalized.contains(&format!("{rel}/?"))
        })
    }

    /// Whether a word of the normalized command names the state folder or a control folder.
    fn deletes_state(&self, normalized: &str) -> bool {
        let root = self.canon(&self.ns_text());
        let words: String = normalized
            .chars()
            .map(|c| if ";|&()<>".contains(c) { '\n' } else { c })
            .collect();
        words
            .split_whitespace()
            .filter_map(|cand| self.canon(cand))
            .any(|canon| Some(&canon) == root.as_ref() || self.control_dir_hit(&canon))
    }

    /// Run `pred` over a tool call's targets: the command itself for a shell tool, the patch's
    /// file headers for `apply_patch`, else every target its payload names. `Err` when the payload
    /// cannot be read.
    ///
    /// # Errors
    /// The payload of a file tool is not JSON.
    pub fn payload_any(
        &self,
        tool: &str,
        raw: &str,
        cmd: &str,
        pred: &dyn Fn(&str) -> bool,
    ) -> Result<bool, Unreadable> {
        if self.shell_tool(tool) {
            return Ok(pred(cmd));
        }
        if tool == "apply_patch" {
            let header = re(r"^\*\*\* (Add|Update|Delete) File:|^\*\*\* Move to:");
            return Ok(cmd.lines().filter(|l| header.is_match(l)).any(pred));
        }
        let input = crate::hosts::field(self.host, "IN_TOOL_INPUT")
            .filter(|f| !f.is_empty())
            .unwrap_or_else(|| ".tool_input".into());
        let targets = payload_targets(raw, &input).ok_or(Unreadable)?;
        Ok(targets.iter().any(|t| match t {
            Target::Path(p) => pred(p),
            Target::Command(c) => pred(&scrub(c)),
        }))
    }

    fn file_tool_is_inert_parking(&self, tool: &str, raw: &str, cmd: &str) -> bool {
        let seen = RefCell::new(Vec::<String>::new());
        if self
            .payload_any(tool, raw, cmd, &|t| {
                seen.borrow_mut().push(t.to_owned());
                false
            })
            .is_err()
        {
            return false;
        }
        let seen = seen.into_inner();
        seen.len() == 1 && self.is_real_parking_lot(&seen[0])
    }

    fn inert_parking_write(&self, tool: &str, raw: &str, cmd: &str) -> bool {
        if self.shell_tool(tool) {
            text::literal_append_target(cmd).is_some_and(|t| self.is_real_parking_lot(&t))
        } else {
            self.file_tool_is_inert_parking(tool, raw, cmd)
        }
    }

    /// Whether a tool call writes the rules file. A note appended to the parking lot is not.
    #[must_use]
    pub fn targets_rules(&self, tool: &str, raw: &str, cmd: &str) -> bool {
        if READONLY_TOOLS.contains(&tool) || tool.contains("read") || tool.contains("Read") {
            return false;
        }
        if self.inert_parking_write(tool, raw, cmd) {
            return false;
        }
        let reaches = if self.shell_tool(tool) {
            text::literal_append_target(cmd).is_some_and(|t| self.reaches_rules(&t))
        } else {
            let seen = RefCell::new(false);
            // An unreadable payload names no target to follow; the targeted check below decides.
            let _ = self.payload_any(tool, raw, cmd, &|t| {
                if self.reaches_rules(t) {
                    *seen.borrow_mut() = true;
                }
                false
            });
            seen.into_inner()
        };
        reaches
            || self
                .payload_any(tool, raw, cmd, &|t| self.rules_targeted(t))
                .unwrap_or(false)
    }

    /// Whether a tool call forges or deletes a shift control file.
    #[must_use]
    pub fn targets_control(&self, tool: &str, raw: &str, cmd: &str) -> bool {
        if self.question_tool(tool)
            || matches!(
                tool,
                "Read"
                    | "Grep"
                    | "Glob"
                    | "LS"
                    | "WebFetch"
                    | "WebSearch"
                    | "Task"
                    | "TodoWrite"
                    | "NotebookRead"
            )
            || tool.contains("read")
            || tool.contains("Read")
        {
            return false;
        }
        self.payload_any(tool, raw, cmd, &|t| self.control_targeted(t))
            .unwrap_or(false)
    }

    fn unreadable_counts(&self, tool: &str) -> bool {
        !self.question_tool(tool)
            && !matches!(tool, "WebFetch" | "WebSearch" | "Task" | "TodoWrite")
    }

    /// Whether a tool call reads or rewrites the lease. A payload that cannot be read counts, for
    /// any tool that could carry a path.
    #[must_use]
    pub fn targets_lease(&self, tool: &str, raw: &str, cmd: &str) -> bool {
        match self.payload_any(tool, raw, cmd, &|t| self.lease_targeted(t)) {
            Ok(hit) => hit,
            Err(Unreadable) => self.unreadable_counts(tool),
        }
    }

    /// Whether a tool call only reads, and so changes no marker, whatever it names: a reading tool, or
    /// the shell command `cmd` when it does nothing else.
    #[must_use]
    pub fn only_reads(&self, tool: &str, cmd: &str) -> bool {
        READONLY_TOOLS.contains(&tool)
            || (self.shell_tool(tool) && !cmd.trim().is_empty() && text::only_reads(cmd))
    }

    /// Whether a tool call touches the plan room's marker or its exit.
    #[must_use]
    pub fn targets_plan_room(&self, tool: &str, raw: &str, cmd: &str) -> bool {
        match self.payload_any(tool, raw, cmd, &|t| self.plan_room_targeted(t)) {
            Ok(hit) => hit,
            Err(Unreadable) => self.unreadable_counts(tool),
        }
    }

    /// The places a restricted mode may write: wrap-up's receipts and inbox, the plan room's plans
    /// folder, its staging and its record.
    fn restricted_places(&self, mode: &str) -> Option<Vec<String>> {
        let mut out = Vec::new();
        let keys: &[&str] = match mode {
            "wrapup" => &[
                "receipts",
                "punch-list",
                "parking-lot",
                "parked",
                "snag-log",
            ],
            "plan" => {
                let place = self
                    .site
                    .path("staging")
                    .or_else(|| self.site.path("drafting-table"))?;
                out.push(self.canon_or_raw(&place));
                if let Some(plans) = crate::plans::root(self.site) {
                    out.push(self.canon_or_raw(&plans));
                }
                &["plan-record", "parking-lot", "parked", "snag-log"]
            }
            _ => return None,
        };
        for key in keys {
            if let Some(p) = self.site.path(key) {
                out.push(self.canon_or_raw(&p));
            }
        }
        Some(out)
    }

    fn canon_or_raw(&self, p: &Path) -> String {
        let raw = p.display().to_string();
        self.canon(&raw).map_or(raw, |c| c.display().to_string())
    }

    fn outside(&self, target: &str, places: &[String]) -> bool {
        let mut t = target;
        for head in [
            "*** Add File: ",
            "*** Update File: ",
            "*** Delete File: ",
            "*** Move to: ",
        ] {
            t = t.strip_prefix(head).unwrap_or(t);
        }
        // A path that cannot be resolved, or a link, is not inside any place.
        let Some(canon) = self.canon(t) else {
            return true;
        };
        if canon.is_symlink() {
            return true;
        }
        let c = canon.display().to_string();
        !places
            .iter()
            .any(|p| c == *p || c.starts_with(&format!("{p}/")))
    }

    /// Whether a restricted mode allows this call: reading tools, the commands it lists, and file
    /// writes that stay inside its places.
    #[must_use]
    pub fn restricted_allows(&self, tool: &str, raw: &str, cmd: &str, mode: &str) -> bool {
        if READONLY_TOOLS.contains(&tool) {
            return true;
        }
        if self.shell_tool(tool) {
            return text::command_allowed(cmd, mode);
        }
        if !crate::hook_io::listed(self.host, "WRITE_TOOLS", tool) {
            return false;
        }
        let Some(places) = self.restricted_places(mode) else {
            return false;
        };
        matches!(
            self.payload_any(tool, raw, cmd, &|t| self.outside(t, &places)),
            Ok(false)
        )
    }

    /// Whether a file write stays inside the plan room's places; `None` when they cannot be
    /// named.
    #[must_use]
    pub fn plan_write_inside(&self, tool: &str, raw: &str, cmd: &str) -> Option<bool> {
        let places = self.restricted_places("plan")?;
        Some(matches!(
            self.payload_any(tool, raw, cmd, &|t| self.outside(t, &places)),
            Ok(false)
        ))
    }
}

/// The layout key of a control file's name.
#[must_use]
pub fn control_key(name: &str) -> Option<&'static str> {
    Some(match name {
        "STOP" => "stop",
        ".shift-armed" => "armed",
        ".ended" => "ended",
        ".shift-session" => "session",
        ".shift-worker" => "worker",
        "budget.tsv" | ".budget.tsv" => "budget",
        "item-sessions" | ".item-sessions" => "item-sessions",
        "work-target" => "work-target",
        "work-mode" => "work-mode",
        "deadline" => "deadline",
        ".deadline-change" => "deadline-change",
        "owner-requests" => "owner-requests",
        "shift-policy.json" => "shift-policy",
        "shift-defaults.json" => "shift-defaults",
        "punch-list.md" => "punch-list",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_from_a_drives_root_reads_as_absolute_with_its_steps_taken() {
        assert_eq!(
            super::lex_abs("C:/Users/x/./a/../.nightshift/STOP").as_deref(),
            Some("C:/Users/x/.nightshift/STOP")
        );
        assert_eq!(super::lex_abs("/w/a/../b").as_deref(), Some("/w/b"));
        assert_eq!(super::lex_abs("a/b"), None);
    }

    #[test]
    fn a_file_tool_payload_names_its_paths_and_commands() {
        let raw =
            r#"{"tool_input":{"file_path":"a.md","edits":[{"cmd":"rm b"}],"dir":"d","name":"n"}}"#;
        assert_eq!(
            payload_targets(raw, ".tool_input"),
            Some(vec![
                Target::Path("a.md".into()),
                Target::Path("d".into()),
                Target::Path("n".into()),
                Target::Path("d/n".into()),
                Target::Command("rm b".into()),
            ])
        );
        assert_eq!(payload_targets("not json", ".tool_input"), None);
    }

    #[test]
    fn a_lexical_path_collapses_dots() {
        assert_eq!(lex_abs("/a/./b/../c//d").as_deref(), Some("/a/c/d"));
        assert_eq!(lex_abs("relative"), None);
    }
}
