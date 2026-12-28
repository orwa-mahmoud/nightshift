//! The guard's command rules, from the owner's rules file: forbidden commands, the rules of a Git
//! write ([`crate::host::hardhat_git`]), the elevation categories with their exact-plan allowances, and
//! the tool-deny list. Each pattern is matched with `grep -E`, as every guard matches it.

use crate::system::fs;
use crate::system::fs::OnDisk as _;

use nightshift_domain::{hardhat_data, hardhat_text as text};

use crate::project::site::Site;
use crate::rules::elevation;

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
        let rule = |k: &str, e: &str| crate::shift::shift_end::rule(site, k, e);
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
/// several lines: on any of its lines. The pattern was found valid before, so where no answer comes
/// now, the rule counts as met and not as passed.
pub(crate) fn ere_match(pattern: &str, subject: &str, insensitive: bool) -> bool {
    let lines: Vec<String> = subject.split('\n').map(str::to_owned).collect();
    elevation::matches_case(pattern, &lines, insensitive).is_none_or(|h| h.iter().any(|x| *x))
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
    let now = crate::system::clock::epoch_now();
    let deadline_ok = crate::shift::deadline::in_policy(site).is_none_or(|d| now < d);
    let Some(target) = crate::checkout::work_target::work_target(site)
        .ok()
        .and_then(|t| crate::system::fs::resolved(t).ok())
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
            let digest = nightshift_domain::digest::sha256_hex(preimage.as_bytes());
            let sealed =
                plan.get("digest").and_then(serde_json::Value::as_str) == Some(digest.as_str());
            listed && at_target && deadline_ok && in_time && sealed
        })
}

/// Whether the policy allows `category` for this command: `Ok(())`, or why not (`true` when an
/// exact-plan allowance exists but does not bind this command).
fn category_allowed(site: &Site, category: &str, scrubbed: &str) -> Result<(), bool> {
    let (settings, _) = crate::rules::policy_view::settings(site);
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

fn elevation_reason(site: &Site, scrubbed: &str, typed: &str) -> Option<String> {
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
        match category_allowed(site, category, typed) {
            Ok(()) => {}
            Err(true) => return Some(format!("{reason} An exact-plan allowance exists but this command is not one of its approved commands.")),
            Err(false) => return Some(format!("{reason} The owner allows it in {} (elevation.{category}.policy) or for one shift in shift-policy.json before arming. While the shift is armed, the owner asks for it here and it is set with ns set-rule elevation.{category}.policy allow --scope shift. Park the item in {} as \"needs allowance: {category}\" and keep working.", site.name("rules"), site.name("parking-lot"))),
        }
    }
    None
}

/// Why the owner's rules refuse this shell command, or `None` when they let it run. `scrubbed` is the
/// command in the words of a Unix shell, `typed` as the agent wrote it, which is how an exact plan
/// approves one.
#[must_use]
pub fn command_reason(
    site: &Site,
    k: &Knobs,
    scrubbed: &str,
    typed: &str,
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
    let git = crate::host::hardhat_git::reason(site, k, scrubbed, cwd)
        .or_else(|| crate::host::hardhat_clean::reason(site, scrubbed, cwd));
    if git.is_some() {
        return git;
    }
    if !k.forbidden.is_empty()
        && ere_match(
            &k.forbidden,
            &hardhat_data::forbidden_subject(scrubbed),
            false,
        )
    {
        return Some(format!("BLOCKED: the command matches the owner's forbidden list for this shift. Find another way, or park the task with a note in {} and keep working. Do not retry a rephrased form.", site.name("parking-lot")));
    }
    elevation_reason(site, scrubbed, typed)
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
    if let Ok(raw) = crate::system::env::var("NIGHTSHIFT_TOOL_RULES") {
        if !raw.is_empty() {
            let rows = nightshift_domain::rules::scan_strings(&raw).map_err(|_| BrokenToolRules)?;
            return Ok(Some(
                rows.into_iter()
                    .map(|r| (r.p1, crate::rules::rules_loader::json_text(&r.value)))
                    .collect(),
            ));
        }
    }
    if !site.path("rules").is_some_and(|r| r.holds_file()) {
        return Ok(None);
    }
    let rules = crate::rules::rules_loader::load(
        site,
        crate::rules::rules_loader::Strictness::Lenient,
        &crate::record::decisions::ParkNotice,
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
        out.push((
            r.p2.clone(),
            crate::rules::rules_loader::json_text(&r.value),
        ));
    }
    Ok(Some(out))
}
