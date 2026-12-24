//! The guard's command rules, from the owner's rules file: forbidden commands, protected
//! directories, the expected author identity and never-commit patterns (both checked against the
//! commit git would actually make), the elevation categories with their exact-plan allowances, and
//! the tool-deny list. Each pattern is matched with `grep -E`, as every guard matches it.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::LazyLock;

use nightshift_domain::hardhat_text as text;
use regex::Regex;

use crate::elevation;
use crate::git::{PLAIN, PLAIN_DIFF};
use crate::site::Site;

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a fixed pattern compiles")
}

static GIT_WORD: LazyLock<Regex> = LazyLock::new(|| re(r"(^|[^[:alnum:]_-])git([^[:alnum:]]|$)"));
static GIT_DIR_OPTS: LazyLock<Regex> = LazyLock::new(|| re(r"--git-dir|--work-tree"));
static AUTHOR_OVERRIDE: LazyLock<Regex> =
    LazyLock::new(|| re(r"-c[[:space:]]*user\.email=|--author|GIT_(AUTHOR|COMMITTER)_EMAIL="));
static GIT_C: LazyLock<Regex> =
    LazyLock::new(|| re(r#"^.*git[[:space:]]+-C[[:space:]]+['"]?([^'"[:space:];&|]+).*$"#));
static CD_AND: LazyLock<Regex> = LazyLock::new(|| {
    re(r#"^[[:space:]]*cd[[:space:]]+['"]?([^'"[:space:];&|]+)['"]?[[:space:]]*&&.*$"#)
});

/// The owner's settings the command guards read, each a session override or the rules file's.
pub struct Knobs {
    pub protected_dirs: String,
    pub expected_email: String,
    pub never_commit: String,
    pub forbidden: String,
}

impl Knobs {
    #[must_use]
    pub fn read(site: &Site) -> Self {
        let rule = |k: &str, e: &str| crate::shift_end::rule(site, k, e);
        Self {
            protected_dirs: rule("protectedDirs", "NIGHTSHIFT_PROTECTED_DIRS"),
            expected_email: rule("expectedEmail", "NIGHTSHIFT_EXPECTED_EMAIL"),
            never_commit: rule("neverCommitPatterns", "NIGHTSHIFT_NEVER_COMMIT_PATTERNS"),
            forbidden: rule("forbiddenCommands", "NIGHTSHIFT_FORBIDDEN_COMMANDS"),
        }
    }
}

/// Whether `pattern` is one `grep -E` accepts.
fn valid_ere(pattern: &str) -> bool {
    elevation::matches(pattern, &[]).is_some()
}

/// The refusal of a command while the pattern of `setting`, kept in `place`, cannot be used.
fn pattern_refused(setting: &str, place: &str) -> String {
    elevation::unchecked().map_or_else(
        || format!("BLOCKED: {setting} is not a valid extended regular expression, so the guard it configures cannot run. Fix the pattern in {place}."),
        |why| format!("BLOCKED: {why}, so the guards cannot run."),
    )
}

/// Whether `pattern` matches `subject` the way `grep -E` (or `grep -iE`) matches a text of
/// several lines: on any of its lines.
fn ere_match(pattern: &str, subject: &str, insensitive: bool) -> bool {
    let lines: Vec<String> = subject.split('\n').map(str::to_owned).collect();
    elevation::matches_case(pattern, &lines, insensitive).is_some_and(|h| h.iter().any(|x| *x))
}

fn git_verb(cmd: &str, verb: &str) -> bool {
    GIT_WORD.is_match(cmd)
        && Regex::new(&format!(r"(^|[^[:alnum:]_-]){verb}([^[:alnum:]]|$)"))
            .is_ok_and(|r| r.is_match(cmd))
}

fn git_top(dir: &Path) -> Option<PathBuf> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "--show-toplevel"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| PathBuf::from(String::from_utf8_lossy(&out.stdout).trim_end_matches('\n')))
}

/// The repository a command names with `git -C` or a leading `cd … &&`: `Ok(Some)`, `Ok(None)`
/// when it names none, `Err` when the named folder is no repository.
fn target_repo(cmd: &str, base: &str) -> Result<Option<PathBuf>, ()> {
    let named = GIT_C
        .captures(cmd)
        .or_else(|| CD_AND.captures(cmd))
        .map(|c| c[1].to_owned());
    let Some(d) = named else {
        return Ok(None);
    };
    let d = if d.starts_with('/') {
        d
    } else {
        format!("{base}/{d}")
    };
    git_top(Path::new(&d)).map(Some).ok_or(())
}

/// The repository the project's work lands in: the payload folder's, the workspace's, else the
/// one repository among its folders.
fn repo_root(workspace: &Path, cwd: &str) -> Option<PathBuf> {
    for d in [Some(cwd), Some(&*workspace.to_string_lossy())]
        .into_iter()
        .flatten()
    {
        if d.is_empty() {
            continue;
        }
        if let Some(top) = git_top(Path::new(d)) {
            return Some(top);
        }
    }
    let mut found: Option<PathBuf> = None;
    for entry in fs::read_dir(workspace).ok()?.filter_map(Result::ok) {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || !entry.path().is_dir() {
            continue;
        }
        let Some(top) = git_top(&entry.path()) else {
            continue;
        };
        match &found {
            Some(f) if *f != top => return None,
            _ => found = Some(top),
        }
    }
    found
}

/// The repository a git write lands in, or the refusal that names why it cannot be told.
fn resolve_repo(
    site: &Site,
    cmd: &str,
    cwd: &str,
    verb: &str,
    guards: &str,
) -> Result<PathBuf, String> {
    let ws = site.workspace().to_path_buf();
    let base = if cwd.is_empty() {
        ws.display().to_string()
    } else {
        cwd.to_owned()
    };
    let cannot = format!("BLOCKED: cannot tell which Git repository this {verb} targets, so the {guards} cannot run. Run {} from inside the repository.", if verb == "commit" { "the commit" } else { "it" });
    match target_repo(cmd, &base) {
        Ok(Some(r)) => Ok(r),
        Err(()) => Err(cannot),
        Ok(None) => repo_root(&ws, cwd)
            .or_else(|| {
                let target = crate::work_target::work_target(site).ok()?;
                crate::git::toplevel(&target).map(|_| target)
            })
            .ok_or(cannot),
    }
}

/// How a git add or commit stages, read from its words after the verb.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Form {
    Index,
    All,
    Tracked,
    Include,
    Only,
}

/// How a git add or commit stages, and the paths it names, from its words after the verb.
/// `None` for a form the guard cannot follow (an amend, an interactive add, an unknown option).
fn read_form<'c>(cmd: &'c str, verb: &str) -> Option<(Form, Vec<&'c str>)> {
    let words: Vec<&str> = cmd
        .split_whitespace()
        .skip_while(|w| *w != verb)
        .skip(1)
        .collect();
    let (mut form, mut paths, mut rest, mut skip) = (Form::Index, Vec::new(), false, false);
    for w in words {
        if skip {
            skip = false;
            continue;
        }
        if rest {
            if w != "MSG" {
                paths.push(w);
            }
            continue;
        }
        match read_word(w, verb)? {
            Word::Rest => rest = true,
            Word::Value => skip = true,
            Word::Form(f) => form = f,
            Word::Inert => {}
            Word::Path => paths.push(w),
        }
    }
    Some((form, paths))
}

/// What one word of a git add or commit is to the guard.
enum Word {
    /// `--`: every word after it is a path.
    Rest,
    /// An option whose value is the next word.
    Value,
    /// An option that sets how the command stages.
    Form(Form),
    /// An option that changes nothing the guard follows.
    Inert,
    /// A path.
    Path,
}

/// One word after the verb of a git add or commit. `None` for a form the guard cannot follow.
fn read_word(w: &str, verb: &str) -> Option<Word> {
    Some(match w {
        "--" => Word::Rest,
        "--all" | "-A" => Word::Form(if verb == "add" {
            Form::All
        } else {
            Form::Tracked
        }),
        "--update" | "-u" => Word::Form(Form::Tracked),
        "--include" | "-i" if verb == "commit" => Word::Form(Form::Include),
        "--only" | "-o" if verb == "commit" => Word::Form(Form::Only),
        "-m" | "--message" | "--file" | "--author" | "--date" | "--cleanup" => Word::Value,
        // An add takes these as no form of its own.
        "--include"
        | "-i"
        | "--only"
        | "-o"
        | "MSG"
        | "--allow-empty"
        | "--allow-empty-message"
        | "--no-verify"
        | "--no-edit"
        | "--quiet"
        | "--signoff"
        | "-q"
        | "-s"
        | "-n"
        | "--no-gpg-sign"
        | "--porcelain"
        | "--verbose"
        | "-v"
        | "--force"
        | "-f"
        | "--ignore-missing"
        | "--refresh" => Word::Inert,
        w if ["--message=", "--file=", "--author=", "--date="]
            .iter()
            .any(|o| w.starts_with(o)) =>
        {
            Word::Inert
        }
        "--amend" | "--patch" | "-p" | "--interactive" | "--edit" | "-e" | "--fixup"
        | "--squash" | "--reuse-message" | "--reedit-message" => return None,
        w if w.starts_with("--chmod=") => return None,
        w if w.starts_with('-') => Word::Form(short_form(&w[1..], verb)?),
        _ => Word::Path,
    })
}

/// The form a bundle of short options after `-` sets. `None` for a bundle the guard cannot
/// follow.
fn short_form(letters: &str, verb: &str) -> Option<Form> {
    let alpha = !letters.is_empty() && letters.chars().all(|c| c.is_ascii_alphabetic());
    match (verb, alpha) {
        ("commit", true) if letters.contains('a') => Some(Form::Tracked),
        ("commit", true) if letters.contains('i') => Some(Form::Include),
        ("commit", true) if letters.contains('o') => Some(Form::Only),
        ("add", true) if letters.contains('A') => Some(Form::All),
        ("add", true) if letters.contains('u') => Some(Form::Tracked),
        _ => None,
    }
}

/// A throwaway index the prospective add or commit is staged into, removed when dropped.
struct Prospect {
    dir: PathBuf,
    repo: PathBuf,
}

impl Drop for Prospect {
    fn drop(&mut self) {
        if let Err(e) = fs::remove_dir_all(&self.dir) {
            eprintln!("nightshift: {} was not removed: {e}", self.dir.display());
        }
    }
}

impl Prospect {
    fn git(&self, args: &[&str]) -> Option<Vec<u8>> {
        let out = Command::new("git")
            .arg("-C")
            .arg(&self.repo)
            .args(PLAIN)
            .args(args)
            .env("GIT_INDEX_FILE", self.dir.join("index"))
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        out.status.success().then_some(out.stdout)
    }

    /// Stage what the command would stage into a copy of the index. `None` for a form the guard
    /// cannot follow (an amend, an interactive add, an option it does not know).
    fn prepare(repo: &Path, cmd: &str, verb: &str) -> Option<Self> {
        let dir = std::env::temp_dir().join(format!(
            "ns-git.{}.{}",
            std::process::id(),
            crate::ids::random_hex(8)
        ));
        fs::create_dir_all(&dir).ok()?;
        let p = Self {
            dir,
            repo: repo.to_path_buf(),
        };
        let git_dir = Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(["rev-parse", "--absolute-git-dir"])
            .stderr(Stdio::null())
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim_end_matches('\n')))?;
        let index = git_dir.join("index");
        if index.is_file() {
            fs::copy(&index, p.dir.join("index")).ok()?;
        }
        let before = p.git(&["ls-files", "--stage", "-z"]).unwrap_or_default();
        fs::write(p.dir.join("before"), before).ok()?;
        let (form, paths) = read_form(cmd, verb)?;
        let form = if verb == "commit" && !paths.is_empty() && form == Form::Index {
            Form::Only
        } else {
            form
        };
        let add = |extra: &[&str]| {
            let mut args = vec!["add"];
            args.extend_from_slice(extra);
            p.git(&args).map(|_| ())
        };
        let mut with_paths = vec!["--"];
        with_paths.extend(paths.iter().copied());
        match (verb, form) {
            ("add", Form::Index) | ("commit", Form::Include) => {
                if !paths.is_empty() {
                    add(&with_paths)?;
                }
            }
            ("add", Form::All) => add(&["-A"])?,
            ("add" | "commit", Form::Tracked) => add(&["-u"])?,
            ("commit", Form::Index) => {}
            ("commit", Form::Only) => {
                p.git(&["read-tree", "HEAD"])
                    .or_else(|| p.git(&["read-tree", "--empty"]))?;
                if !paths.is_empty() {
                    add(&with_paths)?;
                }
            }
            _ => return None,
        }
        Some(p)
    }

    /// The paths the staged change writes.
    fn paths(&self, verb: &str) -> Vec<String> {
        if verb == "add" {
            let read = |b: &[u8]| -> Vec<String> {
                String::from_utf8_lossy(b)
                    .split('\0')
                    .filter(|l| !l.is_empty())
                    .map(str::to_owned)
                    .collect()
            };
            let before = read(&fs::read(self.dir.join("before")).unwrap_or_default());
            let after = read(&self.git(&["ls-files", "--stage", "-z"]).unwrap_or_default());
            let path_of = |l: &str| l.split_once('\t').map_or(l, |(_, p)| p).to_owned();
            let after_paths: Vec<String> = after.iter().map(|l| path_of(l)).collect();
            let mut out: Vec<String> = after
                .iter()
                .filter(|l| !before.contains(l))
                .map(|l| path_of(l))
                .collect();
            out.extend(
                before
                    .iter()
                    .map(|l| path_of(l))
                    .filter(|p| !after_paths.contains(p)),
            );
            return out;
        }
        let names = self
            .git(&[
                "diff",
                "--cached",
                "--name-only",
                "-z",
                "--no-ext-diff",
                "HEAD",
            ])
            .or_else(|| self.git(&["diff", "--cached", "--name-only", "-z", "--no-ext-diff"]))
            .unwrap_or_default();
        String::from_utf8_lossy(&names)
            .split('\0')
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect()
    }

    /// The diff the staged commit would write.
    fn diff(&self) -> String {
        let staged = [PLAIN_DIFF.as_slice(), &["--cached"]].concat();
        let d = self
            .git(&[staged.as_slice(), &["HEAD"]].concat())
            .or_else(|| self.git(&staged))
            .unwrap_or_default();
        String::from_utf8_lossy(&d).into_owned()
    }
}

fn under_protected(path: &str, dirs: &str) -> Option<String> {
    let path = path.trim_start_matches("./");
    dirs.split([' ', '|'])
        .filter(|d| !d.is_empty())
        .find_map(|d| {
            let d = d.trim_start_matches("./");
            (path == d
                || path.starts_with(&format!("{d}/"))
                || path.ends_with(&format!("/{d}"))
                || path.contains(&format!("/{d}/")))
            .then(|| d.to_owned())
        })
}

fn protected_reason(
    site: &Site,
    k: &Knobs,
    cmd: &str,
    scrubbed: &str,
    cwd: &str,
) -> Option<String> {
    let is_write = ["add", "commit", "tag", "remote"]
        .iter()
        .any(|v| git_verb(scrubbed, v));
    if k.protected_dirs.is_empty() || !is_write {
        return None;
    }
    let verb = if git_verb(scrubbed, "commit") {
        "commit"
    } else if git_verb(scrubbed, "add") {
        "add"
    } else {
        // tag or remote: the protected names as words of the command.
        let tokens: Vec<&str> = scrubbed.split_whitespace().collect();
        for d in k.protected_dirs.split([' ', '|']).filter(|d| !d.is_empty()) {
            let hit = tokens.iter().any(|t| {
                *t == d
                    || t.starts_with(&format!("{d}/"))
                    || t.ends_with(&format!("/{d}"))
                    || t.contains(&format!("/{d}/"))
                    || t.ends_with(&format!("={d}"))
                    || t.contains(&format!("={d}/"))
            });
            if hit {
                return Some(format!("BLOCKED: never git add/commit/tag/remote inside '{d}' (a protected directory). Do not retry a rephrased form."));
            }
        }
        return None;
    };
    if GIT_DIR_OPTS.is_match(scrubbed) {
        return Some(format!("BLOCKED: --git-dir/--work-tree point this {verb} somewhere the protected-directory guard cannot verify. Run it from inside the repository instead."));
    }
    let repo = match resolve_repo(site, cmd, cwd, verb, "protected-directory guard") {
        Ok(r) => r,
        Err(m) => return Some(m),
    };
    let Some(prospect) = Prospect::prepare(&repo, scrubbed, verb) else {
        return Some(format!("BLOCKED: this {verb} uses a form the protected-directory guard cannot verify. Do not retry a rephrased form."));
    };
    prospect.paths(verb).iter().find_map(|p| under_protected(p, &k.protected_dirs)).map(|d| {
        format!("BLOCKED: never git add/commit/tag/remote inside '{d}' (a protected directory). Do not retry a rephrased form.")
    })
}

fn commit_reason(site: &Site, k: &Knobs, cmd: &str, scrubbed: &str, cwd: &str) -> Option<String> {
    if !git_verb(scrubbed, "commit") || (k.expected_email.is_empty() && k.never_commit.is_empty()) {
        return None;
    }
    if GIT_DIR_OPTS.is_match(scrubbed) {
        return Some("BLOCKED: --git-dir/--work-tree point this commit somewhere the configured commit guards cannot verify. Run the commit from inside the repository instead.".into());
    }
    if !k.expected_email.is_empty() && AUTHOR_OVERRIDE.is_match(scrubbed) {
        return Some("BLOCKED: this commit overrides the author identity on the command line, which the expected-identity guard cannot verify. Commit with the repository's configured identity.".into());
    }
    let repo = match resolve_repo(site, cmd, cwd, "commit", "configured commit guards") {
        Ok(r) => r,
        Err(m) => return Some(m),
    };
    if !k.expected_email.is_empty() {
        let email = Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["config", "user.email"])
            .stderr(Stdio::null())
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map_or_default(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .trim_end_matches('\n')
                    .to_owned()
            });
        if email != k.expected_email {
            return Some(format!("BLOCKED: committer identity ('{email}') is not the expected '{}'. Fix git config user.email, then retry.", k.expected_email));
        }
    }
    if !k.never_commit.is_empty() {
        let Some(prospect) = Prospect::prepare(&repo, scrubbed, "commit") else {
            return Some("BLOCKED: this commit uses a form the never-commit guard cannot verify. Do not retry a rephrased form.".into());
        };
        if ere_match(&k.never_commit, &prospect.diff(), true) {
            return Some("BLOCKED: the diff this commit would write matches a never-commit pattern. Remove it, restage, retry. Do not weaken the pattern list.".into());
        }
    }
    None
}

/// Whether an exact-plan allowance for `category` binds this command now: the command, the work
/// target, the shift clock, the plan's own clock and its digest all still as approved.
fn plan_binds(site: &Site, category: &str, scrubbed: &str) -> bool {
    let norm = text::normalize_command(scrubbed);
    if norm.is_empty() {
        return false;
    }
    let Some(doc) = site
        .path("shift-policy")
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
    else {
        return false;
    };
    let shift = doc
        .get("shiftId")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default();
    let now = crate::clock::epoch_now();
    let deadline_ok = crate::deadline::in_policy(site).is_none_or(|d| now < d);
    let Some(target) = crate::work_target::work_target(site)
        .ok()
        .and_then(|t| crate::paths::resolved(t).ok())
    else {
        return false;
    };
    let target = target.display().to_string();
    doc.get("allowances")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter(|a| {
            a.get("category").and_then(serde_json::Value::as_str) == Some(category)
                && a.get("scope").and_then(serde_json::Value::as_str) == Some("exact-plan")
        })
        .any(|a| {
            let Some(plan) = a.get("plan") else {
                return false;
            };
            let commands = plan
                .get("commands")
                .and_then(serde_json::Value::as_array)
                .cloned()
                .unwrap_or_default();
            let listed = commands.iter().any(|c| c.as_str() == Some(norm.as_str()));
            let at_target =
                plan.get("workTarget").and_then(serde_json::Value::as_str) == Some(target.as_str());
            let in_time = plan
                .get("expiry")
                .and_then(serde_json::Value::as_i64)
                .is_none_or(|e| now <= e);
            let preimage = nightshift_domain::json::canonical(&serde_json::json!({
                "commands": commands,
                "shiftId": shift,
                "workTarget": target,
            }));
            let digest = nightshift_domain::punch::digest_bytes(preimage.as_bytes());
            let sealed =
                plan.get("digest").and_then(serde_json::Value::as_str) == Some(digest.as_str());
            listed && at_target && deadline_ok && in_time && sealed
        })
}

/// Whether the policy allows `category` for this command: `Ok(())`, or why not (`true` when an
/// exact-plan allowance exists but does not bind this command).
fn category_allowed(site: &Site, category: &str, scrubbed: &str) -> Result<(), bool> {
    let (settings, _) = crate::policy_view::settings(site);
    let value = settings
        .iter()
        .find(|s| s.name == format!("elevation.{category}"))
        .map_or_default(|s| s.value.clone());
    match value.as_str() {
        "\"allow\"" => Ok(()),
        "\"exact-plan\"" => {
            if plan_binds(site, category, scrubbed) {
                Ok(())
            } else {
                Err(true)
            }
        }
        _ => Err(false),
    }
}

fn elevation_reason(site: &Site, scrubbed: &str) -> Option<String> {
    let full = text::elevation_prepare(scrubbed);
    let mut free = text::elevation_without_payload(&full);
    if let Some(inner) = text::elevation_inner(&free) {
        free = format!("{free} {inner}");
    }
    let mut full = full;
    if let Some(inner) = text::elevation_inner(&full) {
        full = format!("{full} {inner}");
    }
    for (category, pattern) in elevation::patterns(site) {
        if pattern.is_empty() {
            continue;
        }
        if !valid_ere(&pattern) {
            return Some(pattern_refused(
                &format!("elevation.{category}.pattern"),
                &site.name("rules"),
            ));
        }
        let subject = if category == "containers" {
            &full
        } else {
            &free
        };
        if !ere_match(&pattern, subject, false) {
            continue;
        }
        let reason = format!("BLOCKED: this command needs the '{category}' elevation category, which is denied for this shift.");
        match category_allowed(site, category, scrubbed) {
            Ok(()) => {}
            Err(true) => return Some(format!("{reason} An exact-plan allowance exists but this command is not one of its approved commands.")),
            Err(false) => return Some(format!("{reason} The owner allows it in {} (elevation.{category}.policy) or for one shift in shift-policy.json before arming. While the shift is armed, the owner asks for it here and it is set with ns set-rule elevation.{category}.policy allow --scope shift. Park the item in {} as \"needs allowance: {category}\" and keep working.", site.name("rules"), site.name("parking-lot"))),
        }
    }
    None
}

/// Why the owner's rules refuse this shell command, or `None` when they let it run.
#[must_use]
pub fn command_reason(
    site: &Site,
    k: &Knobs,
    cmd: &str,
    scrubbed: &str,
    cwd: &str,
) -> Option<String> {
    for (name, pattern) in [
        ("FORBIDDEN_COMMANDS", &k.forbidden),
        ("NEVER_COMMIT_PATTERNS", &k.never_commit),
    ] {
        if !pattern.is_empty() && !valid_ere(pattern) {
            return Some(pattern_refused(
                &format!("NIGHTSHIFT_{name}"),
                "your session settings",
            ));
        }
    }
    if let Some(r) = protected_reason(site, k, cmd, scrubbed, cwd) {
        return Some(r);
    }
    if let Some(r) = commit_reason(site, k, cmd, scrubbed, cwd) {
        return Some(r);
    }
    if !k.forbidden.is_empty() && ere_match(&k.forbidden, scrubbed, false) {
        return Some(format!("BLOCKED: the command matches the owner's forbidden list for this shift. Find another way, or park the task with a note in {} and keep working. Do not retry a rephrased form.", site.name("parking-lot")));
    }
    elevation_reason(site, scrubbed)
}

/// The tool-deny list is not an object of strings, or the rules file holding it cannot be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BrokenToolRules;

/// The tool-deny list: the session override when one is set, else the rules file's `toolDeny`.
/// `Err` when it is not an object of strings, so the tool rules cannot run.
///
/// # Errors
/// The override or the rules' `toolDeny` is not an object of string values, or the rules file
/// cannot be read.
pub fn tool_rules(site: &Site) -> Result<Option<Vec<(String, String)>>, BrokenToolRules> {
    if let Ok(raw) = std::env::var("NIGHTSHIFT_TOOL_RULES") {
        if !raw.is_empty() {
            let rows = nightshift_domain::rules::scan_strings(&raw).map_err(|_| BrokenToolRules)?;
            return Ok(Some(
                rows.into_iter()
                    .map(|r| (r.p1, crate::rules_loader::json_text(&r.value)))
                    .collect(),
            ));
        }
    }
    if !site.path("rules").is_some_and(|r| r.is_file()) {
        return Ok(None);
    }
    let rules = crate::rules_loader::load(
        site,
        crate::rules_loader::Strictness::Lenient,
        &crate::decisions::ParkNotice,
    )
    .map_err(|_| BrokenToolRules)?;
    let mut out = Vec::new();
    for r in rules
        .rows
        .iter()
        .filter(|r| r.p1 == "toolDeny" && !r.p2.is_empty() && r.p3.is_empty())
    {
        if r.kind != nightshift_domain::rules::Kind::String {
            return Err(BrokenToolRules);
        }
        out.push((r.p2.clone(), crate::rules_loader::json_text(&r.value)));
    }
    Ok(Some(out))
}
