//! What Doctor says about the planning records an earlier layout kept outside a plan's folder: what
//! each belongs to, the command that files one with its shift, and the shifts one may be of.

use crate::record::said::said;
use nightshift_domain::migrate::OLD_RECORDS_GUIDE;
use nightshift_domain::state_kind::StateKind;

use super::{command, kind, Act, Report, Site};
use crate::record::older_records::{self, Owner};

pub(super) fn older_records(r: &mut Report, site: &Site) {
    let older = match older_records::read(site) {
        Ok(older) => older,
        Err(why) => {
            r.warn(said!(
                "olderUnreadable",
                "older planning records cannot be told apart: {why}",
                why = why
            ));
            r.act(
                Act::Confirm,
                said!(
                    "olderUnreadable",
                    "put right what it names, then run Doctor again"
                ),
            );
            return;
        }
    };
    let current = kind(site.workspace()) == StateKind::Current;
    for one in older {
        let said = one.worded(&str::to_owned);
        match &one.owner {
            Owner::Shift(_) | Owner::Unsure { .. } if !current => {
                r.warn(said);
                r.act(
                    Act::Confirm,
                    said!(
                        "migrateFirst",
                        "move the state files into the current layout with {command} first; it names the folder of each shift",
                        command = command("migrate-state")
                    ),
                );
            }
            Owner::Shift(dir) => {
                r.warn(said);
                r.act(
                    Act::Confirm,
                    said!(
                        "fileWithShift",
                        "file it with its shift: {command} --shift '{shift}'",
                        command = command("repair archive"),
                        shift = dir
                    ),
                );
                r.fix(&["repair", "archive", "--shift", dir]);
            }
            Owner::Unsure { shifts, .. } => {
                r.warn(said);
                r.act(
                    Act::Confirm,
                    said!(
                        "fileOrLeave",
                        "read which shift it is of and file it there, or leave it when its text does not say; {guide}",
                        guide = OLD_RECORDS_GUIDE
                    ),
                );
                let name = one.name();
                for dir in shifts {
                    r.choice(dir, &["repair", "archive", "--file", &name, "--shift", dir]);
                }
            }
            _ => r.fact(said),
        }
    }
}
