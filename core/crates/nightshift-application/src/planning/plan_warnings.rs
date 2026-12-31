//! What is said of a plan before its shift starts: on its page, to a conversation that reads it,
//! and by Start. The warnings its person can turn on, for all their projects or in one, are
//! resolved here alone.

use nightshift_domain::plan_edit::{self, Lack};
use nightshift_domain::plan_warnings::{ProjectSays, Wanted, BLOCK, NO_EVIDENCE, NO_GATES};

use crate::app::settings;
use crate::project::site::Site;
use crate::rules::prefs;

/// What the project of `site` says about the warning `name`.
fn project_says(site: &Site, name: &str) -> ProjectSays {
    ProjectSays::parse(&prefs::pref_read_only(site, BLOCK, name)).unwrap_or_default()
}

/// The warnings wanted in the project of `site`. The person's settings are opened only where the
/// project leaves a choice to them.
///
/// # Errors
/// The person's settings cannot be read.
fn wanted(site: &Site) -> Result<Wanted, String> {
    let [gates, evidence] = [NO_GATES, NO_EVIDENCE].map(|name| project_says(site, name));
    let person = if [gates, evidence].contains(&ProjectSays::Person) {
        settings::plan_warnings()?
    } else {
        Wanted::default()
    };
    Ok(Wanted {
        no_gates: gates.over(person.no_gates),
        no_evidence: evidence.over(person.no_evidence),
    })
}

/// What the plan `text`, in the project of `site`, lacks and is said, the gravest first. Settings of
/// the person that cannot be read are logged, and the warnings they would turn on stay off: the plan
/// is read and started without them.
#[must_use]
pub fn said(site: &Site, text: &str) -> Vec<Lack> {
    let wanted = wanted(site).unwrap_or_else(|why| {
        eprintln!("nightshift: which plan warnings you want could not be read, so only the ones about waiting items show: {why}");
        Wanted::default()
    });
    plan_edit::lacks(text)
        .into_iter()
        .filter(|lack| wanted.says(lack))
        .collect()
}
