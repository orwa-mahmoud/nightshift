//! The rules a shift reads: the rules file, the tool selection, member settings, and the watch
//! settings and prompts.

use crate::project::scaffold::RULES_TEMPLATE;
use crate::shift::shift_log;
use crate::system::fs::OnDisk as _;

use super::{exists_or_link, fs, records, rules_check, Check, Main, Verdicts};

/// The ask tools whose policy the rules must state.
pub(super) const ASK_TOOLS: [&str; 3] = ["AskUserQuestion", "request_user_input", "AskQuestion"];

impl Main<'_> {
    pub(super) fn log(&self, line: &str) {
        if let Err(e) = crate::shift::shift_log::append(&self.site, line) {
            eprintln!("start-preflight: the shift log was not written: {e}");
        }
    }

    /// The rules read strictly, or are written from the template when the file is missing.
    pub(super) fn rules_readable(&self, v: &mut Verdicts) -> bool {
        let rules = self.site.path("rules").unwrap_or_default();
        match rules_check::check(&self.site) {
            Check::Readable => {
                v.ok("rules readable");
                true
            }
            Check::Broken(reason) => {
                // The rules are not at fault where this system can check no pattern in them.
                if let Some(why) = crate::rules::elevation::unchecked() {
                    v.refuse(&format!("rules {why}"));
                    v.repair("give this command a temporary folder it can write in, and grep on its PATH, then run it again");
                } else {
                    v.refuse(&format!(
                        "rules rules.json is not the accepted shape: {reason}"
                    ));
                    // The reason names no place in the file; these lines do.
                    self.unusable_settings(v);
                    v.repair(&format!(
                        "fix that named reason in {} or re-run Setup; never half-apply a broken file",
                        rules.display()
                    ));
                }
                false
            }
            Check::Missing if exists_or_link(&rules) => {
                v.refuse("rules rules.json is missing");
                v.repair("run Setup and accept the shipped rules template");
                false
            }
            Check::Missing if self.o.dry_run => {
                v.warn("rules rules.json is missing - would write it from the shipped template");
                false
            }
            Check::Missing => {
                let wrote = rules
                    .parent()
                    .is_some_and(|d| fs::create_dir_all(d).is_ok())
                    && fs::write(&rules, RULES_TEMPLATE).is_ok()
                    && rules_check::check(&self.site) == Check::Readable;
                if wrote {
                    v.warn("rules rules.json is missing - wrote it from the shipped template");
                    self.log("rules: rules.json was missing - wrote it from the shipped template");
                    v.ok("rules readable");
                    true
                } else {
                    if let Err(e) = fs::remove_file(&rules) {
                        if e.kind() != std::io::ErrorKind::NotFound {
                            eprintln!("start-preflight: {} was not removed: {e}", rules.display());
                        }
                    }
                    v.refuse("rules rules.json is missing");
                    v.repair("run Setup and accept the shipped rules template");
                    false
                }
            }
        }
    }

    /// Refuses a tool selection that is on when its list leaves out a tool a worker on its host
    /// cannot run without, naming the rules file that states the list in force, so the tools go
    /// onto that list and not onto a list in a narrower file, which would replace it whole; with
    /// no list stated, the narrowest file that states the host's entry, else the team's file.
    pub(super) fn tool_lists(&self, v: &mut Verdicts) {
        use crate::crew::tool_selection::{self, Flaw};
        use crate::rules::rules_loader::{load_read_only, NoNotice, Strictness};
        // `rules_readable` has just read them strictly, and refused them if they did not read.
        let Ok(rules) = load_read_only(&self.site, Strictness::Strict, &NoNotice) else {
            return;
        };
        for flaw in tool_selection::flaws(&rules) {
            let Flaw::Short(short) = flaw else {
                continue;
            };
            let tools = short.missing.join(", ");
            v.refuse(&format!(
                "rules {} leaves out {tools}, which a worker on the {} host cannot run without",
                short.key(),
                short.host
            ));
            let stating = |name: &str| {
                crate::rules::rule_change::stating(&self.site, name)
                    .ok()
                    .flatten()
            };
            let file = stating(&short.key())
                .or_else(|| stating(&short.entry()))
                .or_else(|| self.site.path("rules"))
                .unwrap_or_default();
            v.repair(&format!(
                "add {tools} to the list in {}, then run this again",
                file.display()
            ));
        }
    }

    /// Names the shared rules, plans and catalogs others changed since the person's last start.
    pub(super) fn pulled(&self, dry_run: bool, v: &mut Verdicts) {
        let folder = self
            .site
            .selected_shift()
            .and_then(|shift| nightshift_domain::layout::shift_dir(self.site.state(), &shift));
        let folder = folder.unwrap_or_default();
        match crate::verbs::share::changed_by_others(&self.site, &folder, !dry_run) {
            Ok(None) => {}
            Ok(Some(line)) => {
                if !dry_run {
                    shift_log::note(&self.site, &line);
                }
                v.ok(&line);
            }
            Err(why) => v.warn(&why),
        }
    }

    /// The member settings the shift selected, checked again: the file may have changed in Git.
    pub(super) fn member_settings(&self, v: &mut Verdicts) {
        let Some(record) = self.site.path("member-settings").filter(|p| p.holds_file()) else {
            return;
        };
        let name = records::first_line(&record).unwrap_or_default();
        let problems = rules_check::member_problems(&self.site, &name);
        if problems.is_empty() {
            v.ok(&format!(
                "settings settings/{name}.json over the team's rules.json"
            ));
        } else {
            v.refuse(&format!("settings {name} cannot be used for this shift"));
            for p in problems {
                println!("explain {p}");
            }
            v.repair(&format!("fix settings/{name}.json"));
        }
    }

    /// Names each entry of the rules file the shift cannot use.
    fn unusable_settings(&self, v: &mut Verdicts) {
        match crate::rules::rule_change::unusable(&self.site) {
            Ok(lines) => {
                for line in lines {
                    v.warn(&format!("rules {line}"));
                }
            }
            Err(why) => v.warn(&format!("rules {why}")),
        }
    }

    /// The watchman's cadence and prompts, the knobs a plugin update brought, the ask tools.
    pub(super) fn watch_settings(&self, v: &mut Verdicts) {
        let minutes = rules_check::rule(
            &self.site,
            "watchMinutes",
            crate::system::env::var("NIGHTSHIFT_WATCH").ok().as_deref(),
        );
        if !minutes.bytes().all(|b| b.is_ascii_digit()) {
            v.refuse(&format!(
                "rules watchMinutes is {minutes}, which is not a number of minutes, so nothing would bring a stopped shift back"
            ));
            v.repair("set watchMinutes to a whole number of minutes, or to 0 to run without the watchman");
            return;
        }
        let minutes: u64 = minutes.parse().unwrap_or(0);
        if minutes > 0 {
            v.ok(&format!("watch-minutes {minutes}"));
            self.watch_prompts(v);
        } else {
            v.ok("watch-minutes 0 (watchman disarmed)");
        }
        let rules = self.site.path("rules").unwrap_or_default();
        let present = rules_check::keys(&rules);
        let mut new_keys: Vec<String> = Vec::new();
        for row in nightshift_domain::rules::scan(RULES_TEMPLATE).unwrap_or_default() {
            if !row.p1.is_empty() && !present.contains(&row.p1) && !new_keys.contains(&row.p1) {
                new_keys.push(row.p1);
            }
        }
        for tool in ASK_TOOLS {
            if !matches!(rules_check::tool_state(&rules, tool), "allow" | "deny") {
                v.warn(&format!("rules toolDeny.{tool} has no explicit policy and must be repaired with Setup before that ask tool can run; a non-empty value denies, an empty value allows"));
            }
        }
        if !new_keys.is_empty() {
            v.warn(&format!(
                "rules a plugin update brought knobs this file lacks: {} - review them with Setup; Start never adds them",
                new_keys.join(" ")
            ));
        }
    }

    /// Refuses when the retry cadence or a revival prompt the watchman arms with is empty, the
    /// prompts read as the watchman injects them.
    pub(super) fn watch_prompts(&self, v: &mut Verdicts) {
        for key in rules_check::empty_watch_settings(&self.site) {
            v.refuse(&format!(
                "rules {key} is empty, so the watchman would refuse to arm"
            ));
            v.repair(&format!(
                "restore {key} from the shipped rules template with Setup"
            ));
        }
    }

    pub(super) fn rules(&mut self, v: &mut Verdicts) {
        self.rules_ok = self.rules_readable(v);
        if self.rules_ok {
            self.tool_lists(v);
            self.member_settings(v);
            self.unusable_settings(v);
            self.watch_settings(v);
        }
    }
}
