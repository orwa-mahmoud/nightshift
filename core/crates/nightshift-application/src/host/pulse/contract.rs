//! The contract, the gates and who works the shift, given to its agent as text: whole as its conversation
//! begins to work the shift and again once the conversation was shortened, and what changed as soon as one
//! changes. A long text goes out in parts, one with each step. On a host that says nothing of a
//! conversation it shortened, `ns punch-list` prints them with each item instead.

use std::fmt::Write as _;

use nightshift_domain::contract_given::{above, changed, first_part, whole};

use crate::host::hosts;
use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;
use crate::shift::punch_file;
use crate::system::fs::{self, OnDisk as _};
use crate::system::write;

/// The file, in the shift's usage folder, with the conversation last told and what it was told.
const TOLD: &str = "contract-told";
/// The file beside it with what is still to go out.
const OWED: &str = "contract-owed";

fn kept(site: &Site, name: &str) -> Option<String> {
    let file = site.path("usage")?.join(name);
    is_plain_file(&file)
        .then(|| fs::read_to_string(&file).ok())
        .flatten()
}

/// Keep `text` in the file `name`; none is kept for an empty one.
fn keep(site: &Site, name: &str, text: &str) {
    let Some(dir) = site.path("usage") else {
        return;
    };
    let file = dir.join(name);
    let done = if text.is_empty() {
        if file.is_named() {
            fs::remove_file(&file)
        } else {
            Ok(())
        }
    } else {
        fs::create_dir_all(&dir).and_then(|()| write::replace(&file, text))
    };
    if let Err(e) = done {
        eprintln!(
            "nightshift: what the agent was told of the contract was not kept at {}: {e}",
            file.display()
        );
    }
}

/// The conversation last told, and what it was told.
fn told(site: &Site) -> Option<(String, String)> {
    let text = kept(site, TOLD)?;
    let (session, above) = text.split_once('\n')?;
    Some((session.to_owned(), above.to_owned()))
}

/// Whether the conversation that works the shift has the contract and the gates, and is told when one
/// changes.
#[must_use]
pub fn is_given(site: &Site) -> bool {
    site.is_live() && told(site).is_some_and(|(session, _)| super::owner_ok(site, &session))
}

/// Have the whole contract given once more: the conversation no longer holds what it was given.
pub fn again(site: &Site) {
    keep(site, TOLD, "");
}

/// What the conversation `session` on `host` is told now; empty when it has everything.
#[must_use]
pub fn notice(site: &Site, session: &str, host: &str) -> String {
    if hosts::field(host, "TELLS_COMPACTION").as_deref() != Some("1") {
        return String::new();
    }
    let text = punch_file::text(site);
    if text.trim().is_empty() {
        return String::new();
    }
    let now = above(&text);
    let before = told(site).filter(|(told, _)| told == session);
    let mut owed = kept(site, OWED).unwrap_or_default();
    match before {
        None => {
            owed = format!(
                "contract: what binds you for this whole shift, in full. A notice like this one says when any of it changes.\n\n{}\n",
                whole(&text)
            );
        }
        Some((_, before)) if before != now => {
            let changes = changed(&before, &now);
            if !changes.is_empty() {
                nightshift_domain::put!(
                    owed,
                    "contract: changed. Work under what it now says from this moment.\n\n{changes}\n"
                );
            }
        }
        Some(_) if owed.is_empty() => return String::new(),
        Some(_) => {}
    }
    keep(site, TOLD, &format!("{session}\n{now}"));
    let (part, rest) = first_part(&owed);
    let more = if rest.is_empty() {
        ""
    } else {
        "\n(The contract goes on with your next step.)"
    };
    keep(site, OWED, rest);
    format!("{}{more}", part.trim_end())
}
