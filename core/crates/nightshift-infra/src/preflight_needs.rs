//! The elevation categories tonight's open items need, against what the resolver allows: the open
//! items under `## Items` and every open box in the work orders, matched with each category's
//! pattern. An owner pattern `grep -E` refuses counts as needed by every item.

use std::fs;

use nightshift_domain::preflight_needs::{items_section, report, Needs, Scan};

use crate::elevation::{matches, patterns};
use crate::policy_view::settings;
use crate::rules_loader::json_text;
use crate::site::Site;

/// The report of the site's open work, as text or as JSON.
#[must_use]
pub fn read(site: &Site, as_json: bool) -> String {
    let mut scan = Scan::default();
    if let Some(text) = site
        .path("punch-list")
        .and_then(|p| fs::read_to_string(p).ok())
    {
        scan.add("punch-list", &items_section(&text));
    }
    if let Some(text) = site
        .path("work-orders")
        .and_then(|p| fs::read_to_string(p).ok())
    {
        scan.add("work-orders", &text);
    }
    let (mut needs, mut errors) = (Needs::new(), Vec::new());
    for (category, pattern) in patterns(site) {
        let hit = matches(&pattern, &scan.lines).unwrap_or_else(|| {
            errors.push(category.to_owned());
            vec![true; scan.lines.len()]
        });
        for (source, index) in scan.hits(&hit) {
            needs.insert((source, index, category.to_owned()));
        }
    }
    let resolved = settings(site).0;
    let verdict = |category: &str| {
        let name = format!("elevation.{category}");
        resolved
            .iter()
            .find(|s| s.name == name)
            .map(|s| json_text(&s.value))
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "deny".to_owned())
    };
    report(&scan, &needs, &verdict, &errors, as_json)
}
