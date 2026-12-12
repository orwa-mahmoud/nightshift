//! Elevation patterns as the guards match them: chosen from the effective rules, and matched with
//! `grep -E`, the engine every guard uses, so a pattern means the same thing everywhere.

use std::io::Write as _;
use std::process::{Command, Stdio};

use nightshift_domain::elevation;
use nightshift_domain::rules::Kind;

use crate::decisions::ParkNotice;
use crate::rules_loader::{json_text, load, Strictness};
use crate::site::Site;

/// Every category's pattern, in the fixed category order.
#[must_use]
pub fn patterns(site: &Site) -> Vec<(&'static str, String)> {
    let rules = site
        .path("rules")
        .filter(|p| p.is_file())
        .and_then(|_| load(site, Strictness::Lenient, &ParkNotice).ok());
    elevation::all(|category| {
        rules.as_ref()?.rows.iter().find_map(|r| {
            (r.p1 == "elevation" && r.p2 == category && r.p3 == "pattern" && r.kind == Kind::String)
                .then(|| elevation::scrub(&json_text(&r.value)))
        })
    })
}

/// Which of `lines` the extended regular expression matches; `None` when `grep -E` refuses the
/// pattern or cannot run.
#[must_use]
pub fn matches(pattern: &str, lines: &[String]) -> Option<Vec<bool>> {
    matches_case(pattern, lines, false)
}

/// `matches`, ignoring case as `grep -iE` does when `insensitive`.
#[must_use]
pub fn matches_case(pattern: &str, lines: &[String], insensitive: bool) -> Option<Vec<bool>> {
    let mut child = Command::new("grep")
        .args([if insensitive { "-niE" } else { "-nE" }, "-e", pattern])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut input = lines.join("\n");
    if !input.is_empty() {
        input.push('\n');
    }
    child.stdin.take()?.write_all(input.as_bytes()).ok()?;
    let out = child.wait_with_output().ok()?;
    if out.status.code()? > 1 {
        return None;
    }
    let mut hit = vec![false; lines.len()];
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let n: usize = line.split_once(':')?.0.parse().ok()?;
        *hit.get_mut(n.checked_sub(1)?)? = true;
    }
    Some(hit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grep_marks_the_matching_lines_and_refuses_a_broken_pattern() {
        let lines = vec!["a sudo b".to_owned(), "plain".to_owned()];
        assert_eq!(
            matches("(^|[[:space:]])sudo", &lines),
            Some(vec![true, false])
        );
        assert_eq!(matches("(", &lines), None);
        assert_eq!(matches("x", &[]), Some(vec![]));
    }
}
