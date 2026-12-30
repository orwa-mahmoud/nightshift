//! The settings a shift works under: what happens to a question only the owner can answer, when
//! its checks run, when it ends, whether its work is committed and pushed, and which bugs it fixes. They are read from
//! what is in force at the moment, never from the plan's text, told to the agent when its work on
//! the shift begins and as soon as one changes, and kept in the shift log with when.

use crate::system::fs;
use crate::system::fs::OnDisk as _;

use nightshift_domain::shift_choices::{
    InForce, Questions, BUGS_RULE, COMMIT_RULE, DEFAULT_BUGS, DEFAULT_COMMIT, DEFAULT_PUSH,
    PUSH_RULE,
};

use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::rules::ask_owner;
use crate::shift::deadline;
use crate::shift::punch_file;
use crate::shift::shift_log;

/// The file, in the shift's usage folder, that holds the settings as they were last told.
pub(crate) const TOLD: &str = "settings-told";

/// The settings in force for the site's shift now.
#[must_use]
pub fn in_force(site: &Site) -> InForce {
    let text = punch_file::text(site);
    InForce {
        questions: Questions::of_rules(
            ask_owner::mode(site),
            Some(ask_owner::wait(site)),
            Some(ask_owner::on_timeout(site)),
        ),
        checks: super::checks::in_force(site, &text),
        until: deadline::in_force(site).map(deadline::spoken),
        commit: shift_flag(site, COMMIT_RULE).unwrap_or(DEFAULT_COMMIT),
        push: shift_flag(site, PUSH_RULE).unwrap_or(DEFAULT_PUSH),
        bugs: shift_flag(site, BUGS_RULE).unwrap_or(DEFAULT_BUGS),
    }
}

/// What the rules in force for the site's shift say of the `shift` block's switch `key`; `None`
/// where none says it.
fn shift_flag(site: &Site, key: &str) -> Option<bool> {
    site.path("rules").filter(|r| r.holds_file())?;
    let rules = crate::rules::rules_loader::load(
        site,
        crate::rules::rules_loader::Strictness::Lenient,
        &crate::record::decisions::ParkNotice,
    )
    .ok()?;
    match rules.get_in("shift", key)?.as_str() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

/// The lines last told, empty when none were.
fn told(site: &Site) -> Option<Vec<String>> {
    let file = site.path("usage")?.join(TOLD);
    if !is_plain_file(&file) {
        return None;
    }
    fs::read_to_string(&file)
        .ok()
        .map(|t| t.lines().map(str::to_owned).collect())
}

fn keep(site: &Site, lines: &[String]) {
    let Some(dir) = site.path("usage") else {
        return;
    };
    let file = dir.join(TOLD);
    let kept = fs::create_dir_all(&dir)
        .and_then(|()| crate::system::write::replace(&file, &(lines.join("\n") + "\n")));
    if let Err(e) = kept {
        eprintln!(
            "nightshift: the settings told were not kept at {}: {e}",
            file.display()
        );
    }
}

/// The notice that tells the agent the settings in force: all of them the first time, then each
/// one that changed, with what it was. Empty when nothing changed since it was last told. The
/// shift's own session also writes each into the shift log; an item's agent works under the same
/// settings and leaves that to it.
pub(super) fn notice(site: &Site, agent: bool) -> String {
    let now = in_force(site);
    let lines = now.lines();
    let before = told(site);
    if before.as_deref() == Some(lines.as_slice()) {
        return String::new();
    }
    keep(site, &lines);
    let (logged, said) = match &before {
        None => (
            format!("settings in force: {}", lines.join("; ")),
            format!(
                "settings: in force for this shift — {}. `ns punch-list next` gives them with each item, and a notice like this one says when one changes.",
                lines.join("; ")
            ),
        ),
        Some(told) => {
            let changes = now.changes(told);
            (
                format!("settings changed: {}", changes.join("; ")),
                format!(
                    "settings: changed — {}. Work under the setting now in force from this moment.",
                    changes.join("; ")
                ),
            )
        }
    };
    if !agent {
        if let Err(e) = shift_log::append(site, &logged) {
            eprintln!("nightshift: the shift log did not take the settings in force: {e}");
        }
    }
    said
}
