//! What Doctor says about the planning records an earlier layout kept outside a plan's folder: what
//! each belongs to, the command that files one with its shift, and what the owner can decide.

use nightshift_domain::state_kind::StateKind;

use super::{command, kind, Act, Report, Site};
use crate::older_records::{self, Owner};

pub(super) fn older_records(r: &mut Report, site: &Site) {
    let older = match older_records::read(site) {
        Ok(older) => older,
        Err(why) => {
            r.warn(format!(
                "older planning records cannot be told apart: {why}"
            ));
            r.act(
                Act::Confirm,
                "put right what it names, then run Doctor again",
            );
            return;
        }
    };
    let current = kind(site.workspace()) == StateKind::Current;
    for one in older {
        let said = one.said(&str::to_owned);
        match &one.owner {
            Owner::Shift(_) | Owner::Unsure { .. } if !current => {
                r.warn(said);
                r.act(
                    Act::Confirm,
                    format!(
                        "move the state files into the current layout with {} first; it names the folder of each shift",
                        command("migrate-state")
                    ),
                );
            }
            Owner::Shift(dir) => {
                r.warn(said);
                r.act(
                    Act::Confirm,
                    format!(
                        "file it with its shift: {} --shift '{dir}'",
                        command("repair archive")
                    ),
                );
                r.fix(&["repair", "archive", "--shift", dir]);
            }
            Owner::Unsure { shifts, .. } => {
                r.warn(said);
                r.act(Act::Confirm, "file it with the shift it is of, or leave it; Nightshift files no record it is not sure of");
                let name = one.name();
                for dir in shifts {
                    r.choice(dir, &["repair", "archive", "--file", &name, "--shift", dir]);
                }
            }
            _ => r.fact(said),
        }
    }
}
