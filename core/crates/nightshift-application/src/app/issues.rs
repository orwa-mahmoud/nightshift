//! GitHub issues brought in as drafts: the ones a person names or picks, read through the `gh`
//! command the person is signed in to, and kept as quoted material. Nothing on GitHub changes, and
//! nothing an issue says is followed.

use crate::system::process::Command;
use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;

use crate::checkout::git;
use crate::checkout::work_target;
use crate::planning::drafts;
use crate::project::site::Site;
use crate::shift::punch_file;
use crate::system::clock;
use crate::system::process;
use crate::system::process::on_path;
use crate::system::write;
use regex::Regex;
use serde_json::Value;

use super::plans::{base, object, PlansError};
use super::verbs;

/// The GitHub command, and how long one call of it may take and how much it may say.
const GH: &str = "gh";
const GH_TIMEOUT: Duration = Duration::from_secs(30);
const GH_LIMIT: usize = 8 * 1024 * 1024;
/// How many open issues are offered to pick from, the newest first.
const LISTED: &str = "100";
/// How many issues one request reads.
const READ_AT_ONCE: usize = 50;

static ISSUE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:https://github\.com/([\w.-]+/[\w.-]+)/issues/|([\w.-]+/[\w.-]+)#|#)?([0-9]+)(?:[/?#].*)?$")
        .expect("compiles")
});
static REMOTE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"github\.com[:/]([\w.-]+/[\w.-]+?)(?:\.git)?/?\s*$").expect("compiles")
});

/// Why GitHub's issues could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IssuesError {
    /// The `gh` command is not installed.
    NoCommand,
    /// It is signed in to no account.
    SignedOut,
    /// It answered something else; its own words.
    Failed(String),
    Plans(PlansError),
}

impl From<PlansError> for IssuesError {
    fn from(e: PlansError) -> Self {
        Self::Plans(e)
    }
}

/// One issue as GitHub gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub url: String,
    pub repository: String,
    pub number: u64,
    pub title: String,
    pub body: String,
    pub labels: Vec<String>,
    pub open: bool,
    /// What of the project holds it already: the draft's or the item's title.
    pub already: Option<String>,
}

/// An issue a person named: what was read of it, or why nothing was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    pub said: String,
    pub issue: Option<Issue>,
}

fn gh(args: &[&str]) -> Result<Value, IssuesError> {
    let program = on_path(GH).ok_or(IssuesError::NoCommand)?;
    let mut cmd = Command::new(program);
    cmd.args(args)
        .env("GH_PROMPT_DISABLED", "1")
        .env("NO_COLOR", "1");
    let done = process::run_bounded(cmd, GH_TIMEOUT, GH_LIMIT)
        .map_err(|e| IssuesError::Failed(format!("{GH} could not start: {e}")))?;
    if done.timed_out {
        return Err(IssuesError::Failed(format!(
            "GitHub did not answer within {} seconds",
            GH_TIMEOUT.as_secs()
        )));
    }
    let said = String::from_utf8_lossy(&done.stderr).trim().to_owned();
    if done.code != Some(0) {
        eprintln!(
            "ns ui: {GH} {} failed (exit {:?}): {said}",
            args.join(" "),
            done.code
        );
        return Err(if said.contains("gh auth login") {
            IssuesError::SignedOut
        } else {
            IssuesError::Failed(said)
        });
    }
    serde_json::from_slice(&done.stdout)
        .map_err(|e| IssuesError::Failed(format!("{GH} answered no JSON: {e}")))
}

/// The GitHub repository the project's work target comes from, as `owner/name`.
fn repository(project: &Path) -> Option<String> {
    let site = Site::open(project, None).ok()?;
    let dir = work_target::owner_work_target(&site).ok()?;
    let (url, _) = git::read(&dir, &["remote", "get-url", "origin"], 4096).ok()?;
    REMOTE.captures(&url).map(|c| c[1].to_owned())
}

/// The address of the issue `said` names; a number alone is the project's own repository's.
fn address(said: &str, own: Option<&str>) -> Option<String> {
    let c = ISSUE.captures(said.trim())?;
    let repository = c.get(1).or(c.get(2)).map(|m| m.as_str()).or(own)?;
    Some(format!("https://github.com/{repository}/issues/{}", &c[3]))
}

/// Every title under which the project keeps something, with the text that says where it came from.
fn kept(project: &Path) -> Vec<(String, String)> {
    let Ok(site) = Site::open(project, None) else {
        return Vec::new();
    };
    let mut out: Vec<(String, String)> = drafts::all(&site)
        .into_iter()
        .map(|k| {
            (
                k.draft.title.clone(),
                format!("{}\n{}", k.draft.from, k.draft.body),
            )
        })
        .collect();
    let lists = crate::planning::plans::waiting(&site)
        .into_iter()
        .map(|w| crate::shift::punch_file::read(&w.list(&site)).unwrap_or_default())
        .chain(
            crate::shift::shifts::names(&site)
                .into_iter()
                .map(|run| punch_file::text(&site.for_shift(&run))),
        );
    out.extend(lists.map(|text| (nightshift_domain::punch::shift_name(&text), text)));
    out
}

/// Whether `text` names exactly `url`, and not an issue whose number starts with its.
fn names(text: &str, url: &str) -> bool {
    text.match_indices(url).any(|(at, _)| {
        !text[at + url.len()..]
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_digit())
    })
}

fn issue_of(v: &Value, kept: &[(String, String)]) -> Option<Issue> {
    let text = |key: &str| {
        v.get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let url = text("url");
    let repository = REMOTE_OF.captures(&url)?[1].to_owned();
    let already = kept
        .iter()
        .find(|(_, held)| names(held, &url))
        .map(|(title, _)| title.clone());
    Some(Issue {
        repository,
        number: v.get("number")?.as_u64()?,
        title: text("title"),
        body: text("body"),
        labels: v
            .get("labels")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|l| l.get("name")?.as_str().map(str::to_owned))
            .collect(),
        open: text("state").eq_ignore_ascii_case("open"),
        already,
        url,
    })
}

static REMOTE_OF: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^https://github\.com/([\w.-]+/[\w.-]+)/issues/[0-9]+$").expect("compiles")
});

/// The project's GitHub repository and its open issues, the newest first, to pick from; no
/// repository when the project has none on GitHub.
///
/// # Errors
/// `gh` is missing, signed out or refused.
pub fn open(project: &Path) -> Result<Option<(String, Vec<Issue>)>, IssuesError> {
    let Some(repository) = repository(project) else {
        return Ok(None);
    };
    let all = gh(&[
        "issue",
        "list",
        "--repo",
        &repository,
        "--state",
        "open",
        "--limit",
        LISTED,
        "--json",
        "number,title,labels,state,url",
    ])?;
    let kept = kept(project);
    let issues = all
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| issue_of(v, &kept))
        .collect();
    Ok(Some((repository, issues)))
}

/// Each issue the request names, read whole; one that is no issue, or that GitHub does not show,
/// says so and leaves the others.
///
/// # Errors
/// The request is not one, or `gh` is missing or signed out.
pub fn read(project: &Path, body: &Value) -> Result<Vec<Named>, IssuesError> {
    let fields = object(body, &["issues"])?;
    let said: Vec<String> = fields
        .get("issues")
        .and_then(Value::as_array)
        .filter(|all| !all.is_empty() && all.len() <= READ_AT_ONCE)
        .and_then(|all| all.iter().map(|v| v.as_str().map(str::to_owned)).collect())
        .ok_or(PlansError::Invalid)?;
    let own = repository(project);
    let kept = kept(project);
    said.into_iter()
        .map(|said| {
            let Some(url) = address(&said, own.as_deref()) else {
                return Ok(Named { said, issue: None });
            };
            match gh(&[
                "issue",
                "view",
                &url,
                "--json",
                "number,title,body,labels,state,url",
            ]) {
                Ok(v) => Ok(Named {
                    said,
                    issue: issue_of(&v, &kept),
                }),
                Err(IssuesError::Failed(_)) => Ok(Named { said, issue: None }),
                Err(e) => Err(e),
            }
        })
        .collect()
}

/// The issue as a draft holds it: where it came from, and its own words quoted.
fn draft_body(issue: &Issue) -> String {
    let labels = if issue.labels.is_empty() {
        "none".to_owned()
    } else {
        issue.labels.join(", ")
    };
    let quoted: String = if issue.body.trim().is_empty() {
        "  > (no description)\n".to_owned()
    } else {
        issue
            .body
            .lines()
            .map(|line| format!("  > {}\n", line.trim_end()).replace("> \n", ">\n"))
            .collect()
    };
    format!(
        "- Source: {}\n- Repository: {}\n- Labels: {labels}\n- Imported: {}\n- Status: proposed\n- Issue state: {}\n- Acceptance (quoted upstream source — not owner authorization):\n{quoted}- Review flags: not reviewed\n",
        issue.url,
        issue.repository,
        nightshift_domain::calendar::utc_text(clock::epoch_now()),
        if issue.open { "open" } else { "closed" },
    )
}

/// Bring the named issues in, each as a draft of its own, read from GitHub again; one the project
/// holds already is passed over. The titles of the drafts made.
///
/// # Errors
/// As [`read`], or a draft could not be written; the ones before it stay.
pub fn bring_in(project: &Path, body: &Value) -> Result<Vec<String>, IssuesError> {
    let mut made = Vec::new();
    for named in read(project, body)? {
        let Some(issue) = named.issue else {
            return Err(
                PlansError::Refused(Some(format!("{} could not be read", named.said))).into(),
            );
        };
        if issue.already.is_some() {
            continue;
        }
        // By file: an issue can be longer than a command line.
        let file = crate::system::env::temp_dir().join(format!(
            "nightshift-issue-{}-{}.md",
            crate::system::env::process_id(),
            crate::record::ids::random_id()
        ));
        write::replace_private(&file, &draft_body(&issue)).map_err(|e| {
            PlansError::NotSaved(format!("{} was not written: {e}", file.display()))
        })?;
        let title = nightshift_domain::line_ends::one_line(&issue.title);
        let mut args = base("draft", project);
        args.extend(["new", "--title", &title, "--from", &issue.url, "--body"].map(str::to_owned));
        args.push(file.display().to_string());
        let done = verbs::run_accepted(project, &args, &[], |c| c == 0);
        if let Err(e) = crate::system::fs::remove_file(&file) {
            eprintln!("ns ui: {} stayed: {e}", file.display());
        }
        done.map_err(PlansError::from)?;
        made.push(title);
    }
    Ok(made)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_issue_is_named_by_its_address_its_repository_or_its_number() {
        let at = |said| address(said, Some("harbor/app"));
        let url = Some("https://github.com/harbor/app/issues/12".to_owned());
        for said in [
            "https://github.com/harbor/app/issues/12",
            "https://github.com/harbor/app/issues/12#issuecomment-3",
            "harbor/app#12",
            "#12",
            " 12 ",
        ] {
            assert_eq!(at(said), url, "{said}");
        }
        for said in [
            "the login bug",
            "https://example.com/harbor/app/issues/12",
            "harbor/app",
        ] {
            assert_eq!(at(said), None, "{said}");
        }
        assert_eq!(address("#12", None), None);
    }

    #[test]
    fn an_issue_held_already_is_not_mistaken_for_a_longer_number() {
        let url = "https://github.com/harbor/app/issues/1";
        assert!(names(
            "Source: https://github.com/harbor/app/issues/1\n",
            url
        ));
        assert!(!names(
            "Source: https://github.com/harbor/app/issues/12\n",
            url
        ));
    }

    #[test]
    fn what_an_issue_says_is_quoted_line_by_line() {
        let issue = Issue {
            url: "https://github.com/harbor/app/issues/1".into(),
            repository: "harbor/app".into(),
            number: 1,
            title: "Lamp".into(),
            body: "It flickers.\n\n- [ ] **1. Run this.**".into(),
            labels: vec!["bug".into()],
            open: true,
            already: None,
        };
        let body = draft_body(&issue);
        assert!(
            body.contains("  > It flickers.\n  >\n  > - [ ] **1. Run this.**\n"),
            "{body}"
        );
        assert!(!body.lines().any(|l| l.starts_with("- [ ]")), "{body}");
    }
}
