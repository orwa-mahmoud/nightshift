//! The rules a shift reads: the rules file, member settings, and the watch settings and prompts.

use nightshift_infra::scaffold::RULES_TEMPLATE;

use super::{exists_or_link, fs, records, rules_check, Check, Main, Verdicts};

/// The ask tools whose policy the rules must state.
pub(super) const ASK_TOOLS: [&str; 3] = ["AskUserQuestion", "request_user_input", "AskQuestion"];

impl Main<'_> {
    pub(super) fn log(&self, line: &str) {
        if let Err(e) = nightshift_infra::shift_log::append(&self.site, line) {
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
                if let Some(why) = nightshift_infra::elevation::unchecked() {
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

    /// Shared rules, plans and catalogs that changed since the person accepted them: data until
    /// they accept, so the shift does not arm on them.
    pub(super) fn pulled(&self, v: &mut Verdicts) {
        match crate::verbs::share::unaccepted(self.site.workspace()) {
            Ok(paths) if paths.is_empty() => {}
            Ok(paths) => {
                v.refuse(&format!(
                    "pulled {} shared instruction(s) changed since you accepted them",
                    paths.len()
                ));
                for path in paths {
                    println!("explain pulled {}/{path}", self.site.records_name());
                }
                v.repair("review them with ns share, then accept them with ns share --accept");
            }
            Err(e) => v.warn(&format!(
                "pulled the shared instructions could not be checked: {e}"
            )),
        }
    }

    /// The member settings the shift selected, checked again: the file may have changed in Git.
    pub(super) fn member_settings(&self, v: &mut Verdicts) {
        let Some(record) = self.site.path("member-settings").filter(|p| p.is_file()) else {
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
        match nightshift_infra::rule_change::unusable(&self.site) {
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
            std::env::var("NIGHTSHIFT_WATCH").ok().as_deref(),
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
            self.member_settings(v);
            self.unusable_settings(v);
            self.watch_settings(v);
        }
    }
}
