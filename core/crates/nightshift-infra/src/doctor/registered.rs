//! What Doctor says about the commands the operating system's schedulers hold for the project:
//! only those that no longer start what they were registered for.

use nightshift_domain::replaced::{in_commands, Replaced};

use super::{command, Act, Origin, Path, Report, Site};
use crate::registrations::{inside, naming, Registration};

/// What to write in an entry in place of a name nothing takes any more.
fn instead(replaced: &Replaced) -> (String, String) {
    match replaced {
        Replaced::Verb { old, now } => (
            format!("calls `ns {old}`, which is now `ns {now}`"),
            format!("`ns {now}` for `ns {old}`"),
        ),
        Replaced::Flag { verb, old, now } => (
            format!("passes {old} to `ns {verb}`, which now takes {now}"),
            format!("{now} for {old}"),
        ),
        Replaced::Variable { old, now } => (
            format!("names its shift in {old}, which is now {now}"),
            format!("{now} for {old}"),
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
            inside(file, records) && file.parent().is_some_and(|folder| !folder.is_dir())
        })
        .map(|(written, _)| written)
}

/// Each registration for the project that uses a name `ns` no longer takes, or writes to a folder
/// of the records that is gone, with what to put there. One that still works is not mentioned.
pub(super) fn registered(r: &mut Report, site: &Site, origin: &Origin) {
    let records = site.state().root();
    let (found, problems) = naming(&[&origin.host, &origin.workspace]);
    for problem in problems {
        r.warn(format!("a schedule was not checked: {problem}"));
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
            wrong.push(format!(
                "writes its output to {file}, in a folder that is no longer there, so nothing starts"
            ));
            change.push(format!("{log} for {file}"));
        }
        if wrong.is_empty() {
            continue;
        }
        r.warn(format!("{} {}", entry.kept, wrong.join(", and ")));
        r.act(
            Act::Confirm,
            format!(
                "write {} in it and register it again; for an entry Nightshift printed, {} says how to unregister it and --at HH:MM prints the current one. Doctor changes no registration",
                change.join(", "),
                command("schedule --remove")
            ),
        );
    }
}
