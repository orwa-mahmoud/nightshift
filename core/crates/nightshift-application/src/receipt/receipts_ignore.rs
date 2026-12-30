//! What the local receipts repository inside the state folder leaves out. The shipped list is the
//! one place that says it, for a shift at work and for a filed one: Setup writes it, filing keeps an
//! older repository's file up to it, and Doctor names what an earlier version let in.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::Path;

use nightshift_domain::sharing::BEGIN;

use crate::checkout::git;
use crate::project::site::Site;
use crate::system::write;

/// The shipped list, as a new receipts repository's ignore file holds it.
const SHIPPED: &str = include_str!(
    "../../../../../plugins/nightshift/skills/nightshift/references/templates/receipts-gitignore.txt"
);
/// The folder every line about a filed shift opens with.
const FILED: &str = "/archive/";

fn rules(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
}

/// Whether `text` already says something about what `rule` covers: the rule itself, the owner's
/// choice against it, or one that covers the folder wherever it stands.
fn settled(text: &str, rule: &str) -> bool {
    let folder = rule.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    text.lines().map(str::trim).any(|l| {
        let said = l.trim_start_matches(['#', '!', ' ']);
        said == rule || said == format!("{folder}/")
    })
}

/// `text` with every shipped line it says nothing about at its end; `None` when it needs none. A
/// file that says what others get leaves out all it does not name, so only the raw data of filed
/// shifts can be missing there.
fn completed(text: &str) -> Option<String> {
    let shares = text.lines().any(|l| l.trim() == BEGIN);
    let missing: Vec<&str> = rules(SHIPPED)
        .filter(|r| !shares || r.starts_with(FILED))
        .filter(|r| !settled(text, r))
        .collect();
    if missing.is_empty() {
        return None;
    }
    if text.trim().is_empty() {
        return Some(SHIPPED.to_owned());
    }
    let gap = if text.ends_with('\n') { "" } else { "\n" };
    Some(format!("{text}{gap}{}\n", missing.join("\n")))
}

/// Write the shipped lines the ignore file of `site`'s receipts repository says nothing about; every
/// line the owner wrote stays. Returns whether the file changed. A site with no receipts repository,
/// or in an earlier layout, is left alone.
///
/// # Errors
/// The ignore file is a link, or could not be read or written.
pub fn complete(site: &Site) -> std::io::Result<bool> {
    let repository = site.path("receipts-repo").is_some_and(|p| p.holds_folder());
    let current = nightshift_domain::layout::layout_version(site.state())
        == nightshift_domain::layout::LAYOUT_VERSION;
    let Some(ignore) = site.path("gitignore").filter(|_| repository && current) else {
        return Ok(false);
    };
    if ignore.is_link() {
        return Err(std::io::Error::other(format!(
            "{} is a symlink",
            ignore.display()
        )));
    }
    let text = match fs::read_to_string(&ignore) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        read => read?,
    };
    let Some(whole) = completed(&text) else {
        return Ok(false);
    };
    write::replace(&ignore, &whole)?;
    Ok(true)
}

/// The Git path patterns of the raw data inside filed shifts.
#[must_use]
pub fn raw_patterns() -> Vec<String> {
    rules(SHIPPED)
        .filter(|r| r.starts_with(FILED))
        .map(|r| format!(":(glob){}**", r.trim_start_matches('/')))
        .collect()
}

/// The raw data of filed shifts the repository around `ns` tracks, by path under `ns`; none outside
/// a repository.
#[must_use]
pub fn tracked_raw(ns: &Path) -> Vec<String> {
    let patterns = raw_patterns();
    let mut args = vec!["ls-files", "-z", "--"];
    args.extend(patterns.iter().map(String::as_str));
    git::read(ns, &args, usize::MAX).map_or_default(|(text, _)| {
        text.split('\0')
            .filter(|f| !f.is_empty())
            .map(str::to_owned)
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_completed_once_and_the_owners_choices_stand() {
        let old = "STOP\n/runtime/\n/shifts/*/runtime/\nnotes/";
        let whole = completed(old).expect("the filed shifts are not covered");
        assert!(whole.starts_with("STOP\n/runtime/\n/shifts/*/runtime/\nnotes/\n"));
        assert!(whole.contains("\n/archive/*/runtime/\n"));
        assert_eq!(completed(&whole), None);
        let chosen = "!/archive/*/runtime/\n# /archive/*/receipts/*/\n";
        let whole = completed(chosen).expect("the rest is added");
        assert_eq!(whole.matches("/archive/*/runtime/").count(), 1);
        assert_eq!(whole.matches("/archive/*/receipts/*/").count(), 1);
        assert_eq!(completed("").as_deref(), Some(SHIPPED));
        assert!(!completed("runtime/\n")
            .expect("the rest")
            .contains("/runtime/"));
        let shared = format!("/*\n{BEGIN}\n!/shifts/\n# nightshift sharing — end\n");
        let whole = completed(&shared).expect("the filed shifts are not covered");
        assert!(whole.contains("\n/archive/*/runtime/\n"), "{whole}");
        assert!(!whole.contains("\n/runtime/\n"), "{whole}");
    }
}
