//! What Doctor says about the commands the operating system's schedulers hold for the project:
//! only those that no longer start what they were registered for.

use crate::record::said::said;
use crate::system::fs::OnDisk as _;
use nightshift_domain::replaced::{in_commands, Replaced};

use super::{command, Act, Listed, Origin, Path, Report, Said, Site};
use crate::host::registrations::{inside, naming, Kept, Registration};

/// Where an entry is kept, as a phrase.
fn kept(kept: &Kept) -> Said {
    match kept {
        Kept::Launchd(file) => said!(
            "keptLaunchd",
            "the launchd agent {path}",
            path = file.display()
        ),
        Kept::Crontab(line) => said!("keptCrontab", "the crontab line `{line}`", line = line),
        Kept::CrontabPair { above, line } => said!(
            "keptCrontabPair",
            "the crontab lines `{above}` and `{line}`",
            above = above,
            line = line
        ),
        Kept::Systemd(file) => said!(
            "keptSystemd",
            "the systemd unit {path}",
            path = file.display()
        ),
        Kept::Task(name) => said!("keptTask", "the scheduled task {name}", name = name),
    }
}

/// What to write in an entry in place of a name nothing takes any more: what it does now, and
/// what to write for what.
fn instead(replaced: &Replaced) -> (Said, Said) {
    match replaced {
        Replaced::Verb { old, now } => (
            said!(
                "callsRenamed",
                "calls `ns {old}`, which is now `ns {now}`",
                old = old,
                now = now
            ),
            said!(
                "writeFor",
                "`ns {now}` for `ns {old}`",
                now = now,
                old = old
            ),
        ),
        Replaced::Flag { verb, old, now } => (
            said!(
                "passesRenamed",
                "passes {old} to `ns {verb}`, which now takes {now}",
                old = old,
                verb = verb,
                now = now
            ),
            said!("writeForWord", "{now} for {old}", now = now, old = old),
        ),
        Replaced::Variable { old, now } => (
            said!(
                "namesRenamed",
                "names its shift in {old}, which is now {now}",
                old = old,
                now = now
            ),
            said!("writeForWord", "{now} for {old}", now = now, old = old),
        ),
    }
}

/// The file under the project's records an entry writes its output to, as it writes it, whose folder is
/// gone: nothing is then started.
fn lost_output<'a>(entry: &'a Registration, records: &Path) -> Option<&'a str> {
    entry
        .outputs()
        .into_iter()
        .find(|(_, file)| {
            inside(file, records) && file.parent().is_some_and(|folder| !folder.holds_folder())
        })
        .map(|(written, _)| written)
}

/// Each registration for the project that uses a name `ns` no longer takes, or writes to a folder
/// of the records that is gone, with what to put there. One that still works is not mentioned.
pub(super) fn registered(r: &mut Report, site: &Site, origin: &Origin) {
    let records = site.state().root();
    let (found, problems) = naming(&[&origin.host, &origin.workspace]);
    for problem in problems {
        r.warn(said!(
            "scheduleUnchecked",
            "a schedule was not checked: {why}",
            why = problem
        ));
    }
    for entry in found {
        let mut wrong = Vec::new();
        let mut change = Vec::new();
        for (says, write) in in_commands(&entry.commands).iter().map(instead) {
            wrong.push(says);
            change.push(write);
        }
        if let Some(file) = lost_output(&entry, records) {
            let log = site
                .path("scheduled-log")
                .map_or_default(|p| p.display().to_string());
            wrong.push(said!(
                "writesToLostFolder",
                "writes its output to {file}, in a folder that is no longer there, so nothing starts",
                file = file
            ));
            change.push(said!(
                "writeForWord",
                "{now} for {old}",
                now = log,
                old = file
            ));
        }
        if wrong.is_empty() {
            continue;
        }
        let wrong = Listed::and(wrong, ", and ");
        let change = Listed::and(change, ", ");
        r.warn(said!(
            "scheduleStale",
            "{schedule} {wrong}",
            schedule = kept(&entry.kept),
            wrong = wrong
        ));
        r.act(
            Act::Confirm,
            said!(
                "scheduleStale",
                "write {change} in it and register it again; for an entry Nightshift printed, {command} says how to unregister it and --at HH:MM prints the current one. Doctor changes no registration",
                change = change,
                command = command("schedule --remove")
            ),
        );
    }
}
