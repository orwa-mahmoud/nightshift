//! The owner's retention settings: how long each kind of record is kept.

use crate::system::fs::OnDisk as _;
use nightshift_domain::retention::{
    self as rules, Category, Policy, Unapplied, BLOCK_KEYS, DAY_SETTINGS,
};
use nightshift_domain::rules::{Kind, Row};

use crate::project::site::Site;
use crate::record::said::{said, Said};

/// The session override of one day setting.
fn env_of(setting: &str) -> &'static str {
    if setting == "runtimeLogDays" {
        "NIGHTSHIFT_RETENTION_RUNTIME_LOG_DAYS"
    } else {
        "NIGHTSHIFT_RETENTION_ARCHIVE_DAYS"
    }
}

/// The retention settings in force, and what could not be read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settings {
    pub runtime_log_days: u64,
    pub archive_days: u64,
    /// Every policy, the two day settings first.
    pub policies: Vec<Policy>,
    pub exclude: Vec<String>,
    pub pin: Vec<String>,
    /// Each setting not applied, saying what retention does instead.
    pub problems: Vec<Said>,
    /// The rules file is there and cannot be read: nothing is removed until it reads.
    pub unreadable: bool,
}

fn whole(text: &str) -> Option<u64> {
    nightshift_domain::words::is_digits(text)
        .then(|| text.parse().ok())
        .flatten()
}

/// The retention block of `site`'s rules, with the session's overrides of the day settings.
#[must_use]
pub fn settings(site: &Site) -> Settings {
    let mut s = Settings::default();
    let rows = retention_rows(site, &mut s);
    let block: Vec<&Row> = rows.iter().filter(|r| r.p1 == "retention").collect();
    for r in block.iter().filter(|r| !r.p2.is_empty() && r.p3.is_empty()) {
        if !BLOCK_KEYS.contains(&r.p2.as_str()) {
            s.problems.push(said!(
                "rulesUnknown",
                "{setting} is not a retention setting; it is ignored",
                setting = format!("retention.{}", r.p2)
            ));
        }
    }
    for (name, category) in DAY_SETTINGS {
        let days = day_setting(&block, name, &mut s.problems);
        if name == "runtimeLogDays" {
            s.runtime_log_days = days;
        } else {
            s.archive_days = days;
        }
        s.policies.push(Policy::day_setting(name, category, days));
    }
    if let Some(r) = block.iter().find(|r| r.p2 == "policies" && r.p3.is_empty()) {
        add_policies(r, &mut s);
    }
    s.exclude = block_list(&block, "exclude");
    s.pin = block_list(&block, "pin");
    s
}

/// The rows of `site`'s rules; none, with retention marked unreadable, when they cannot be read.
fn retention_rows(site: &Site, s: &mut Settings) -> Vec<Row> {
    let Some(p) = site.path("rules").filter(|p| p.holds_file()) else {
        return Vec::new();
    };
    crate::rules::rules_loader::ingest(&p).unwrap_or_else(|why| {
        s.unreadable = true;
        s.problems.push(said!(
            "rulesUnreadable",
            "{file} cannot be read ({why}); retention keeps everything until it reads",
            file = site.name("rules"),
            why = why
        ));
        Vec::new()
    })
}

/// The days the setting `name` keeps: its environment variable, else the retention block's
/// value, else 0. A value that is not a whole number keeps everything and is told.
fn day_setting(block: &[&Row], name: &str, problems: &mut Vec<Said>) -> u64 {
    let env = env_of(name);
    if let Some(v) = crate::system::env::var(env).ok().filter(|v| !v.is_empty()) {
        return whole(&v).unwrap_or_else(|| {
            problems.push(said!(
                "rulesDaysVariable",
                "{env} is {value}, not a whole number of days; {setting} keeps everything",
                env = env,
                value = format!("{v:?}"),
                setting = name
            ));
            0
        });
    }
    let Some(r) = block.iter().find(|r| r.p2 == name && r.p3.is_empty()) else {
        return 0;
    };
    whole(&r.value)
        .filter(|_| r.kind == Kind::Number)
        .unwrap_or_else(|| {
            problems.push(said!(
                "rulesDays",
                "{setting} is {value}, not a whole number of days; it keeps everything",
                setting = format!("retention.{name}"),
                value = r.value
            ));
            0
        })
}

/// The policies the retention block's `policies` row lists, with any problem in them.
fn add_policies(r: &Row, s: &mut Settings) {
    if r.kind != Kind::Json {
        s.problems.push(unapplied(&Unapplied::NotAList));
        return;
    }
    let (more, problems) = rules::read_policies(&r.value);
    s.policies.extend(more);
    s.problems.extend(problems.iter().map(unapplied));
}

/// What is wrong with something of the policies list, and what retention does instead.
fn unapplied(why: &Unapplied) -> Said {
    match why {
        Unapplied::NotAList => said!(
            "rulesNotAList",
            "retention.policies is not a list of policies; no policy applies"
        ),
        Unapplied::NotAPolicy { field } => said!(
            "rulesNotAPolicy",
            "{setting} is not an object; it is not applied",
            setting = field
        ),
        Unapplied::UnknownField { field } => said!(
            "rulesUnknownField",
            "{setting} is not a policy field; it is ignored",
            setting = field
        ),
        Unapplied::NotACategory { field, value } => said!(
            "rulesNotACategory",
            "{setting} is {value}, not one of {known}; the policy is not applied",
            setting = field,
            value = value,
            known = Category::ALL.map(Category::word).join(", ")
        ),
        Unapplied::NotAPattern { field, value } => said!(
            "rulesNotAPattern",
            "{setting} is {value}, not a path pattern; the policy is not applied",
            setting = field,
            value = value
        ),
        Unapplied::NotANumber { field, value } => said!(
            "rulesNotANumber",
            "{setting} is {value}, not a whole number; that limit keeps everything",
            setting = field,
            value = value
        ),
    }
}

/// The entries of the retention block's list `key`.
fn block_list(block: &[&Row], key: &str) -> Vec<String> {
    block
        .iter()
        .filter(|r| r.p2 == key && !r.p3.is_empty())
        .map(|r| crate::rules::rules_loader::json_text(&r.value))
        .collect()
}
