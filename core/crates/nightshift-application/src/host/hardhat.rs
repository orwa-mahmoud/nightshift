//! What the guard resolves on disk: the canonical path a write lands on, the shift's control
//! files in every shift, and whether a tool call's targets reach the rules, the control files, the
//! lease or the plan room. A path is a hit only when its canonical absolute form is the file's own,
//! so `//`, `/./`, `/../`, backslashes and symlinks on the way cannot slip past.

mod paths;
mod payload;

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use nightshift_domain::words::pattern;
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use nightshift_domain::hardhat_heredoc::scrub;
use nightshift_domain::hardhat_lex::command_write_targets;
use nightshift_domain::hardhat_place::{by_default_name, taken, Records};
use nightshift_domain::hardhat_text::{self as text, normalize};
use nightshift_domain::layout::{LINK_FILE, STATE_FOLDER};
use nightshift_domain::list_files::{CONTRACT_FILE, ITEMS_FOLDER, ONE_FILE_LIST};
use nightshift_domain::own_parts::GATES_FILE;
use regex::Regex;

use crate::project::projects::{list_file, LIST_FILE};
use crate::project::site::Site;
use crate::receipt::evidence::glob;
use paths::{absolute, called_from, lex_abs, slashed, there};

pub use payload::{payload_targets, payload_texts, Target};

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
const CONTROL_FOLDERS: [&str; 3] = ["item-sessions", "owner-requests", "sign-asks"];

/// The files that can say where a project keeps its records: its link, and the person's list.
const POINTERS: [&str; 2] = [LINK_FILE, LIST_FILE];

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

/// Whether the tool `tool` leaves every file as it is, as far as its name says.
#[must_use]
pub fn only_reads_files(tool: &str) -> bool {
    READONLY_TOOLS.contains(&tool) || tool.to_ascii_lowercase().contains("read")
}

static CONTROL_PREFILTER: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(STOP|\.shift-armed|\.ended|\.shift-session|\.shift-worker|work-target|work-mode|shift-policy\.json|shift-defaults\.json|deadline|punch-list\.md|contract\.md|items|owner-requests|sign-asks|\.?budget\.tsv|\.?item-sessions)",
    )
});

static DELETE_VERB: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(^|[;&|()[:space:]])(rm|rmdir|unlink|mv|del|erase|Remove-Item|Move-Item|Rename-Item)([[:space:]]|$)",
    )
});

/// A folder a command enters before the rest of it runs.
static CD_FOLDER: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?:^|[;&|({[:space:]])cd[[:space:]]+([^;&|()[:space:]]+)"));

static RULES_NAME: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(^|/)\.?nightshift/rules\.json$|(^|/)nightshift-rules\.json$"));

static RULES_ANYWHERE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(
        r"{}/rules\.json|nightshift-rules\.json",
        regex::escape(STATE_FOLDER)
    ))
});

static PLAN_ROOM: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(^|[/[:space:]])\.?plan-room($|[^[:alnum:]_.-])"));

static PLAN_EXIT: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(^|[^[:alnum:]_-])plan-exit(\.sh|\.ps1)?($|[^[:alnum:]_./-])"));

/// The guard's view of one hook call's site.
pub struct Guard<'a> {
    pub site: &'a Site,
    /// The payload's working folder, empty when it named none.
    pub cwd: String,
    pub host: &'a str,
    /// Set for a project that keeps its records under another name or in another place.
    elsewhere: Option<Elsewhere>,
    dirs: RefCell<HashMap<PathBuf, Option<PathBuf>>>,
    control: RefCell<Option<Control>>,
}

/// Records kept anywhere but in the project's default folder. The checks of a text are written for
/// the default name, so each path that leads to the records is read with that name.
struct Elsewhere {
    /// The folders the guard keeps, resolved and with `/` between their parts: the one that holds
    /// the records, and the project's default folder while it is still there.
    roots: Vec<String>,
    /// The payload's working folder: one inside `roots` from `/` and the default name.
    cwd: String,
    /// The default folder that is still there.
    left: Option<Site>,
}

impl Elsewhere {
    /// Where `site` keeps its records, for a call made in the folder `cwd`; `None` for the default
    /// folder.
    fn of(site: &Site, cwd: &str) -> Option<Self> {
        if site.records_name() == STATE_FOLDER {
            return None;
        }
        let real = |folder: &Path| {
            let folder = crate::project::paths::resolved_as_far(folder);
            slashed(&folder.display().to_string())
        };
        let left = site.default_left();
        let roots: Vec<String> = std::iter::once(site)
            .chain(left.as_ref())
            .map(|kept| real(kept.state().root()))
            .collect();
        let at = real(Path::new(cwd));
        let cwd = roots
            .iter()
            .find_map(|root| {
                let inside = at.strip_prefix(root.as_str())?;
                (inside.is_empty() || inside.starts_with('/'))
                    .then(|| format!("/{STATE_FOLDER}{inside}"))
            })
            .unwrap_or_else(|| cwd.to_owned());
        Some(Self { roots, cwd, left })
    }

    /// The folders to find in a command that starts in the folder `from`.
    fn records<'r>(&'r self, from: &'r str) -> Records<'r> {
        Records {
            roots: &self.roots,
            from,
            there: &there,
        }
    }
}

/// Every guarded shift's control files, item-sessions folders and the folders that hold them.
#[derive(Default)]
struct Control {
    files: Vec<(String, PathBuf)>,
    prefixes: Vec<PathBuf>,
    dirs: Vec<PathBuf>,
    /// The folders of the items of each shift's list, whose files may change but not go.
    items: Vec<PathBuf>,
}

/// Where `site` keeps the runtime files of a shift, inside the shift's folder.
fn runtime_rel(site: &Site) -> Option<String> {
    site.layout().relative("runtime", "")
}

/// The folder of the records of `site` that holds the shifts, as its layout names it.
fn shifts_rel(site: &Site) -> &'static str {
    nightshift_domain::layout::shifts_folder(site.state())
}

/// Why a check could not run on a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unreadable;

impl<'a> Guard<'a> {
    #[must_use]
    pub fn new(site: &'a Site, cwd: &str, host: &'a str) -> Self {
        let cwd = slashed(cwd);
        Self {
            site,
            elsewhere: Elsewhere::of(site, &cwd),
            cwd,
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

    /// The payload's working folder and the records folder, as the checks of a text read them.
    fn text_places(&self) -> (&str, String) {
        match &self.elsewhere {
            Some(elsewhere) => (elsewhere.cwd.as_str(), format!("/{STATE_FOLDER}")),
            None => (self.cwd.as_str(), self.ns_text()),
        }
    }

    /// The folders of records the guard keeps.
    fn roots(&self) -> Vec<PathBuf> {
        let named = match &self.elsewhere {
            Some(elsewhere) => elsewhere.roots.clone(),
            None => vec![self.ns_text()],
        };
        named.iter().filter_map(|root| self.canon(root)).collect()
    }

    /// `text`, a command or the path a tool names, as the checks of a text read it: with the
    /// default name in each path that leads to the records.
    fn told<'t>(&self, text: &'t str) -> Cow<'t, str> {
        let Some(elsewhere) = &self.elsewhere else {
            return Cow::Borrowed(text);
        };
        Cow::Owned(by_default_name(text, &elsewhere.records(&self.base())))
    }

    /// The paths a target of a told command can stand for: the path itself, and for one that opens
    /// with the default name, the same path in each folder that name stands for.
    fn readings(&self, target: &str) -> Vec<String> {
        let mut all = vec![target.to_owned()];
        let Some(elsewhere) = &self.elsewhere else {
            return all;
        };
        let named = ["/", "./"]
            .iter()
            .find_map(|open| target.strip_prefix(open))
            .unwrap_or(target);
        if let Some(inside) = named
            .strip_prefix(STATE_FOLDER)
            .filter(|inside| inside.is_empty() || inside.starts_with('/'))
        {
            all.extend(elsewhere.roots.iter().map(|root| format!("{root}{inside}")));
        }
        all
    }

    fn run_rel(&self) -> Option<String> {
        runtime_rel(self.site)
    }

    /// Whether `tool` is one of the host's that run a shell command.
    #[must_use]
    pub fn shell_tool(&self, tool: &str) -> bool {
        crate::host::hook_io::listed(self.host, "SHELL_TOOLS", tool)
    }

    fn question_tool(&self, tool: &str) -> bool {
        crate::host::hook_io::listed(self.host, "QUESTION_TOOLS", tool)
    }

    /// The folder a relative path of the call starts from: the payload's, else the workspace.
    fn base(&self) -> String {
        let ws = slashed(&self.site.workspace().display().to_string());
        let base = if self.cwd.is_empty() {
            ws.clone()
        } else {
            self.cwd.clone()
        };
        if absolute(&base) {
            base
        } else {
            format!("{}/{base}", ws.trim_end_matches('/'))
        }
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
        lex_abs(&format!("{}/{p}", self.base().trim_end_matches('/')))
    }

    /// The canonical absolute path of a write target: its folder resolved through symlinks (the
    /// leaf need not exist). `None` when the folder cannot be resolved.
    #[must_use]
    pub fn canon(&self, raw: &str) -> Option<PathBuf> {
        self.canon_lexical(&self.lex_target(raw)?)
    }

    /// The canonical form of an absolute lexical path.
    fn canon_lexical(&self, lexical: &str) -> Option<PathBuf> {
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
            .or_insert_with(|| crate::system::fs::resolved(&dir).ok())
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

    /// Every shift of `site` whose control files are guarded: each shift folder of a workspace that
    /// keeps shifts, and the shift this session works on; the one place of an earlier layout.
    fn guarded_shifts(site: &Site) -> Vec<Option<String>> {
        if !site.keeps_shifts() {
            return vec![None];
        }
        let mut runs: Vec<String> = nightshift_domain::layout::shifts(site.state());
        if let Some(r) = site.selected_shift() {
            runs.push(r);
        }
        runs.sort();
        runs.dedup();
        runs.into_iter().map(Some).collect()
    }

    fn load_control(&self) -> Control {
        let mut c = Control::default();
        self.site_control(self.site, &mut c);
        let Some(elsewhere) = &self.elsewhere else {
            return c;
        };
        if let Some(left) = &elsewhere.left {
            self.site_control(left, &mut c);
        }
        // Without the file that names them the project has no records to guard.
        let link = Some(self.site.workspace().join(LINK_FILE));
        for (name, file) in POINTERS.into_iter().zip([link, list_file()]) {
            if let Some(canon) = file.and_then(|f| self.canon(&f.display().to_string())) {
                c.files.push((name.to_owned(), canon));
            }
        }
        c
    }

    /// The control files of every guarded shift of `site`, and the folders its shifts share, added
    /// to `c`.
    fn site_control(&self, site: &Site, c: &mut Control) {
        let ns = site.state().root();
        for run in Self::guarded_shifts(site) {
            self.run_control(site, run.as_deref(), c);
        }
        let shared = [
            runtime_rel(site).map(|rel| ns.join(rel)),
            site.keeps_shifts().then(|| ns.join(shifts_rel(site))),
        ];
        c.dirs.extend(
            shared
                .into_iter()
                .flatten()
                .filter_map(|d| self.canon(&d.display().to_string())),
        );
    }

    /// The control files, session prefixes and shift folders of one guarded shift of `of`, `None`
    /// being the site's own, added to `c`.
    fn run_control(&self, of: &Site, run: Option<&str>, c: &mut Control) {
        let site = run.map_or_else(|| of.clone(), |r| of.for_shift(r));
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
        c.items.extend(
            ["shift-items", "shift-gates"]
                .iter()
                .filter_map(|key| site.path(key))
                .filter_map(|path| self.canon(&path.display().to_string())),
        );
        let Some(run) = run else {
            return;
        };
        let dir = nightshift_domain::layout::shift_dir(of.state(), run)
            .unwrap_or_else(|| format!("{}/{run}", shifts_rel(of)));
        let dir = of.state().root().join(dir);
        let runtime = runtime_rel(of).map(|rel| dir.join(rel));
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
        let (cwd, ns) = self.text_places();
        text::in_state_dir(cmd, cwd, &ns)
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
            || (self.site.keeps_shifts() && named(shifts_rel(self.site), r"(/|[[:space:];&|()]|$)"))
    }

    fn control_prefilter(&self, cmd: &str) -> bool {
        CONTROL_PREFILTER.is_match(cmd)
            || (self.control_dir_word_in(cmd) && DELETE_VERB.is_match(cmd))
            || (self.elsewhere.is_some() && POINTERS.iter().any(|name| cmd.contains(name)))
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
            && Path::new(bare).starts_with(shifts_rel(self.site))
            && text::enters_state_dir(full)
        {
            self.canon(&self.ns().join(bare).display().to_string())
        } else {
            // A folder the same command makes first is not there to be resolved yet.
            self.canon(cand).or_else(|| {
                self.lex_target(cand)
                    .map(|path| crate::project::paths::resolved_as_far(Path::new(&path)))
            })
        };
        let Some(canon) = canon else {
            return false;
        };
        if self.control_rewrite_hit(&canon) {
            return true;
        }
        let of_item = || {
            self.control()
                .items
                .iter()
                .any(|dir| canon.starts_with(dir))
        };
        (self.control_matches(&canon, "punch-list") || self.control_dir_hit(&canon) || of_item())
            && DELETE_VERB.is_match(full)
    }

    /// Whether `target`, whose variables are not known, reads as a file of a shift's list: names a
    /// project can use for files of its own count only where the command speaks of the records.
    fn names_list_file(&self, target: &str, full: &str) -> bool {
        let of_records = ["$SHIFT/", "${SHIFT}/", "$NS/", "${NS}/"]
            .iter()
            .any(|place| target.starts_with(place))
            || self.in_state_dir(full);
        let mut parts = target.trim_end_matches('/').rsplit('/');
        let leaf = parts.next().unwrap_or("");
        of_records
            && ([CONTRACT_FILE, GATES_FILE, ITEMS_FOLDER].contains(&leaf)
                || parts.next() == Some(ITEMS_FOLDER))
    }

    fn control_write_hit(&self, target: &str, full: &str) -> bool {
        if target.contains(['$', '`']) {
            let leaf = target.rsplit('/').next().unwrap_or("");
            let leaf = leaf
                .strip_prefix("./")
                .unwrap_or(leaf)
                .trim_end_matches('/');
            if leaf == ONE_FILE_LIST || self.names_list_file(target, full) {
                return DELETE_VERB.is_match(full);
            }
            if [CONTRACT_FILE, GATES_FILE].contains(&leaf) {
                return false;
            }
            return control_key(leaf).is_some();
        }
        let entered = CD_FOLDER
            .captures_iter(full)
            .filter(|_| !absolute(target))
            .map(|cd| format!("{}/{target}", cd[1].trim_end_matches('/')));
        std::iter::once(target.to_owned())
            .chain(entered)
            .flat_map(|t| self.readings(&t))
            .any(|t| self.candidate_hits(&t, full))
    }

    /// Whether a command forges or deletes a control file of any guarded shift, deletes or moves
    /// the punch list, or deletes a folder that holds control files.
    #[must_use]
    pub fn control_targeted(&self, cmd: &str) -> bool {
        let told = self.told(cmd);
        let normalized = told.replace('\\', "/").replace(['"', '\''], "");
        if !self.control_prefilter(&normalized) {
            return false;
        }
        command_write_targets(&told)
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
        self.readings(&normalized)
            .iter()
            .any(|t| self.reaches_rules(t))
    }

    /// Whether a command writes the rules file.
    #[must_use]
    pub fn rules_targeted(&self, cmd: &str) -> bool {
        let told = self.told(cmd);
        command_write_targets(&told)
            .iter()
            .filter(|t| !t.is_empty())
            .any(|t| self.rules_write_hit(t, &told))
    }

    /// Whether a command reads or rewrites the lease beyond listing or testing it, or takes it away
    /// with the records.
    #[must_use]
    pub fn lease_targeted(&self, cmd: &str) -> bool {
        let told = self.without_other_records(&self.told(cmd));
        let ((cwd, ns), rel) = (self.text_places(), self.run_rel());
        (text::lease_mentioned(&told, cwd, &ns, rel.as_deref())
            && !text::lease_metadata_only(&told, cwd, &ns, rel.as_deref()))
            || self.takes_records(cmd)
    }

    /// `told` with each absolute path into the records of another project left out: they hold no lease
    /// of this one. A path the shell works out, or one that leads back here, stays.
    fn without_other_records(&self, told: &str) -> String {
        let roots: Vec<PathBuf> = self
            .roots()
            .iter()
            .filter_map(|root| crate::system::fs::resolved(root).ok())
            .collect();
        let is_other = |word: &str| {
            let word = slashed(word.trim_matches(['"', '\'']));
            let Some(at) = word.find(&format!("/{STATE_FOLDER}/")) else {
                return false;
            };
            let records = &word[..at + 1 + STATE_FOLDER.len()];
            absolute(&word)
                && !word.contains(['$', '`', '~', '"', '\''])
                && !word.contains("..")
                && crate::system::fs::resolved(Path::new(records))
                    .is_ok_and(|to| !roots.contains(&to))
        };
        told.split_inclusive(|c: char| c.is_whitespace() || ";&|()<>".contains(c))
            .map(|piece| {
                let word =
                    piece.trim_end_matches(|c: char| c.is_whitespace() || ";&|()<>".contains(c));
                if is_other(word) {
                    &piece[word.len()..]
                } else {
                    piece
                }
            })
            .collect()
    }

    /// Whether a command takes the records away with a folder they are in, by that folder's name or
    /// by a pattern: a folder with a name of its own is easily one of several a command clears. The
    /// folder the whole project is in is not looked at.
    fn takes_records(&self, cmd: &str) -> bool {
        let Some(elsewhere) = &self.elsewhere else {
            return false;
        };
        let ws = crate::project::paths::resolved_as_far(self.site.workspace());
        taken(cmd, &elsewhere.records(&self.base()))
            .iter()
            .filter_map(|(from, path)| self.canon_lexical(&called_from(from, path)?))
            .any(|path| {
                let (Some(dir), Some(named)) = (path.parent(), path.file_name()) else {
                    return false;
                };
                elsewhere.roots.iter().any(|root| {
                    let below = Path::new(root).strip_prefix(dir).ok();
                    let next = below.and_then(|below| below.components().next());
                    next.is_some_and(|next| {
                        let next = next.as_os_str();
                        glob(&named.to_string_lossy(), &next.to_string_lossy())
                            && !ws.starts_with(dir.join(next))
                    })
                })
            })
    }

    /// Whether a command touches the plan-room marker or its exit, or deletes the state folder.
    #[must_use]
    pub fn plan_room_targeted(&self, cmd: &str) -> bool {
        let told = self.told(cmd);
        let normalized = normalize(&told);
        if PLAN_ROOM.is_match(&normalized) || PLAN_EXIT.is_match(&normalized) {
            return true;
        }
        if DELETE_VERB.is_match(&normalized)
            && (self.deletes_state(&normalized) || self.takes_records(cmd))
        {
            return true;
        }
        if !self.in_state_dir(&normalized) {
            return false;
        }
        let over_records = |open: &str| normalized.contains(&format!("{STATE_FOLDER}/{open}"));
        if ["plan-*", "plan-?", "plan-[", "plan-{"]
            .iter()
            .any(|g| normalized.contains(g))
            || over_records("*")
            || over_records(".*")
        {
            return true;
        }
        self.run_rel().is_some_and(|rel| {
            normalized.contains(&format!("{rel}/*")) || normalized.contains(&format!("{rel}/?"))
        })
    }

    /// Whether a word of the normalized command names the state folder or a control folder.
    fn deletes_state(&self, normalized: &str) -> bool {
        let roots = self.roots();
        let words: String = normalized
            .chars()
            .map(|c| if ";|&()<>".contains(c) { '\n' } else { c })
            .collect();
        words
            .split_whitespace()
            .flat_map(|cand| self.readings(cand))
            .filter_map(|cand| self.canon(&cand))
            .any(|canon| roots.contains(&canon) || self.control_dir_hit(&canon))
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
            let header = pattern(r"^\*\*\* (Add|Update|Delete) File:|^\*\*\* Move to:");
            return Ok(cmd.lines().filter(|l| header.is_match(l)).any(pred));
        }
        let input = crate::host::hosts::field(self.host, "IN_TOOL_INPUT")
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
        if only_reads_files(tool) {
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
        if self.question_tool(tool) || tool == "Task" || only_reads_files(tool) {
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
    fn restricted_places(&self, mode: &str) -> Option<Vec<PathBuf>> {
        let mut out = Vec::new();
        let keys: &[&str] = match mode {
            "wrapup" => &[
                "receipts",
                "punch-list",
                "shift-gates",
                "shift-items",
                "parking-lot",
                "parked",
                "snag-log",
                "snags",
                "shift-log",
            ],
            "plan" => {
                let place = self
                    .site
                    .path("staging")
                    .or_else(|| self.site.path("drafting-table"))?;
                out.push(self.canon_or_raw(&place));
                if let Some(plans) = crate::planning::plans::root(self.site) {
                    out.push(self.canon_or_raw(&plans));
                }
                &["plan-record", "parking-lot", "parked", "snag-log", "snags"]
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

    fn canon_or_raw(&self, p: &Path) -> PathBuf {
        self.canon(&p.display().to_string())
            .unwrap_or_else(|| p.to_path_buf())
    }

    fn outside(&self, target: &str, places: &[PathBuf]) -> bool {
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
        if canon.is_link() {
            return true;
        }
        !places.iter().any(|place| canon.starts_with(place))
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
        if !crate::host::hook_io::listed(self.host, "WRITE_TOOLS", tool) {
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
        "sign-asks" => "sign-asks",
        "shift-policy.json" => "shift-policy",
        "shift-defaults.json" => "shift-defaults",
        CONTRACT_FILE | GATES_FILE | ONE_FILE_LIST => "punch-list",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::paths::lex_abs;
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
