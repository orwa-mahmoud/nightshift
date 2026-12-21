//! A profile: one entry of each catalog a plan and its shift draw on, and the permissions the shift
//! runs with. A profile holds keys and words only, one line each, never a template's text, so a
//! change to an entry it picks reaches every profile that picks it.
//!
//! ```text
//! # Recommended — the shipped plan item, contract, receipt and morning report
//!
//! Plan item: recommended
//! Plan contract: recommended
//! Receipt: item
//! Morning report: recommended
//! Sudo: project
//! ```

/// The catalog rule of a profile entry, as the catalog registry names it.
pub const RULE: &str = "profile";

/// The value of a permission that leaves the category to the project's rules.
pub const FROM_PROJECT: &str = "project";

/// One line a profile holds: the fact the code reads, the words that open the line, and the catalog
/// a pick names an entry of (`None` for a permission).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Line {
    pub fact: &'static str,
    pub opens: &'static str,
    pub catalog: Option<&'static str>,
}

/// The catalog entries a profile picks, each required, in the order an entry writes them.
pub const PICKS: [Line; 4] = [
    Line {
        fact: "planItem",
        opens: "Plan item:",
        catalog: Some("plan-items"),
    },
    Line {
        fact: "planContract",
        opens: "Plan contract:",
        catalog: Some("plan-contracts"),
    },
    Line {
        fact: "receipt",
        opens: "Receipt:",
        catalog: Some("receipts"),
    },
    Line {
        fact: "morningReport",
        opens: "Morning report:",
        catalog: Some("morning-reports"),
    },
];

/// The permissions a profile sets, one per elevation category, each optional; a category left out
/// is the project's.
pub const PERMISSIONS: [Line; 5] = [
    Line {
        fact: "sudo",
        opens: "Sudo:",
        catalog: None,
    },
    Line {
        fact: "containers",
        opens: "Containers:",
        catalog: None,
    },
    Line {
        fact: "global-packages",
        opens: "Global packages:",
        catalog: None,
    },
    Line {
        fact: "daemons",
        opens: "Daemons:",
        catalog: None,
    },
    Line {
        fact: "external-services",
        opens: "External services:",
        catalog: None,
    },
];

/// Every fact a profile entry holds, picks first, as the catalog form edits them.
pub const FACTS: [&str; 9] = [
    PICKS[0].fact,
    PICKS[1].fact,
    PICKS[2].fact,
    PICKS[3].fact,
    PERMISSIONS[0].fact,
    PERMISSIONS[1].fact,
    PERMISSIONS[2].fact,
    PERMISSIONS[3].fact,
    PERMISSIONS[4].fact,
];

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

/// What a profile entry says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Profile {
    /// The key it picks in each catalog, by the catalog's name; a pick it lacks is not here.
    pub picks: Vec<(&'static str, String)>,
    /// The categories it sets; a category it leaves out, or gives to the project, is not here.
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
            .find(|(c, _)| *c == category)
            .map(|(_, p)| p.word())
    }
}

/// The value on the first of `lines` that opens with `opens`.
fn value<'a>(lines: &'a [String], opens: &str) -> Option<&'a str> {
    lines
        .iter()
        .find_map(|l| l.strip_prefix(opens))
        .map(|v| v.trim_matches([' ', '\t']))
}

/// What the profile in `text` says; a line it lacks, or a permission word it does not know, is
/// left out.
#[must_use]
pub fn read(text: &str) -> Profile {
    let lines = crate::catalog::prose_lines(text);
    let picks = PICKS
        .iter()
        .filter_map(|l| {
            let key = value(&lines, l.opens).filter(|v| !v.is_empty())?;
            Some((l.catalog?, key.to_owned()))
        })
        .collect();
    let permissions = PERMISSIONS
        .iter()
        .filter_map(|l| {
            let permission = Permission::parse(value(&lines, l.opens)?)?;
            (permission != Permission::Project).then_some((l.fact, permission))
        })
        .collect();
    Profile { picks, permissions }
}

/// Every fact of the profile in `text` that it states, by name, as the catalog form shows them.
#[must_use]
pub fn facts(text: &str) -> Vec<(&'static str, String)> {
    let lines = crate::catalog::prose_lines(text);
    PICKS
        .iter()
        .chain(PERMISSIONS.iter())
        .filter_map(|l| {
            value(&lines, l.opens)
                .filter(|v| !v.is_empty())
                .map(|v| (l.fact, v.to_owned()))
        })
        .collect()
}

/// Whether `line` is one a profile reads, so it is not content of its own.
#[must_use]
pub fn holds(line: &str) -> bool {
    PICKS
        .iter()
        .chain(PERMISSIONS.iter())
        .any(|l| line.starts_with(l.opens))
}

/// What `lines`, a profile's prose, gets wrong: a pick it lacks or gives twice, a permission it
/// gives twice or with a word other than allow, deny or project.
#[must_use]
pub fn problems(lines: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let count = |opens: &str| lines.iter().filter(|l| l.starts_with(opens)).count();
    for l in &PICKS {
        match count(l.opens) {
            0 => out.push(format!("missing {} line", l.opens.trim_end_matches(':'))),
            1 if value(lines, l.opens).is_some_and(str::is_empty) => {
                out.push(format!("{} names no entry", l.opens.trim_end_matches(':')));
            }
            1 => {}
            _ => out.push(format!("duplicate {} line", l.opens.trim_end_matches(':'))),
        }
    }
    for l in &PERMISSIONS {
        if count(l.opens) > 1 {
            out.push(format!("duplicate {} line", l.opens.trim_end_matches(':')));
        }
        if let Some(word) = value(lines, l.opens) {
            if Permission::parse(word).is_none() {
                out.push(format!(
                    "{} must be allow, deny or {FROM_PROJECT}",
                    l.opens.trim_end_matches(':')
                ));
            }
        }
    }
    out
}

/// Sets, in `lines` of an entry whose prose lines (comments left out) are `read`, each profile
/// line `fact` gives a value; a line the entry lacks is added after the heading's block of lines.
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
    for l in PICKS.iter().chain(PERMISSIONS.iter()) {
        let Some(v) = fact(l.fact) else { continue };
        let line = format!("{} {v}", l.opens);
        if let Some((n, _)) = read.iter().find(|(_, held)| held.starts_with(l.opens)) {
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
    fn every_pick_is_required_and_a_permission_takes_three_words() {
        let lines = crate::catalog::prose_lines("# P\n\nPlan item: x\nSudo: maybe\n");
        let found = problems(&lines);
        assert!(found.contains(&"missing Plan contract line".to_owned()));
        assert!(found.contains(&"missing Receipt line".to_owned()));
        assert!(found.contains(&"Sudo must be allow, deny or project".to_owned()));
        assert_eq!(
            problems(&crate::catalog::prose_lines(RECOMMENDED)),
            Vec::<String>::new()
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
