//! The pages that list decisions and drafts by their priority and tags, written again after a change
//! to those labels.

use std::path::{Path, PathBuf};

use crate::project::projects::Listed;
use crate::project::site::Site;
use crate::rules::labels::{PRIORITIES, TAGS};
use crate::system::fs::OnDisk as _;

/// Writes the pages of `site` again after the catalog `name` changed, and with `everywhere` those of
/// every listed project too. Nothing for a catalog no page lists by. A page that cannot be written
/// is said under `prefix`.
pub fn redraw(prefix: &str, name: &str, site: Option<Site>, everywhere: bool) {
    if ![PRIORITIES, TAGS].contains(&name) {
        return;
    }
    let own = site.as_ref().map(|s| s.workspace().to_path_buf());
    let mut sites: Vec<Site> = site.into_iter().collect();
    if everywhere {
        // With no list there is no other project to bring up to date.
        let listed = Listed::read().unwrap_or_default();
        sites.extend(
            listed
                .projects()
                .map(|project| PathBuf::from(&project.path))
                .filter(|p| own.as_ref() != Some(p))
                .filter_map(|p: PathBuf| Site::open(Path::new(&p), None).ok())
                .filter(|s| s.state().root().holds_folder()),
        );
    }
    for site in sites {
        let built = crate::record::decision_pages::build(&site)
            .and_then(|()| crate::planning::drafts::build(&site));
        if let Err(why) = built {
            eprintln!(
                "{prefix}: the labels changed, but the pages of {} that show them were not rebuilt; run ns pages there: {why}",
                site.workspace().display()
            );
        }
    }
}
