//! Elevation patterns as the guards match them: chosen from the effective rules, and matched with
//! `grep -E`, the engine every guard uses, so a pattern means the same thing everywhere.

use crate::system::process::{Command, Run as _, Stdio};
use std::io::Write as _;

use nightshift_domain::elevation;
use nightshift_domain::rules::Kind;

use crate::project::site::Site;
use crate::rules::rules_loader::{in_force, json_text};

/// Every category's pattern, in the fixed category order.
#[must_use]
pub fn patterns(site: &Site) -> Vec<(&'static str, String)> {
    let rules = in_force(site);
    elevation::all(|category| {
        rules.as_ref()?.rows.iter().find_map(|r| {
            (r.p1 == "elevation" && r.p2 == category && r.p3 == "pattern" && r.kind == Kind::String)
                .then(|| elevation::scrub(&json_text(&r.value)))
        })
    })
}

/// How often `grep` is asked before it counts as one that cannot run: a busy computer refuses to
/// start a program for a moment.
const ASKED: usize = 3;

/// Which of `lines` the extended regular expression matches; `None` when `grep -E` refuses the
/// pattern or cannot run.
#[must_use]
pub fn matches(pattern: &str, lines: &[String]) -> Option<Vec<bool>> {
    matches_case(pattern, lines, false)
}

/// `matches`, ignoring case as `grep -iE` does when `insensitive`. The pattern is handed over in a
/// file: the `grep` of Git for Windows reads its command line as a shell would, quotes and
/// brackets included, and would match something else.
#[must_use]
pub fn matches_case(pattern: &str, lines: &[String], insensitive: bool) -> Option<Vec<bool>> {
    let (code, out) = (0..ASKED).find_map(|_| grep(pattern, lines, insensitive))?;
    if code > 1 {
        return None;
    }
    let mut hit = vec![false; lines.len()];
    for line in String::from_utf8_lossy(&out).lines() {
        let n: usize = line.split_once(':')?.0.parse().ok()?;
        *hit.get_mut(n.checked_sub(1)?)? = true;
    }
    Some(hit)
}

/// What one `grep` said and the code it ended with; `None` when it could not run to its end.
fn grep(pattern: &str, lines: &[String], insensitive: bool) -> Option<(i32, Vec<u8>)> {
    let scratch = crate::project::scratch::Scratch::new(&crate::system::env::temp_dir()).ok()?;
    let file = scratch.path().join("pattern");
    crate::system::fs::write(&file, format!("{pattern}\n")).ok()?;
    let mut child = Command::new("grep")
        .arg(if insensitive { "-niE" } else { "-nE" })
        .arg("-f")
        .arg(&file)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut input = lines.join("\n");
    if !input.is_empty() {
        input.push('\n');
    }
    // One that refuses the pattern ends without reading, and its code says so.
    let written = child.stdin.take()?.write_all(input.as_bytes());
    let out = child.wait_with_output().ok()?;
    let code = out.status.code()?;
    (code > 1 || written.is_ok()).then_some((code, out.stdout))
}

/// Why a refused pattern is not at fault: this system can check none. `None` where it can.
#[must_use]
pub fn unchecked() -> Option<String> {
    matches("x", &[]).is_none().then(|| {
        format!(
            "no pattern can be checked: grep does not start, or nothing can be written in {}",
            crate::system::env::temp_dir().display()
        )
    })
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

    /// The rules template Setup copies into a workspace.
    const TEMPLATE: &str =
        include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json");

    fn template_matches(category: &str, command: &str) -> bool {
        let rules: serde_json::Value =
            serde_json::from_str(TEMPLATE).expect("the template is JSON");
        let pattern = rules["elevation"][category]["pattern"]
            .as_str()
            .unwrap_or_else(|| panic!("the template carries no pattern for {category}"));
        matches(pattern, &[command.to_owned()])
            .unwrap_or_else(|| panic!("grep -E refuses the template's {category} pattern"))[0]
    }

    #[test]
    fn the_template_patterns_match_the_commands_they_name_and_leave_ordinary_work_alone() {
        let elevated = [
            ("sudo", "sudo apt-get install ripgrep"),
            ("sudo", "/usr/bin/sudo id"),
            ("sudo", "sudo;id"),
            ("sudo", "sh -c 'sudo apt-get install -y jq'"),
            ("sudo", "eval 'sudo id'"),
            ("containers", "docker compose up -d"),
            ("containers", "docker run alpine"),
            ("containers", "docker create alpine"),
            ("containers", "docker start web"),
            ("containers", "docker build ."),
            ("containers", "podman run alpine"),
            (
                "containers",
                "curl --unix-socket /var/run/docker.sock http://localhost/info",
            ),
            ("global-packages", "npm install -g pnpm"),
            ("global-packages", "pip3 install --user black"),
            ("global-packages", "pip install black"),
            ("global-packages", "cargo install ripgrep"),
            ("global-packages", "go install example.com/cmd@latest"),
            ("global-packages", "brew install shellcheck"),
            ("global-packages", "apt-get upgrade jq"),
            (
                "containers",
                "docker compose -f dev.yml --profile web up -d",
            ),
            ("global-packages", "npm install pnpm -g"),
            ("global-packages", "npm -g install pnpm"),
            ("global-packages", "pnpm add --global tsx"),
            ("daemons", "systemctl start postgres"),
            ("daemons", "systemctl --user restart web"),
            ("daemons", "service nginx restart"),
            ("external-services", "gh auth login"),
        ];
        for (category, command) in elevated {
            assert!(
                template_matches(category, command),
                "the {category} pattern misses `{command}`"
            );
        }
        let ordinary = [
            ("containers", "docker ps"),
            ("containers", "docker logs web"),
            ("containers", "npm test"),
            ("containers", "docker compose -f dev.yml ps"),
            ("global-packages", "brew list"),
            ("global-packages", "npm install --save-dev vitest"),
            ("global-packages", "npm install; git log -g"),
            ("daemons", "systemctl --user status web"),
            ("daemons", "service nginx status"),
            ("sudo", "psql -h localhost -c \"select 1\""),
            ("daemons", "pytest tests/"),
        ];
        for (category, command) in ordinary {
            assert!(
                !template_matches(category, command),
                "the {category} pattern stops `{command}`"
            );
        }
    }
}
