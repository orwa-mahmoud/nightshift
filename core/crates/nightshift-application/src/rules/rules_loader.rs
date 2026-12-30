//! The effective rules a caller reads: the team's `rules.json`, the member settings the shift
//! selected, or a start names, laid over it, and the shift's own `rules.json` over both. A read whose
//! elevation patterns are usable is copied into the shift folder by Start and while the shift is
//! armed; a read that fails then falls back to that copy and says so once. A strict read, the one
//! Start makes, never takes the copy. With no shift at work nothing is written, nor for a start that
//! has not begun.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};

use nightshift_domain::layout::{
    layout_version, shift_dir, Row as LayoutRow, RowKind, LAYOUT_VERSION,
};
use nightshift_domain::punch::digest;
use nightshift_domain::rules::{overlay, scan, Kind, Row};
use nightshift_domain::secret_text;
use nightshift_domain::state_kind::StateKind;

use crate::project::site::Site;
use crate::project::state_dir::{is_plain_file, kind};
use crate::record::records;
use crate::shift::shift_log;

const LAST: &str = "last-rules.json";
const LAST_MEMBER: &str = "last-rules-member.json";
pub const LAST_SHIFT: &str = "last-rules-shift.json";
const NOTED: &str = "last-rules-noted";
/// Every file the loader keeps beside a shift at work, written again whenever the rules are read.
pub const COPIES: [&str; 4] = [LAST, LAST_MEMBER, LAST_SHIFT, NOTED];

/// How a read treats a file that fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strictness {
    /// While a shift is armed, fall back to the last rules that read.
    Lenient,
    /// Fail on any problem: the read Start makes.
    Strict,
}

/// What else a fallback reports beside its shift-log line: the parked notice.
pub trait Notice {
    /// Park `message` as a notice for the owner.
    fn park(&self, site: &Site, message: &str);
}

/// A notice port that parks nothing, for callers that only read.
pub struct NoNotice;

impl Notice for NoNotice {
    fn park(&self, _: &Site, _: &str) {}
}

/// The effective rules, as rows the narrowest layer answers first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rules {
    pub rows: Vec<Row>,
}

impl Rules {
    fn row(&self, p1: &str, p2: &str, p3: &str) -> Option<&Row> {
        self.rows
            .iter()
            .find(|r| r.p1 == p1 && r.p2 == p2 && r.p3 == p3)
    }

    fn array(&self, p1: &str, p2: &str) -> String {
        let values: Vec<&str> = self
            .rows
            .iter()
            .filter(|r| r.p1 == p1 && r.p2 == p2 && !r.p3.is_empty())
            .filter(|r| matches!(r.kind, Kind::String | Kind::Number | Kind::Bool))
            .map(|r| r.value.as_str())
            .collect();
        format!("[{}]", values.join(","))
    }

    /// One field of a settings block: its text, `null`, compact JSON for an array or a list
    /// value; `None` when absent.
    #[must_use]
    pub fn get_in(&self, block: &str, key: &str) -> Option<String> {
        let row = self.row(block, key, "")?;
        Some(match row.kind {
            Kind::String | Kind::Number | Kind::Bool => json_text(&row.value),
            Kind::Null => "null".to_owned(),
            Kind::Array => self.array(block, key),
            Kind::Json => row.value.clone(),
            Kind::Object => return None,
        })
    }

    /// A top-level scalar as text; `None` when absent or not a scalar.
    #[must_use]
    pub fn get_scalar(&self, key: &str) -> Option<String> {
        let row = self.row(key, "", "")?;
        matches!(row.kind, Kind::String | Kind::Number | Kind::Bool).then(|| json_text(&row.value))
    }
}

/// A JSON string decoded; any other scalar as written.
#[must_use]
pub fn json_text(value: &str) -> String {
    if value.starts_with('"') {
        serde_json::from_str::<String>(value).unwrap_or_else(|_| value.trim_matches('"').to_owned())
    } else {
        value.to_owned()
    }
}

/// Whether `grep -E` accepts the pattern: the engine the guards match with. Rules are read many
/// times in one command, and each pattern is asked about once.
fn valid_ere(pattern: &str) -> bool {
    static ASKED: LazyLock<Mutex<BTreeMap<String, bool>>> = LazyLock::new(Mutex::default);
    let asked = || ASKED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(valid) = asked().get(pattern) {
        return *valid;
    }
    let valid = grep_accepts(pattern);
    asked().insert(pattern.to_owned(), valid);
    valid
}

fn grep_accepts(pattern: &str) -> bool {
    crate::rules::elevation::matches(pattern, &[]).is_some()
}

/// The settings of the guards that are one text each, and whether that text is a pattern.
const GUARDS: [(&str, bool); 4] = [
    ("forbiddenCommands", true),
    ("neverCommitPatterns", true),
    ("protectedDirs", false),
    ("expectedEmail", false),
];

/// What is said of the setting `name`, a list where one text is read.
fn not_one_text(name: &str) -> String {
    format!("{name} is not one text in quotes; write several as \"first|second\"")
}

/// What keeps the owner's own words for a secret in `row` from being used.
fn secret_problem(row: &Row) -> Option<String> {
    if row.kind != Kind::String {
        return Some(not_one_text(&row.p1));
    }
    let why = secret_text::pattern_ok(&json_text(&row.value)).err()?;
    Some(format!("{} {why}", row.p1))
}

/// What keeps a guard from working with its setting in `rows`: a pattern `grep` does not take, or a
/// list where one text is read, which would leave the guard off.
pub(crate) fn pattern_problem(rows: &[Row]) -> Option<String> {
    rows.iter().find_map(|row| {
        if (row.p1 == secret_text::ALSO || row.p1 == secret_text::NEVER)
            && row.p2.is_empty()
            && row.p3.is_empty()
        {
            return secret_problem(row);
        }
        let of_a_category = row.p1 == "elevation" && row.p3 == "pattern";
        let guard = GUARDS
            .iter()
            .find(|(name, _)| row.p1 == *name && row.p2.is_empty());
        let (name, is_pattern) = match guard {
            Some((name, is_pattern)) => ((*name).to_owned(), *is_pattern),
            None if of_a_category => (format!("elevation.{}.pattern", row.p2), true),
            None => return None,
        };
        if row.kind != Kind::String {
            return guard.map(|_| not_one_text(&name));
        }
        let pattern = json_text(&row.value);
        if !is_pattern || pattern.is_empty() || valid_ere(&pattern) {
            return None;
        }
        Some(
            crate::rules::elevation::unchecked()
                .unwrap_or_else(|| format!("{name} is not a valid extended regular expression")),
        )
    })
}

/// The rows of one rules file, read strictly.
///
/// # Errors
/// The file cannot be read, or the reason it is not the accepted shape.
pub fn ingest(path: &Path) -> Result<Vec<Row>, String> {
    let text = fs::read_to_string(path).map_err(|_| "rules.json cannot be read".to_owned())?;
    scan(&text).map_err(str::to_owned)
}

/// The rows of one of `site`'s rules files. A project on an earlier layout still names some settings
/// as that version did, until it is moved.
fn ingest_of(site: &Site, path: &Path) -> Result<Vec<Row>, String> {
    let version = layout_version(site.state());
    let renamed_since = |r: &LayoutRow| r.kind == RowKind::Field && r.since > version;
    if kind(site.workspace()) == StateKind::Legacy && site.table().rows().iter().any(renamed_since)
    {
        let current = fs::read_to_string(path)
            .ok()
            .and_then(|text| crate::record::migrate::current_rules(site.table().rows(), &text));
        if let Some(text) = current {
            return scan(&text).map_err(str::to_owned);
        }
    }
    ingest(path)
}

/// The rows of the project's own rules file; none when there is no such file.
///
/// # Errors
/// As [`ingest`].
pub(crate) fn project_rows(site: &Site) -> Result<Vec<Row>, String> {
    site.path("rules")
        .filter(|file| file.holds_file())
        .map_or_else(|| Ok(Vec::new()), |file| ingest_of(site, &file))
}

fn relative_name(site: &Site, path: &Path) -> String {
    path.strip_prefix(site.state().root())
        .map_or_else(|_| path.display().to_string(), |p| p.display().to_string())
}

/// The shift this read is for, when the layout keeps shifts and one is selected: an item's agent reads
/// the rules of the shift it works for.
fn the_shift(site: &Site) -> Option<String> {
    if !site.keeps_shifts() {
        return None;
    }
    site.parent_shift().or_else(|| site.selected_shift())
}

/// Where the selected shift keeps its own rules, whether or not it has written any: a plan that
/// still waits keeps them in its folder, which Start moves into the shift. `None` when the layout
/// keeps no shifts or none is selected.
#[must_use]
pub fn shift_file_path(site: &Site) -> Option<PathBuf> {
    let run = the_shift(site)?;
    let rules = site.table().path_at(LAYOUT_VERSION, "rules")?;
    if let Some(folder) = site.waiting_plan() {
        return Some(folder.join(rules));
    }
    let dir = shift_dir(site.state(), &run)?;
    Some(site.state().root().join(dir).join(rules))
}

/// The shift's own rules file over `shared`, when it keeps one. A plan that still waits keeps one
/// that the strict read refuses, one that cannot be read or has a [`pattern_problem`], out of what is
/// read before it moves: Start refuses that file once the plan has moved.
fn run_file(site: &Site, shared: &Path) -> Option<PathBuf> {
    if site.path("rules").as_deref() != Some(shared) {
        return None;
    }
    shift_file_path(site)
        .filter(|file| is_plain_file(file))
        .filter(|file| {
            site.waiting_plan().is_none()
                || ingest(file).is_ok_and(|rows| pattern_problem(&rows).is_none())
        })
}

fn member_file(site: &Site, shared: &Path) -> Result<Option<PathBuf>, String> {
    if site.path("rules").as_deref() != Some(shared) {
        return Ok(None);
    }
    selected_member(site)
}

/// The member settings the shift this read is for selects: those the start names, else those on
/// record for it.
pub(crate) fn member_name(site: &Site) -> Option<String> {
    let run = the_shift(site)?;
    let recorded = || {
        let record = site.for_shift(&run).path("member-settings")?;
        is_plain_file(&record)
            .then(|| records::first_line(&record))
            .flatten()
    };
    let named = site.start().filter(|n| !n.is_empty()).map(str::to_owned);
    named.or_else(recorded).filter(|n| !n.is_empty())
}

/// The file of the member settings [`member_name`] names.
///
/// # Errors
/// The settings are not there.
pub(crate) fn selected_member(site: &Site) -> Result<Option<PathBuf>, String> {
    let (Some(run), Some(name)) = (the_shift(site), member_name(site)) else {
        return Ok(None);
    };
    let Some(dir) = site.path("settings") else {
        return Ok(None);
    };
    let file = dir.join(format!("{name}.json"));
    if !is_plain_file(&file) {
        return Err(format!(
            "settings/{name}.json is selected for shift {run} but is not there"
        ));
    }
    Ok(Some(file))
}

/// The rules files this site reads, the narrowest first: the shift's own, the member settings it
/// selected, the shared one.
///
/// # Errors
/// The member settings the shift selected are not there.
pub fn layers(site: &Site) -> Result<Vec<PathBuf>, String> {
    let Some(shared) = site.path("rules") else {
        return Ok(Vec::new());
    };
    let member = member_file(site, &shared)?;
    Ok([run_file(site, &shared), member, Some(shared)]
        .into_iter()
        .flatten()
        .filter(|f| f.holds_file())
        .collect())
}

/// The rules files a shift worked by, as its folder kept them.
pub struct Kept {
    /// The shift's own, when it had any.
    pub own: Option<PathBuf>,
    /// The member settings it selected.
    pub member: Option<PathBuf>,
    /// The project's as they last read while it ran; `None` once the shift is filed, which leaves
    /// that copy behind.
    pub project: Option<PathBuf>,
}

/// The rules the shift whose folder is `dir` worked by, for one that is done or filed.
#[must_use]
pub fn kept(site: &Site, dir: &Path) -> Kept {
    let runtime = dir.join(nightshift_domain::layout::RUNTIME_FOLDER);
    let copy = |name: &str| Some(runtime.join(name)).filter(|f| is_plain_file(f));
    let beside = || {
        let rules = site.table().path_at(LAYOUT_VERSION, "rules")?;
        Some(dir.join(rules)).filter(|f| is_plain_file(f))
    };
    Kept {
        own: copy(LAST_SHIFT).or_else(beside),
        member: copy(LAST_MEMBER),
        project: copy(LAST),
    }
}

/// The shift folder that keeps the last rules that read: the armed marker's `run/` folder, for the
/// shared rules file.
fn copy_dir(site: &Site, shared: &Path) -> Option<PathBuf> {
    if site.path("rules").as_deref() != Some(shared) {
        return None;
    }
    let armed = site.path("armed")?;
    let dir = armed.parent()?.to_path_buf();
    let is_run_dir = dir
        .file_name()
        .is_some_and(|n| n == nightshift_domain::layout::RUNTIME_FOLDER);
    (is_run_dir && fs::symlink_metadata(&dir).is_ok_and(|m| m.file_type().is_dir())).then_some(dir)
}

fn copy_if_changed(src: &Path, dest: &Path) -> bool {
    if !is_plain_file(src) {
        return false;
    }
    if dest.is_link() {
        if let Err(e) = crate::system::write::drop_path(dest) {
            eprintln!("ns: the link at {} was not removed: {e}", dest.display());
            return false;
        }
    } else if fs::read(src)
        .ok()
        .zip(fs::read(dest).ok())
        .is_some_and(|(a, b)| a == b)
    {
        return true;
    }
    let tmp = dest.with_extension(format!("tmp.{}", crate::system::env::process_id()));
    fs::copy(src, &tmp)
        .and_then(|_| fs::rename(&tmp, dest))
        .is_ok()
}

/// Remove a kept copy that no longer applies; one already gone is fine.
fn forget(path: &Path) {
    if let Err(e) = crate::system::write::drop_path(path) {
        eprintln!("ns: the stale copy {} was not removed: {e}", path.display());
    }
}

fn remember(site: &Site, shared: &Path, member: Option<&Path>, run: Option<&Path>) {
    if crate::system::env::var("NS_RULES_NO_COPY").as_deref() == Ok("1") {
        return;
    }
    let Some(dir) = copy_dir(site, shared) else {
        return;
    };
    if !copy_if_changed(shared, &dir.join(LAST)) {
        return;
    }
    for (layer, name) in [(member, LAST_MEMBER), (run, LAST_SHIFT)] {
        match layer {
            Some(file) => {
                if !copy_if_changed(file, &dir.join(name)) {
                    return;
                }
            }
            None => forget(&dir.join(name)),
        }
    }
    // Another program can hold these very rules for broken, one without a working `grep` for example.
    // What it told the owner stays told until the rules change.
    let told = fs::read_to_string(dir.join(NOTED)).ok();
    if told.is_some_and(|rules| rules != held(site, shared)) {
        forget(&dir.join(NOTED));
    }
}

/// What the rules files hold now, as one digest: the project's, the member settings' and the shift's
/// own. One that cannot be read counts as empty.
fn held(site: &Site, shared: &Path) -> String {
    let layers = [
        Some(shared.to_path_buf()),
        member_file(site, shared).ok().flatten(),
        run_file(site, shared),
    ];
    let texts = layers.map(|file| file.and_then(|f| fs::read(f).ok()).unwrap_or_default());
    digest(&texts.map(|text| nightshift_domain::digest::sha256_hex(&text)))
}

/// Tell the owner once that the project's rules at `shared` cannot be read, so a shift that keeps
/// the settings it started with learns of no new ban.
pub(crate) fn bans_unread(site: &Site, shared: &Path, reason: &str) {
    if let Some(dir) = copy_dir(site, shared).filter(|_| site.is_live()) {
        let keeps = "the settings it started with";
        note_once(
            site,
            shared,
            &dir,
            (reason, keeps),
            &crate::record::decisions::ParkNotice,
        );
    }
}

/// The project's rules at `shared` read again: a later failure is told about anew.
pub(crate) fn reads_again(site: &Site, shared: &Path) {
    if let Some(noted) = copy_dir(site, shared).map(|dir| dir.join(NOTED)) {
        if noted.holds_file() {
            forget(&noted);
        }
    }
}

/// Tell the owner once why the rules cannot be read, and what the shift goes on with.
fn note_once(
    site: &Site,
    shared: &Path,
    dir: &Path,
    (reason, keeps): (&str, &str),
    notice: &dyn Notice,
) {
    let marker = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dir.join(NOTED));
    let Ok(mut marker) = marker else {
        return;
    };
    if let Err(e) = marker.write_all(held(site, shared).as_bytes()) {
        eprintln!("ns: which rules the notice is about was not kept: {e}");
    }
    drop(marker);
    let cleaned: String = reason.chars().filter(|c| !c.is_control()).collect();
    let reason = if cleaned.is_empty() {
        "unreadable"
    } else {
        cleaned.as_str()
    };
    if let Err(e) = shift_log::append(
        site,
        &format!("rules.json could not be read ({reason}); the shift keeps {keeps}"),
    ) {
        eprintln!("ns: the shift log was not written: {e}");
    }
    notice.park(
        site,
        &format!(
            "rules.json broke ({reason}). The shift keeps enforcing {keeps} until the file is fixed."
        ),
    );
}

fn use_last(site: &Site, shared: &Path, reason: &str, notice: &dyn Notice) -> Option<Rules> {
    if crate::rules::freeze::held(site) {
        return None;
    }
    let dir = copy_dir(site, shared)?;
    if !site.is_live() || !is_plain_file(&dir.join(LAST)) {
        return None;
    }
    let base = ingest_of(site, &dir.join(LAST)).ok()?;
    let mut layers = Vec::new();
    for layer in [LAST_MEMBER, LAST_SHIFT] {
        let file = dir.join(layer);
        if is_plain_file(&file) {
            layers.push(ingest_of(site, &file).ok()?);
        }
    }
    let over = |base: Vec<Row>| {
        layers
            .iter()
            .fold(base, |rows, layer| overlay(layer, &rows))
    };
    let mut rows = over(base.clone());
    if let Some(of_profile) = crate::rules::profile::rule_rows(site, &rows, &base) {
        rows = over(overlay(&of_profile, &base));
    }
    let keeps = "the last rules that read correctly";
    note_once(site, shared, &dir, (reason, keeps), notice);
    Some(Rules { rows })
}

fn keep_or_fail(
    site: &Site,
    shared: &Path,
    reason: String,
    strictness: Strictness,
    notice: &dyn Notice,
) -> Result<Rules, String> {
    if strictness == Strictness::Lenient {
        if let Some(rules) = use_last(site, shared, &reason, notice) {
            return Ok(rules);
        }
    }
    Err(reason)
}

/// The rules in force for the site's shift, as work under way reads them: a file that fails is
/// parked as a notice, and an armed shift goes on with the last rules that read. `None` without a
/// rules file, or while none can be read.
#[must_use]
pub fn in_force(site: &Site) -> Option<Rules> {
    site.path("rules").filter(|r| r.holds_file())?;
    load(
        site,
        Strictness::Lenient,
        &crate::record::decisions::ParkNotice,
    )
    .ok()
}

/// Read the effective rules of `site`; for a shift at work or being started, a copy of the layers
/// that read is kept for a later fallback.
///
/// # Errors
/// The reason the rules cannot be read, when no fallback applies.
pub fn load(site: &Site, strictness: Strictness, notice: &dyn Notice) -> Result<Rules, String> {
    load_as(site, strictness, notice, true)
}

/// Read the effective rules of `site` and write nothing: for a preview that must change nothing.
///
/// # Errors
/// As [`load`].
pub fn load_read_only(
    site: &Site,
    strictness: Strictness,
    notice: &dyn Notice,
) -> Result<Rules, String> {
    load_as(site, strictness, notice, false)
}

/// The rules in force beneath the shift's own file: the project's, the member settings and the
/// profile. Used when a shift copies the settings it starts with.
///
/// # Errors
/// As [`load`].
pub fn load_without_own(
    site: &Site,
    strictness: Strictness,
    notice: &dyn Notice,
) -> Result<Rules, String> {
    load_as_own(site, strictness, notice, false, false)
}

fn load_as(
    site: &Site,
    strictness: Strictness,
    notice: &dyn Notice,
    keep: bool,
) -> Result<Rules, String> {
    load_as_own(site, strictness, notice, keep, true)
}

fn load_as_own(
    site: &Site,
    strictness: Strictness,
    notice: &dyn Notice,
    keep: bool,
    own: bool,
) -> Result<Rules, String> {
    if own {
        if let Some(rows) = crate::rules::freeze::in_force_rows(site, strictness, keep)? {
            return Ok(Rules { rows });
        }
    }
    let Some(shared) = site.path("rules") else {
        return Err("missing".to_owned());
    };
    if !shared.holds_file() {
        return keep_or_fail(site, &shared, "missing".to_owned(), strictness, notice);
    }
    let run = own.then(|| run_file(site, &shared)).flatten();
    let member = match member_file(site, &shared) {
        Ok(member) => member,
        Err(reason) => return keep_or_fail(site, &shared, reason, strictness, notice),
    };
    let rows = match ingest_of(site, &shared) {
        Ok(rows) => rows,
        Err(reason) => return keep_or_fail(site, &shared, reason, strictness, notice),
    };
    let pattern_err = pattern_problem(&rows);
    let layers = [member.as_deref(), run.as_deref()];
    let layered = layered(site, rows, pattern_err, layers);
    let (rows, pattern_err) =
        match layered.and_then(|(all, err)| with_profile(site, all, err, layers)) {
            Ok(layered) => layered,
            Err(reason) => return keep_or_fail(site, &shared, reason, strictness, notice),
        };
    if let Some(problem) = pattern_err {
        if strictness == Strictness::Strict {
            return Err(problem);
        }
        if let Some(last) = use_last(site, &shared, &problem, notice) {
            return Ok(last);
        }
        return Ok(Rules { rows });
    }
    if keep && site.start().is_none() && (strictness == Strictness::Strict || site.is_live()) {
        remember(site, &shared, member.as_deref(), run.as_deref());
    }
    Ok(Rules { rows })
}

/// `rows`, the rules laid in their layers, with what the profile they choose sets laid
/// over the shared rules beneath the member settings and the shift's own rules, so a rule either
/// of those states for itself still answers first.
fn with_profile(
    site: &Site,
    rows: Vec<Row>,
    pattern_err: Option<String>,
    layers: [Option<&Path>; 2],
) -> Result<(Vec<Row>, Option<String>), String> {
    let Some(shared) = site.path("rules") else {
        return Ok((rows, pattern_err));
    };
    let base = ingest_of(site, &shared)?;
    let Some(of_profile) = crate::rules::profile::rule_rows(site, &rows, &base) else {
        return Ok((rows, pattern_err));
    };
    let pattern_err = pattern_err
        .or_else(|| pattern_problem(&of_profile).map(|p| format!("with the profile: {p}")));
    layered(site, overlay(&of_profile, &base), pattern_err, layers)
}

/// The member settings and the shift's rules laid over `rows`; the first [`pattern_problem`].
fn layered(
    site: &Site,
    mut rows: Vec<Row>,
    mut pattern_err: Option<String>,
    layers: [Option<&Path>; 2],
) -> Result<(Vec<Row>, Option<String>), String> {
    for layer in layers.into_iter().flatten() {
        let name = relative_name(site, layer);
        let layer_rows = ingest_of(site, layer).map_err(|reason| format!("{name}: {reason}"))?;
        if pattern_err.is_none() {
            pattern_err = pattern_problem(&layer_rows).map(|p| format!("{name}: {p}"));
        }
        rows = overlay(&layer_rows, &rows);
    }
    Ok((rows, pattern_err))
}
