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
//! Commands it may not run: `git push`
//! Sudo: deny
//! ```

use crate::shift_choices::Checks;

/// The catalog rule of a profile entry, as the catalog registry names it.
pub const RULE: &str = "profile";

/// The value of a permission that leaves the category to the project's rules.
pub const FROM_PROJECT: &str = "project";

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
pub const LINES: [Line; 14] = [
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
        self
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
            // When the checks run reads one way, however the entry words it.
            let checks = (l.sets == Sets::Checks)
                .then(|| Checks::parse(said))
                .flatten();
            Some((
                l.fact,
                checks.map_or_else(|| said.to_owned(), |c| c.to_string()),
            ))
        })
        .collect()
}

/// Whether `line` is one a profile reads.
#[must_use]
pub fn holds(line: &str) -> bool {
    LINES.iter().any(|l| line.starts_with(l.opens))
}

/// What `lines`, a profile's prose, gets wrong: a line it gives twice or leaves empty, checks that
/// run at no known time, a permission with a word other than allow, deny or project.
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
            Sets::Kept(_) if said.is_empty() => out.push(format!("{name} names nothing")),
            Sets::Checks if Checks::parse(said).is_none() => out.push(format!(
                "{name} must be never, once, at the end, after each item, after every 3 items or every 30 minutes, with any number"
            )),
            Sets::Permission if Permission::parse(said).is_none() => out.push(format!(
                "{name} must be allow, deny or {FROM_PROJECT}"
            )),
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
}
