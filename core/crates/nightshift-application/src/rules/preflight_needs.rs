//! The elevation categories tonight's open items need, against what the resolver allows: the open
//! items under `## Items` and every open box in the work orders, matched with each category's
//! pattern. An owner pattern `grep -E` refuses counts as needed by every item.

use crate::system::fs;

use nightshift_domain::preflight_needs::{items_section, report, tally, Needs, Scan, Tally};
use nightshift_domain::resolve::CATEGORIES;

use crate::project::site::Site;
use crate::rules::elevation::{matches, patterns};
use crate::rules::policy_view::settings;
use crate::rules::rules_loader::json_text;

/// What the open work needs and what the resolver allows.
pub struct Assessment {
    scan: Scan,
    needs: Needs,
    /// `(category, resolved)` for every category the resolver names.
    verdicts: Vec<(String, String)>,
    pattern_errors: Vec<String>,
}

impl Assessment {
    /// The resolver's answer for `category`; `deny` when it names none.
    fn verdict(&self, category: &str) -> String {
        self.verdicts
            .iter()
            .find(|(c, _)| c == category)
            .map(|(_, v)| v.clone())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "deny".to_owned())
    }

    /// The report, as text or as JSON.
    #[must_use]
    pub fn report(&self, as_json: bool) -> String {
        report(
            &self.scan,
            &self.needs,
            &|c| self.verdict(c),
            &self.pattern_errors,
            as_json,
        )
    }

    /// How many open items there are, how many have a gap, and each gap.
    #[must_use]
    pub fn tally(&self) -> Tally {
        tally(&self.scan, &self.needs, &|c| self.verdict(c))
    }

    /// Every gap, `(category, item title)`, in item order then category order.
    #[must_use]
    pub fn gaps(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for item in &self.scan.items {
            for category in CATEGORIES {
                let needed =
                    self.needs
                        .contains(&(item.source.clone(), item.index, (*category).to_owned()));
                if needed && self.verdict(category) != "allow" {
                    out.push(((*category).to_owned(), item.title.clone()));
                }
            }
        }
        out
    }
}

/// Read the site's open work against its elevation patterns and resolved policy.
#[must_use]
pub fn assess(site: &Site) -> Assessment {
    let mut scan = Scan::default();
    if let Some(text) = site
        .path("punch-list")
        .and_then(|p| crate::shift::punch_file::read(&p).ok())
    {
        scan.add("punch-list", &items_section(&text));
    }
    if let Some(text) = site
        .path("work-orders")
        .and_then(|p| fs::read_to_string(p).ok())
    {
        scan.add("work-orders", &text);
    }
    let (mut needs, mut pattern_errors) = (Needs::new(), Vec::new());
    for (category, pattern) in patterns(site) {
        let hit = matches(&pattern, &scan.lines).unwrap_or_else(|| {
            pattern_errors.push(category.to_owned());
            vec![true; scan.lines.len()]
        });
        for (source, index) in scan.hits(&hit) {
            needs.insert((source, index, category.to_owned()));
        }
    }
    let verdicts = settings(site)
        .0
        .into_iter()
        .filter_map(|s| {
            let category = s.name.strip_prefix("elevation.")?.to_owned();
            Some((category, json_text(&s.value)))
        })
        .collect();
    Assessment {
        scan,
        needs,
        verdicts,
        pattern_errors,
    }
}

/// The report of the site's open work, as text or as JSON.
#[must_use]
pub fn read(site: &Site, as_json: bool) -> String {
    assess(site).report(as_json)
}
