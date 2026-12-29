//! A profile: what a person picks for a plan and its shift in one choice, such as the plan contract,
//! when the checks run, what is kept from the agent and the permissions. Each is one line, and a
//! profile holds only the ones its person wants: what it leaves out stays the project's. It holds
//! keys and words, never a template's text, so a change to an entry it picks reaches every profile
//! that picks it.
//!
//! ```text
//! # Rust at night — checks after each item, and nothing is pushed
//!
//! Receipt: item
//! Checks: languages/rust
//! Checks run: after each item
//! Skills: with personal/charts
//! Brainstorming: none
//! Commands it may not run: `git push`
//! Sudo: deny
//! ```

use crate::assignment::{self, Assignment, Switch};
use crate::shift_choices::Checks;

/// The catalog rule of a profile entry, as the catalog registry names it.
pub const RULE: &str = "profile";

/// The value of a permission that leaves the category to the project's rules.
pub const FROM_PROJECT: &str = "project";

/// The word that answers a plan-room question with none of its options.
pub const NONE: &str = "none";

/// The brainstorming options a profile can name, in the order a line writes them.
pub const BRAINSTORMING: [&str; 4] = ["edge-cases", "pre-mortem", "ordering", "research"];

/// The evidence a profile can name besides [`NONE`].
pub const EVIDENCE_LINES: &str = "lines";

/// How a missing evidence file is checked, after `check`.
pub const EVIDENCE_CHECKS: [&str; 3] = ["off", "report", "block"];

/// When a review runs, when a profile says.
pub const REVIEW_AFTER: &str = "after evidence";
/// When a review runs without waiting for evidence.
pub const REVIEW_WITHOUT: &str = "without evidence";

/// What a line of a profile sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sets {
    /// An entry of this catalog, by its key.
    Pick(&'static str),
    /// When the checks run.
    Checks,
    /// What is kept from the agent, beside what the project keeps: the rule it adds to.
    Kept(&'static str),
    /// The policy of an elevation category.
    Permission,
    /// The skills the shift's Coordinator works with.
    Skills,
    /// How the plan is brainstormed.
    Brainstorm,
    /// Whether items get evidence lines, and how a missing file is checked.
    Evidence,
    /// Whether each finished item is reviewed, when, and by whom.
    Review,
}

/// One line a profile holds, each optional: the fact the code reads, the words that open the line,
/// and what it sets. What a profile leaves out is the project's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Line {
    pub fact: &'static str,
    pub opens: &'static str,
    pub sets: Sets,
}

const fn line(fact: &'static str, opens: &'static str, sets: Sets) -> Line {
    Line { fact, opens, sets }
}

/// The lines of a profile, in the order an entry writes them.
pub const LINES: [Line; 18] = [
    line("planItem", "Plan item:", Sets::Pick("plan-items")),
    line(
        "planContract",
        "Plan contract:",
        Sets::Pick("plan-contracts"),
    ),
    line("receipt", "Receipt:", Sets::Pick("receipts")),
    line(
        "morningReport",
        "Morning report:",
        Sets::Pick("morning-reports"),
    ),
    line("gates", "Checks:", Sets::Pick("gates")),
    line("checks", "Checks run:", Sets::Checks),
    line(
        "forbiddenCommands",
        "Commands it may not run:",
        Sets::Kept("forbiddenCommands"),
    ),
    line(
        "neverCommitPatterns",
        "Text it may not commit:",
        Sets::Kept("neverCommitPatterns"),
    ),
    line(
        "protectedDirs",
        "Folders Git never touches:",
        Sets::Kept(FOLDERS),
    ),
    line("sudo", "Sudo:", Sets::Permission),
    line("containers", "Containers:", Sets::Permission),
    line("global-packages", "Global packages:", Sets::Permission),
    line("daemons", "Daemons:", Sets::Permission),
    line("external-services", "External services:", Sets::Permission),
    line("skills", "Skills:", Sets::Skills),
    line("brainstorming", "Brainstorming:", Sets::Brainstorm),
    line("evidence", "Evidence:", Sets::Evidence),
    line("review", "Review:", Sets::Review),
];

/// The rule that lists folders by name; every other one a profile adds to is a pattern.
const FOLDERS: &str = "protectedDirs";

/// Every fact a profile entry holds, as the catalog form edits them.
pub const FACTS: [&str; LINES.len()] = {
    let mut facts = [""; LINES.len()];
    let mut at = 0;
    while at < LINES.len() {
        facts[at] = LINES[at].fact;
        at += 1;
    }
    facts
};

/// Whether `fact` is a section for the plan. Every other fact of a profile is for the shift.
#[must_use]
pub fn of_plan(fact: &str) -> bool {
    matches!(
        fact,
        "planItem" | "planContract" | "gates" | "skills" | "brainstorming" | "evidence" | "review"
    )
}

/// What the project keeps from the agent at `rule` with what a profile adds, so neither is lost.
#[must_use]
pub fn kept_with(rule: &str, project: &str, added: &str) -> String {
    let (project, added) = (project.trim(), added.trim());
    if project.is_empty() || project == added {
        return added.to_owned();
    }
    if added.is_empty() {
        return project.to_owned();
    }
    if rule != FOLDERS {
        return format!("{project}|{added}");
    }
    let mut all: Vec<&str> = Vec::new();
    for name in [project, added]
        .iter()
        .flat_map(|names| names.split([' ', '|']))
    {
        if !name.is_empty() && !all.contains(&name) {
            all.push(name);
        }
    }
    all.join(" ")
}

/// What a profile says of one elevation category.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permission {
    Allow,
    Deny,
    /// The project's rules decide.
    Project,
}

impl Permission {
    /// The permission `word` names; `None` for any other word.
    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "allow" => Some(Self::Allow),
            "deny" => Some(Self::Deny),
            FROM_PROJECT => Some(Self::Project),
            _ => None,
        }
    }

    /// The word a profile writes, which is also the rules' policy for allow and deny.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Deny => "deny",
            Self::Project => FROM_PROJECT,
        }
    }
}

/// The evidence a profile holds for a plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Evidence {
    /// The words the line holds, as a profile writes them.
    pub words: String,
    /// How a missing evidence file is checked, when the line names it: `off`, `report` or `block`.
    pub check: Option<String>,
}

/// The review a profile holds for a plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskedReview {
    /// The words the line holds, as a profile writes them.
    pub words: String,
    /// Who reviews, when the line names them.
    pub reviewer: Option<String>,
}

/// What a profile entry says; what it leaves out is not here.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Profile {
    /// The key it picks in each catalog, by the catalog's name.
    pub picks: Vec<(&'static str, String)>,
    /// When the checks run.
    pub checks: Option<Checks>,
    /// What it keeps from the agent, by the rule it adds to.
    pub kept: Vec<(&'static str, String)>,
    /// The categories it speaks of.
    pub permissions: Vec<(&'static str, Permission)>,
    /// The skills the shift's Coordinator works with, in the order written.
    pub skills: Vec<Switch>,
    /// How the plan is brainstormed, as the line writes it.
    pub brainstorming: Option<String>,
    /// The evidence the plan takes.
    pub evidence: Option<Evidence>,
    /// The review the plan takes.
    pub review: Option<AskedReview>,
}

impl Profile {
    /// The key the profile picks in `catalog`.
    #[must_use]
    pub fn pick(&self, catalog: &str) -> Option<&str> {
        self.picks
            .iter()
            .find(|(c, _)| *c == catalog)
            .map(|(_, key)| key.as_str())
    }

    /// The policy the profile gives `category`, when it gives one: `allow` or `deny`.
    #[must_use]
    pub fn policy(&self, category: &str) -> Option<&'static str> {
        self.permissions
            .iter()
            .find(|(c, p)| *c == category && *p != Permission::Project)
            .map(|(_, p)| p.word())
    }

    /// What the profile adds to what the project keeps from the agent at `rule`.
    #[must_use]
    pub fn keeps(&self, rule: &str) -> Option<&str> {
        self.kept
            .iter()
            .find(|(r, _)| *r == rule)
            .map(|(_, added)| added.as_str())
    }

    /// Whether this profile holds any section for the plan. A profile that holds only shift
    /// sections answers false, even when the project's profile would fill the rest.
    #[must_use]
    pub fn for_plan(&self) -> bool {
        self.picks.iter().any(|(catalog, _)| {
            LINES
                .iter()
                .any(|l| matches!(l.sets, Sets::Pick(c) if c == *catalog) && of_plan(l.fact))
        }) || !self.skills.is_empty()
            || self.brainstorming.is_some()
            || self.evidence.is_some()
            || self.review.is_some()
    }

    /// The skills the profile switches on, in order.
    pub fn skills_on(&self) -> impl Iterator<Item = &crate::skill::SkillRef> {
        self.skills.iter().filter(|s| s.on).map(|s| &s.skill)
    }

    /// The `Decided:` lines the plan room already skips, for each plan-room answer this profile
    /// holds.
    #[must_use]
    pub fn decided(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(said) = &self.brainstorming {
            if said == NONE {
                out.push(format!("Decided: planning depth — {NONE}"));
            } else {
                for option in said.split(", ") {
                    out.push(format!("Decided: {option}"));
                }
            }
        }
        if let Some(evidence) = &self.evidence {
            out.push(format!("Decided: evidence — {}", evidence.words));
        }
        if let Some(review) = &self.review {
            out.push(format!("Decided: review — {}", review.words));
        }
        out
    }

    /// This profile, a plan's, with what it leaves out as `project`, the project's profile, has it.
    /// What either keeps from the agent stays kept.
    #[must_use]
    pub fn over(mut self, project: &Self) -> Self {
        for (catalog, key) in &project.picks {
            if self.pick(catalog).is_none() {
                self.picks.push((catalog, key.clone()));
            }
        }
        for (rule, kept) in &project.kept {
            match self.kept.iter_mut().find(|(r, _)| r == rule) {
                Some((_, own)) => *own = kept_with(rule, kept, own),
                None => self.kept.push((rule, kept.clone())),
            }
        }
        for (category, permission) in &project.permissions {
            if !self.permissions.iter().any(|(c, _)| c == category) {
                self.permissions.push((category, *permission));
            }
        }
        self.checks = self.checks.or(project.checks);
        if self.skills.is_empty() {
            self.skills.clone_from(&project.skills);
        }
        if self.brainstorming.is_none() {
            self.brainstorming.clone_from(&project.brainstorming);
        }
        if self.evidence.is_none() {
            self.evidence.clone_from(&project.evidence);
        }
        if self.review.is_none() {
            self.review.clone_from(&project.review);
        }
        self
    }

    /// How a missing evidence file is checked, when the profile's evidence line says.
    #[must_use]
    pub fn evidence_check(&self) -> Option<&str> {
        self.evidence.as_ref()?.check.as_deref()
    }
}

/// The value on the first of `lines` that opens with `l`; a pattern stands in backticks, which are
/// not part of it.
fn value<'a>(lines: &'a [String], l: &Line) -> Option<&'a str> {
    let held = lines
        .iter()
        .find_map(|line| line.strip_prefix(l.opens))
        .map(|v| v.trim_matches([' ', '\t']))?;
    let quoted = matches!(l.sets, Sets::Kept(_))
        .then(|| held.strip_prefix('`')?.strip_suffix('`'))
        .flatten();
    Some(quoted.map_or(held, str::trim))
}

/// The brainstorming `said` names: `none`, or one or more of the options, each once.
///
/// # Errors
/// The words name nothing the plan room asks, in words a person reads.
pub fn brainstorming(said: &str) -> Result<String, String> {
    let said = said.trim();
    if said.eq_ignore_ascii_case(NONE) {
        return Ok(NONE.to_owned());
    }
    let mut picked = Vec::new();
    for part in said.split(',') {
        let word = part.trim().to_ascii_lowercase();
        if word.is_empty() || word == NONE || !BRAINSTORMING.contains(&word.as_str()) {
            return Err(format!(
                "Brainstorming is {NONE}, or one or more of {}, each once",
                BRAINSTORMING.join(", ")
            ));
        }
        if !picked.iter().any(|held| held == &word) {
            picked.push(word);
        }
    }
    if picked.is_empty() {
        return Err("Brainstorming names nothing".to_owned());
    }
    Ok(BRAINSTORMING
        .iter()
        .filter(|option| picked.iter().any(|held| held == *option))
        .copied()
        .collect::<Vec<_>>()
        .join(", "))
}

/// The evidence `said` names: `none`, `lines`, or `lines` with `check` and `off`, `report` or
/// `block`.
///
/// # Errors
/// The words name nothing the plan room asks, in words a person reads.
pub fn evidence(said: &str) -> Result<Evidence, String> {
    let lower = said.trim().to_ascii_lowercase();
    if lower == NONE {
        return Ok(Evidence {
            words: NONE.to_owned(),
            check: None,
        });
    }
    let (head, rest) = lower
        .split_once(',')
        .map_or((lower.as_str(), None), |(head, rest)| {
            (head.trim(), Some(rest.trim()))
        });
    if head != EVIDENCE_LINES {
        return Err(format!(
            "Evidence is {NONE}, {EVIDENCE_LINES}, or {EVIDENCE_LINES} with check {}",
            EVIDENCE_CHECKS.join(", ")
        ));
    }
    let check = match rest {
        None => None,
        Some(rest) => {
            let Some(word) = rest.strip_prefix("check ").map(str::trim) else {
                return Err(format!(
                    "Evidence is {NONE}, {EVIDENCE_LINES}, or {EVIDENCE_LINES} with check {}",
                    EVIDENCE_CHECKS.join(", ")
                ));
            };
            if !EVIDENCE_CHECKS.contains(&word) {
                return Err(format!("Evidence check is {}", EVIDENCE_CHECKS.join(", ")));
            }
            Some(word.to_owned())
        }
    };
    let words = match &check {
        Some(check) => format!("{EVIDENCE_LINES}, check {check}"),
        None => EVIDENCE_LINES.to_owned(),
    };
    Ok(Evidence { words, check })
}

/// The words a Review line takes.
fn review_shape() -> String {
    format!(
        "Review is {NONE}, {REVIEW_AFTER} or {REVIEW_WITHOUT}, each optionally followed by who reviews"
    )
}

/// The review `said` names: `none`, `after evidence` or `without evidence`, each optionally with
/// who reviews, or who reviews alone.
///
/// # Errors
/// The words name nothing the plan room asks, in words a person reads.
pub fn review(said: &str) -> Result<AskedReview, String> {
    let said = said.trim();
    if said.eq_ignore_ascii_case(NONE) {
        return Ok(AskedReview {
            words: NONE.to_owned(),
            reviewer: None,
        });
    }
    let (timing, who) = said.split_once(',').map_or((said, None), |(timing, who)| {
        (timing.trim_end(), Some(who.trim()))
    });
    let timing = [REVIEW_AFTER, REVIEW_WITHOUT]
        .into_iter()
        .find(|known| timing.eq_ignore_ascii_case(known))
        .ok_or_else(review_shape)?;
    match who {
        None => Ok(AskedReview {
            words: timing.to_owned(),
            reviewer: None,
        }),
        Some(who) if who.is_empty() || who.eq_ignore_ascii_case(NONE) => Err(review_shape()),
        Some(who) => Ok(AskedReview {
            words: format!("{timing}, {who}"),
            reviewer: Some(who.to_owned()),
        }),
    }
}

/// The words a profile writes for `skills`.
fn skills_words(skills: &[Switch]) -> String {
    Assignment {
        skills: skills.to_vec(),
        ..Assignment::default()
    }
    .to_string()
}

/// What the profile in `text` says; a line it lacks, or whose words it does not know, is left out.
#[must_use]
pub fn read(text: &str) -> Profile {
    let lines = crate::catalog::prose_lines(text);
    let mut profile = Profile::default();
    for l in &LINES {
        let Some(said) = value(&lines, l).filter(|v| !v.is_empty()) else {
            continue;
        };
        match l.sets {
            Sets::Pick(catalog) => profile.picks.push((catalog, said.to_owned())),
            Sets::Checks => profile.checks = Checks::parse(said),
            Sets::Kept(rule) => profile.kept.push((rule, said.to_owned())),
            Sets::Permission => {
                if let Some(permission) = Permission::parse(said) {
                    profile.permissions.push((l.fact, permission));
                }
            }
            Sets::Skills => {
                if let Ok(skills) = assignment::switches(said) {
                    profile.skills = skills;
                }
            }
            Sets::Brainstorm => profile.brainstorming = brainstorming(said).ok(),
            Sets::Evidence => profile.evidence = evidence(said).ok(),
            Sets::Review => profile.review = review(said).ok(),
        }
    }
    profile
}

/// Every fact of the profile in `text` that it states, by name, as the catalog form shows them.
#[must_use]
pub fn facts(text: &str) -> Vec<(&'static str, String)> {
    let lines = crate::catalog::prose_lines(text);
    LINES
        .iter()
        .filter_map(|l| {
            let said = value(&lines, l).filter(|v| !v.is_empty())?;
            // When the checks run, and the plan-room answers, read one way, however the entry words them.
            let shown = match l.sets {
                Sets::Checks => Checks::parse(said).map(|c| c.to_string()),
                Sets::Skills => assignment::switches(said).ok().map(|s| skills_words(&s)),
                Sets::Brainstorm => brainstorming(said).ok(),
                Sets::Evidence => evidence(said).ok().map(|e| e.words),
                Sets::Review => review(said).ok().map(|r| r.words),
                _ => None,
            };
            Some((l.fact, shown.unwrap_or_else(|| said.to_owned())))
        })
        .collect()
}

/// Whether `line` is one a profile reads.
#[must_use]
pub fn holds(line: &str) -> bool {
    LINES.iter().any(|l| line.starts_with(l.opens))
}

/// What `lines`, a profile's prose, gets wrong: a line it gives twice or leaves empty, checks that
/// run at no known time, a permission with a word other than allow, deny or project, skills that
/// are not a list of switches, or a plan-room answer with words it does not take.
#[must_use]
pub fn problems(lines: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for l in &LINES {
        let name = l.opens.trim_end_matches(':');
        if lines
            .iter()
            .filter(|held| held.starts_with(l.opens))
            .count()
            > 1
        {
            out.push(format!("duplicate {name} line"));
        }
        let Some(said) = value(lines, l) else {
            continue;
        };
        match l.sets {
            Sets::Pick(_) if said.is_empty() => out.push(format!("{name} names no entry")),
            Sets::Kept(_) | Sets::Skills | Sets::Brainstorm | Sets::Evidence if said.is_empty() => {
                out.push(format!("{name} names nothing"));
            }
            Sets::Checks if Checks::parse(said).is_none() => out.push(format!(
                "{name} must be never, once, at the end, after each item, after every 3 items or every 30 minutes, with any number"
            )),
            Sets::Permission if Permission::parse(said).is_none() => out.push(format!(
                "{name} must be allow, deny or {FROM_PROJECT}"
            )),
            Sets::Skills => {
                if let Err(why) = assignment::switches(said) {
                    out.push(why);
                }
            }
            Sets::Brainstorm => {
                if let Err(why) = brainstorming(said) {
                    out.push(why);
                }
            }
            Sets::Evidence => {
                if let Err(why) = evidence(said) {
                    out.push(why);
                }
            }
            Sets::Review if said.is_empty() => out.push(format!("{name} names nothing")),
            Sets::Review => {
                if let Err(why) = review(said) {
                    out.push(why);
                }
            }
            _ => {}
        }
    }
    out
}

/// Sets, in `lines` of an entry whose prose lines (comments left out) are `read`, each profile line
/// `fact` speaks of: to the value it gives, or out of the entry with an empty one. A line the entry
/// lacks is added after the heading's block of lines.
pub fn set_lines(
    lines: &mut Vec<String>,
    read: &[(usize, String)],
    fact: &dyn Fn(&str) -> Option<String>,
) {
    let heading = read
        .iter()
        .find(|(_, l)| l.starts_with("# "))
        .map(|(n, _)| *n);
    let mut at = read
        .iter()
        .filter(|(_, l)| holds(l))
        .map(|(n, _)| n + 1)
        .max()
        .or_else(|| heading.map(|n| n + 1))
        .unwrap_or(0);
    let mut opened = read.iter().any(|(_, l)| holds(l));
    let mut out = Vec::new();
    for l in &LINES {
        let Some(v) = fact(l.fact) else { continue };
        let held = read.iter().find(|(_, held)| held.starts_with(l.opens));
        if v.is_empty() {
            out.extend(held.map(|(n, _)| *n));
            continue;
        }
        let line = match l.sets {
            Sets::Kept(_) => format!("{} `{v}`", l.opens),
            _ => format!("{} {v}", l.opens),
        };
        if let Some((n, _)) = held {
            lines[*n] = line;
            continue;
        }
        if !opened {
            lines.insert(at, String::new());
            at += 1;
            opened = true;
        }
        lines.insert(at, line);
        at += 1;
    }
    // Every line added stands after the ones held, so these places are still theirs.
    out.sort_unstable();
    for n in out.into_iter().rev() {
        lines.remove(n);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECOMMENDED: &str = "# Recommended — the shipped picks\n\nPlan item: recommended\nPlan contract: recommended\nReceipt: item\nMorning report: recommended\nSudo: project\nDaemons: deny\n\n## When to use\n\nEvery project.\n";

    #[test]
    fn a_profile_reads_its_picks_and_the_permissions_it_sets() {
        let p = read(RECOMMENDED);
        assert_eq!(p.pick("plan-items"), Some("recommended"));
        assert_eq!(p.pick("receipts"), Some("item"));
        assert_eq!(p.policy("daemons"), Some("deny"));
        assert_eq!(p.policy("sudo"), None, "project leaves it to the rules");
        assert_eq!(
            p.policy("containers"),
            None,
            "a category left out is the project's"
        );
        assert!(p.for_plan());
        assert_eq!(p.skills, []);
        assert_eq!(p.brainstorming, None);
    }

    #[test]
    fn a_profile_holds_only_the_lines_its_person_wants() {
        let text = "# P\n\nReceipt: item\nChecks: languages/rust\nChecks run: after every 3 items\nCommands it may not run: `git push`\n";
        assert_eq!(
            problems(&crate::catalog::prose_lines(text)),
            Vec::<String>::new()
        );
        let p = read(text);
        assert_eq!(p.pick("gates"), Some("languages/rust"));
        assert_eq!(p.pick("plan-items"), None);
        assert_eq!(p.checks, Some(Checks::Items(3)));
        assert_eq!(p.keeps("forbiddenCommands"), Some("git push"));
        assert!(p.for_plan());
    }

    #[test]
    fn a_line_twice_or_with_words_it_does_not_take_is_wrong() {
        let lines = crate::catalog::prose_lines(
            "# P\n\nReceipt: a\nReceipt: b\nChecks run: sometimes\nText it may not commit: ``\nSudo: maybe\n",
        );
        let found = problems(&lines);
        assert_eq!(found.len(), 4, "{found:?}");
        assert!(found.contains(&"duplicate Receipt line".to_owned()));
        assert!(found.contains(&"Text it may not commit names nothing".to_owned()));
        assert!(found.contains(&"Sudo must be allow, deny or project".to_owned()));
    }

    #[test]
    fn a_plans_profile_leaves_the_rest_to_the_projects_and_drops_nothing_it_keeps() {
        let project = read(
            "# Q\n\nReceipt: short\nMorning report: brief\nChecks run: after each item\nCommands it may not run: `rm -rf`\nFolders Git never touches: `.env`\nSudo: deny\nDaemons: deny\n",
        );
        let plan = read(
            "# P\n\nReceipt: item\nCommands it may not run: `git push`\nFolders Git never touches: `.env .aws`\nSudo: project\n",
        )
        .over(&project);
        assert_eq!(plan.pick("receipts"), Some("item"));
        assert_eq!(plan.pick("morning-reports"), Some("brief"));
        assert_eq!(plan.checks, Some(Checks::EachItem));
        assert_eq!(plan.keeps("forbiddenCommands"), Some("rm -rf|git push"));
        assert_eq!(plan.keeps("protectedDirs"), Some(".env .aws"));
        assert_eq!(plan.policy("daemons"), Some("deny"));
        assert_eq!(plan.policy("sudo"), None, "it gives sudo back to the rules");
    }

    #[test]
    fn a_form_takes_a_line_out_and_adds_another() {
        let text = "# P\n\nReceipt: a\nSudo: deny\n\nWords.";
        let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
        let read: Vec<(usize, String)> = lines.iter().cloned().enumerate().collect();
        set_lines(&mut lines, &read, &|f| match f {
            "receipt" => Some(String::new()),
            "forbiddenCommands" => Some("git push".to_owned()),
            _ => None,
        });
        assert_eq!(
            lines.join("\n"),
            "# P\n\nSudo: deny\nCommands it may not run: `git push`\n\nWords."
        );
    }

    #[test]
    fn a_form_sets_a_held_line_in_place_and_adds_a_missing_one_after_the_others() {
        let text = "# P\n\nPlan item: a\n\n## When to use\n\nAlways.";
        let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
        let read: Vec<(usize, String)> = lines.iter().cloned().enumerate().collect();
        set_lines(&mut lines, &read, &|f| match f {
            "planItem" => Some("b".to_owned()),
            "sudo" => Some("deny".to_owned()),
            _ => None,
        });
        assert_eq!(
            lines.join("\n"),
            "# P\n\nPlan item: b\nSudo: deny\n\n## When to use\n\nAlways."
        );
    }

    #[test]
    fn a_form_on_an_entry_without_lines_opens_them_under_the_heading() {
        let mut lines = vec!["# P".to_owned(), String::new(), "Words.".to_owned()];
        let read: Vec<(usize, String)> = lines.iter().cloned().enumerate().collect();
        set_lines(&mut lines, &read, &|f| {
            (f == "receipt").then(|| "item".to_owned())
        });
        assert_eq!(lines.join("\n"), "# P\n\nReceipt: item\n\nWords.");
    }

    #[test]
    fn skills_and_plan_room_answers_are_read_and_written() {
        let text = "# P\n\nSkills: with personal/charts with house/tidy\nBrainstorming: research, edge-cases\nEvidence: lines, check report\nReview: without evidence, codex\n";
        assert_eq!(
            problems(&crate::catalog::prose_lines(text)),
            Vec::<String>::new()
        );
        let p = read(text);
        assert_eq!(
            p.skills_on()
                .map(|s| format!("{}/{}", s.source, s.key))
                .collect::<Vec<_>>(),
            ["personal/charts", "house/tidy"]
        );
        assert_eq!(p.brainstorming.as_deref(), Some("edge-cases, research"));
        assert_eq!(
            p.evidence.as_ref().map(|e| e.words.as_str()),
            Some("lines, check report")
        );
        assert_eq!(
            p.evidence.as_ref().and_then(|e| e.check.as_deref()),
            Some("report")
        );
        assert_eq!(
            p.review.as_ref().and_then(|r| r.reviewer.as_deref()),
            Some("codex")
        );
        assert!(p.for_plan());
        let shown = facts(text);
        assert!(shown
            .iter()
            .any(|(f, v)| *f == "skills" && v.contains("personal/charts")));
        let mut lines: Vec<String> = "# P\n".split('\n').map(str::to_owned).collect();
        let read_lines: Vec<(usize, String)> = lines.iter().cloned().enumerate().collect();
        set_lines(&mut lines, &read_lines, &|f| match f {
            "skills" => Some("with personal/charts".to_owned()),
            "brainstorming" => Some("none".to_owned()),
            _ => None,
        });
        let written = lines.join("\n");
        assert!(
            written.contains("Skills: with personal/charts"),
            "{written}"
        );
        assert!(written.contains("Brainstorming: none"), "{written}");
    }

    #[test]
    fn a_shift_only_profile_holds_nothing_for_the_plan() {
        let p = read("# Night\n\nReceipt: item\nSudo: deny\n");
        assert!(!p.for_plan());
        assert_eq!(p.pick("receipts"), Some("item"));
    }

    #[test]
    fn over_fills_skills_and_plan_room_answers_the_plan_leaves_out() {
        let project = read(
            "# Q\n\nSkills: with personal/charts\nBrainstorming: none\nEvidence: lines\nReview: none\n",
        );
        let plan = read("# P\n\nReceipt: item\n").over(&project);
        assert_eq!(plan.skills, project.skills);
        assert_eq!(plan.brainstorming.as_deref(), Some("none"));
        assert_eq!(
            plan.evidence.as_ref().map(|e| e.words.as_str()),
            Some("lines")
        );
        assert_eq!(plan.review.as_ref().map(|r| r.words.as_str()), Some("none"));
        let own = read("# P\n\nSkills: with house/tidy\nBrainstorming: research\n").over(&project);
        assert_eq!(
            own.skills_on().map(|s| s.key.as_str()).collect::<Vec<_>>(),
            ["tidy"]
        );
        assert_eq!(own.brainstorming.as_deref(), Some("research"));
        assert_eq!(
            own.evidence.as_ref().map(|e| e.words.as_str()),
            Some("lines")
        );
    }

    #[test]
    fn a_skills_or_plan_room_line_twice_empty_or_unknown_is_wrong() {
        let lines = crate::catalog::prose_lines(
            "# P\n\nSkills: claude model opus\nSkills: with personal/charts\nBrainstorming:\nEvidence: maybe\nReview: sometimes\n",
        );
        let found = problems(&lines);
        assert!(
            found.iter().any(|p| p.contains("duplicate Skills")),
            "{found:?}"
        );
        assert!(
            found
                .iter()
                .any(|p| p.contains("lists no skills") || p.contains("Skills")),
            "{found:?}"
        );
        assert!(
            found.iter().any(|p| p.contains("Brainstorming")),
            "{found:?}"
        );
        assert!(found.iter().any(|p| p.contains("Evidence")), "{found:?}");
        assert!(found.iter().any(|p| p.contains("Review")), "{found:?}");
        assert_eq!(read("# P\n\nSkills: claude model opus\n").skills, []);
    }
}
