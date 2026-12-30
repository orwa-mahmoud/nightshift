//! One schedule record: its fields, reading and writing it, and what it asks for.

use std::fmt::Write as _;

use crate::host::hosts;
use crate::system::zones;

use super::start::start_lines;
use super::{
    body, date_ok, fs, given, header, opt_line, plain, print_line, rules, whole, write_atomic,
    BTreeMap, Check, Flags, Out, Path, PathBuf, ONE_SCOPE,
};

/// One schedule record's fields, as its header and body hold them.
#[derive(Clone, Default)]
pub(super) struct Sched {
    pub(super) f: BTreeMap<&'static str, String>,
    pub(super) prompt: String,
    pub(super) context: String,
}

pub(super) const SCHED_KEYS: [&str; 25] = [
    "id", "scope", "name", "status", "cadence", "every", "time", "weekdays", "monthday", "date",
    "timezone", "kind", "skill", "plan", "host", "model", "effort", "access", "overlap", "missed",
    "limit", "until", "projects", "created", "clean",
];

/// The fields that name the agent of a schedule.
const AGENT_KEYS: [&str; 3] = ["host", "model", "effort"];

impl Sched {
    pub(super) fn get(&self, k: &str) -> &str {
        self.f.get(k).map_or("", String::as_str)
    }

    pub(super) fn set(&mut self, k: &'static str, v: impl Into<String>) {
        self.f.insert(k, v.into());
    }

    /// Sets a field, and says whether that is another value than it had.
    fn put(&mut self, k: &'static str, v: String) -> bool {
        let differs = self.get(k) != v;
        self.set(k, v);
        differs
    }

    pub(super) fn blank() -> Self {
        let mut s = Self::default();
        s.set("scope", "project");
        s.set("status", "active");
        s.set("overlap", "skip");
        s.set("missed", "run");
        s
    }

    pub(super) fn load(file: &Path) -> Out<Self> {
        let mut s = Self::default();
        for k in SCHED_KEYS {
            s.set(k, header(file, k));
        }
        for (k, default) in [("status", "active"), ("overlap", "skip"), ("missed", "run")] {
            if s.get(k).is_empty() {
                s.set(k, default);
            }
        }
        if s.get("kind") == "prompt" {
            let (p, c) = rules::prompt_parts(&body(file))
                .ok_or_else(|| format!("schedule record has no prompt: {}", file.display()))?;
            s.prompt = p;
            s.context = c;
        }
        Ok(s)
    }

    pub(super) fn when(&self) -> String {
        rules::when(
            self.get("cadence"),
            self.get("every"),
            self.get("time"),
            self.get("weekdays"),
            self.get("monthday"),
            self.get("date"),
        )
        .unwrap_or_else(|| self.get("cadence").to_owned())
    }

    pub(super) fn render(&self) -> String {
        let mut out = String::from("---\n");
        for k in SCHED_KEYS {
            let v = self.get(k);
            let always = matches!(
                k,
                "id" | "scope"
                    | "name"
                    | "status"
                    | "cadence"
                    | "kind"
                    | "overlap"
                    | "missed"
                    | "created"
            );
            if always {
                writeln!(out, "{k}: {v}").expect("a String takes any text");
            } else {
                out.push_str(&opt_line(k, v));
            }
        }
        writeln!(out, "---\n# {}", self.get("name")).expect("a String takes any text");
        if self.get("kind") == "prompt" {
            nightshift_domain::put!(out, "\n## Prompt\n\n{}", self.prompt);
            if !self.context.is_empty() {
                nightshift_domain::put!(out, "\n## Context\n\n{}", self.context);
            }
        }
        out.push('\n');
        out
    }

    pub(super) fn print(&self, file: &Path) -> Out<String> {
        let mut out = format!("schedule {}\nfile: {}\n", self.get("id"), file.display());
        for k in SCHED_KEYS.iter().filter(|k| **k != "id") {
            let v = self.get(k);
            if matches!(
                *k,
                "scope" | "name" | "status" | "cadence" | "kind" | "overlap" | "missed" | "created"
            ) {
                writeln!(out, "{k}: {v}").expect("a String takes any text");
            } else {
                out.push_str(&print_line(k, v));
            }
        }
        writeln!(out, "when: {}", self.when()).expect("a String takes any text");
        out.push_str(&print_line("prompt", &self.prompt));
        out.push_str(&print_line("context", &self.context));
        let starts = start_lines(file.parent().unwrap_or(Path::new(".")), self.get("id"))?;
        if starts.is_empty() {
            out.push_str("runs: none\n");
        } else {
            nightshift_domain::put!(out, "runs:\n{starts}\n");
        }
        Ok(out)
    }

    pub(super) fn validate(&self) -> Out<()> {
        let die = |m: &str| Err(m.to_owned());
        if !plain(self.get("name"), 200) {
            return die("--name needs one line, at most 200 characters");
        }
        if !matches!(self.get("scope"), "project" | "person") {
            return die(ONE_SCOPE);
        }
        if !matches!(self.get("status"), "active" | "paused") {
            return die("status must be active or paused");
        }
        self.validate_cadence()?;
        self.validate_kind()?;
        if !matches!(self.get("overlap"), "skip" | "queue") {
            return die("--overlap must be skip or queue");
        }
        if !matches!(self.get("missed"), "run" | "skip") {
            return die("--missed must be run or skip");
        }
        if self.get("scope") != "person" && !self.get("projects").is_empty() {
            return die("--projects is only for a person-wide schedule");
        }
        let checks: [Check; 5] = [
            ("skill", rules::skill_ok, "--skill needs a skill name"),
            (
                "timezone",
                rules::zone_ok,
                "--timezone needs a name such as America/New_York",
            ),
            ("until", date_ok, "--until needs a real YYYY-MM-DD"),
            ("time", rules::time_ok, "--time needs a 24-hour HH:MM"),
            ("date", date_ok, "--date needs a real YYYY-MM-DD"),
        ];
        for (k, ok, message) in checks {
            if !self.get(k).is_empty() && !ok(self.get(k)) {
                return die(message);
            }
        }
        Ok(())
    }

    pub(super) fn validate_cadence(&self) -> Out<()> {
        let cadence = self.get("cadence");
        let set = |keys: &[&str]| keys.iter().any(|k| !self.get(k).is_empty());
        let (needs, needed, others, only): (&[&str], String, &[&str], String) = match cadence {
            "minutes" | "hours" => (
                &["every"],
                format!("--cadence {cadence} needs --every"),
                &["time", "weekdays", "monthday", "date"],
                format!("--cadence {cadence} only takes --every"),
            ),
            "daily" => (
                &["time"],
                "--cadence daily needs --time".into(),
                &["every", "weekdays", "monthday", "date"],
                "--cadence daily only takes --time".into(),
            ),
            "weekly" => (
                &["time", "weekdays"],
                "--cadence weekly needs --time and --weekdays".into(),
                &["every", "monthday", "date"],
                "--cadence weekly only takes --time and --weekdays".into(),
            ),
            "monthly" => (
                &["time", "monthday"],
                "--cadence monthly needs --time and --monthday".into(),
                &["every", "weekdays", "date"],
                "--cadence monthly only takes --time and --monthday".into(),
            ),
            "once" => (
                &["date"],
                "--cadence once needs --date".into(),
                &["every", "weekdays", "monthday"],
                "--cadence once only takes --date and --time".into(),
            ),
            _ => {
                return Err(
                    "--cadence must be minutes, hours, daily, weekly, monthly or once".into(),
                )
            }
        };
        if needs.iter().any(|k| self.get(k).is_empty()) {
            return Err(needed);
        }
        if set(others) {
            return Err(only);
        }
        Ok(())
    }

    pub(super) fn validate_kind(&self) -> Out<()> {
        match self.get("kind") {
            "prompt" => self.validate_prompt(),
            "plan" => self.validate_plan(),
            "clean" => self.validate_clean(),
            _ => Err("a schedule needs --prompt, --plan or --clean".to_owned()),
        }
    }

    /// A prompt schedule: a prompt and no plan, neither it nor its context with a record heading.
    pub(super) fn validate_prompt(&self) -> Out<()> {
        if self.prompt.is_empty() {
            return Err("a prompt schedule needs --prompt".to_owned());
        }
        if !self.get("plan").is_empty() {
            return Err("pass --prompt or --plan, not both".to_owned());
        }
        if !rules::no_marker(&self.prompt) {
            return Err("prompt cannot contain a record heading".to_owned());
        }
        if !rules::no_marker(&self.context) {
            return Err("context cannot contain a record heading".to_owned());
        }
        Ok(())
    }

    /// A plan schedule: a plan, and none of what only a prompt takes.
    pub(super) fn validate_plan(&self) -> Out<()> {
        if self.get("plan").is_empty() {
            return Err("a plan schedule needs --plan".to_owned());
        }
        if !self.prompt.is_empty() {
            return Err("pass --prompt or --plan, not both".to_owned());
        }
        if !self.get("skill").is_empty() {
            return Err("--skill is only for a prompt".to_owned());
        }
        if !self.context.is_empty() {
            return Err("--context is only for a prompt".to_owned());
        }
        Ok(())
    }

    /// A cleanup schedule: a project's, previewing or applying, and starting no agent.
    pub(super) fn validate_clean(&self) -> Out<()> {
        if !matches!(self.get("clean"), "preview" | "apply") {
            return Err("--clean is preview or apply".to_owned());
        }
        if self.get("scope") != "project" {
            return Err("a cleanup schedule belongs to a project".to_owned());
        }
        if !self.prompt.is_empty() || !self.get("plan").is_empty() || !self.get("skill").is_empty()
        {
            return Err("a cleanup schedule starts no agent: pass --clean alone".to_owned());
        }
        Ok(())
    }

    /// The flags given, over the record's fields.
    pub(super) fn apply(&mut self, f: &Flags) -> Out<()> {
        if f.seen("prompt") && f.seen("plan") {
            return Err("pass --prompt or --plan, not both".into());
        }
        for k in ["scope", "name"] {
            if f.seen(k) {
                self.set(k, f.trimmed(k));
            }
        }
        if f.seen("cadence") {
            let cadence = f.trimmed("cadence");
            let clears: &[&'static str] = match cadence.as_str() {
                "minutes" | "hours" => &["every", "time", "weekdays", "monthday", "date"],
                "daily" => &["every", "weekdays", "monthday", "date"],
                "weekly" => &["every", "monthday", "date"],
                "monthly" => &["every", "weekdays", "date"],
                "once" => &["every", "weekdays", "monthday"],
                _ => &[],
            };
            for k in clears {
                if !f.seen(k) {
                    self.set(k, "");
                }
            }
            self.set("cadence", cadence);
        }
        self.apply_when(f)?;
        self.apply_work(f)?;
        self.apply_limits(f)
    }

    pub(super) fn apply_when(&mut self, f: &Flags) -> Out<()> {
        if f.seen("every") {
            let n = whole(&f.trimmed("every"), 1, 1_000_000)
                .ok_or("--every needs a whole number, at least 1")?;
            self.set("every", n);
        }
        if f.seen("time") {
            self.set("time", f.trimmed("time"));
        }
        if f.seen("weekdays") {
            let days = rules::weekdays(&f.trimmed("weekdays"))
                .ok_or("--weekdays needs days such as mon,wed,fri")?;
            self.set("weekdays", days);
        }
        if f.seen("monthday") {
            let d = whole(&f.trimmed("monthday"), 1, 31)
                .ok_or("--monthday needs a day from 1 to 31")?;
            self.set("monthday", d);
        }
        if f.seen("date") {
            self.set("date", f.trimmed("date"));
        }
        if f.seen("timezone") && self.put("timezone", f.trimmed("timezone")) {
            let zone = self.get("timezone");
            if rules::zone_ok(zone) {
                zones::check(zone)?;
            }
        }
        Ok(())
    }

    /// The host, model and effort the flags name, each one line of at most 200 characters, and
    /// checked together once one of them is another than the schedule had: what it had stays,
    /// whether or not it still fits.
    fn apply_agent(&mut self, f: &Flags) -> Out<()> {
        let mut differs = false;
        for k in AGENT_KEYS {
            if f.seen(k) {
                let v = f.trimmed(k);
                if !v.is_empty() && !plain(&v, 200) {
                    return Err(format!("--{k} needs one line, at most 200 characters"));
                }
                differs |= self.put(k, v);
            }
        }
        if differs {
            return self.check_agent();
        }
        Ok(())
    }

    /// Checks the agent the schedule names, `host` or `host/connection`, and the model and effort
    /// it gives it; one that names no agent runs on the default one.
    fn check_agent(&self) -> Out<()> {
        let named = self.get("host");
        if named.is_empty() {
            return Ok(());
        }
        let host = named.split('/').next().unwrap_or_default();
        if !hosts::known(host) {
            return Err(hosts::no_host(host));
        }
        crate::verbs::check_model(host, self.get("model"), self.get("effort"))
    }

    pub(super) fn apply_work(&mut self, f: &Flags) -> Out<()> {
        if f.seen("prompt") {
            self.set("kind", "prompt");
            self.prompt = f.raw("prompt");
            self.set("plan", "");
        }
        if f.seen("plan") {
            self.set("kind", "plan");
            self.set("plan", f.trimmed("plan"));
            self.prompt.clear();
            self.context.clear();
            self.set("skill", "");
        }
        if f.seen("clean") && (f.seen("prompt") || f.seen("plan") || f.seen("skill")) {
            return Err("a cleanup schedule starts no agent: pass --clean alone".to_owned());
        }
        if f.seen("clean") {
            self.set("kind", "clean");
            self.set("clean", f.trimmed("clean"));
            self.prompt.clear();
            self.context.clear();
            self.set("plan", "");
            self.set("skill", "");
        }
        if f.seen("skill") {
            self.set("skill", f.trimmed("skill"));
        }
        if f.seen("context") {
            self.context = f.raw("context");
        }
        self.apply_agent(f)?;
        if f.seen("access") {
            let v = f.trimmed("access");
            if !matches!(v.as_str(), "" | "project" | "full") {
                return Err(format!("--access must be project or full, got {v}"));
            }
            self.set("access", v);
        }
        Ok(())
    }

    pub(super) fn apply_limits(&mut self, f: &Flags) -> Out<()> {
        for k in ["overlap", "missed"] {
            if f.seen(k) {
                self.set(k, f.trimmed(k));
            }
        }
        if let Some(v) = given(
            f,
            "limit",
            |raw| whole(raw, 1, 1_000_000),
            "--limit needs a whole number of minutes, at least 1",
        )? {
            self.set("limit", v);
        }
        if f.seen("until") {
            let v = f.trimmed("until");
            if !v.is_empty() {
                self.set("status", "paused");
            }
            self.set("until", v);
        }
        if let Some(v) = given(
            f,
            "projects",
            rules::projects,
            "--projects needs a comma-separated list",
        )? {
            self.set("projects", v);
        }
        if !self.get("plan").is_empty() && !plain(self.get("plan"), 200) {
            return Err("--plan needs one line, at most 200 characters".into());
        }
        if self.prompt.chars().count() > 16000 || self.context.chars().count() > 16000 {
            return Err("prompt and context stay within 16000 characters".into());
        }
        Ok(())
    }

    pub(super) fn file_name(&self) -> String {
        let name = nightshift_domain::naming::short_name(self.get("name"));
        if name.is_empty() {
            format!("schedule-{}.md", self.get("id"))
        } else {
            format!("{name}-{}.md", self.get("id"))
        }
    }

    /// Write the record in `dir` under its name, and remove `old` when the name moved it.
    pub(super) fn save(&self, dir: &Path, old: Option<&Path>) -> Out<PathBuf> {
        let file = dir.join(self.file_name());
        write_atomic(&file, &self.render())?;
        if let Some(old) = old.filter(|o| *o != file) {
            fs::remove_file(old).map_err(|e| format!("cannot remove {}: {e}", old.display()))?;
        }
        Ok(file)
    }
}
