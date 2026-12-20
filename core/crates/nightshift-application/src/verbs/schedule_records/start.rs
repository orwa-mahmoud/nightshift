//! The record of one start of a schedule: its fields, and reading and writing it.

use std::fmt::Write as _;

use super::{
    body, entries, fs, header, id_ok, is_plain_file, opt_line, plain, plain_dir, print_line,
    starts_in, utc_ok, whole, write_atomic, BTreeMap, Flags, Out, Path, PathBuf,
};

/// A schedule's starts, oldest first: the id, how it ended, when it started and ended, and the shift or
/// the conversation it started, tab-separated.
pub(super) fn start_lines(dir: &Path, sid: &str) -> Out<String> {
    let starts = starts_in(dir)?.join(sid);
    if !plain_dir(&starts) {
        return Ok(String::new());
    }
    let mut lines: Vec<(String, String)> = entries(&starts)
        .into_iter()
        .filter(|f| f.extension().is_some_and(|x| x == "md") && is_plain_file(f))
        .filter_map(|f| {
            let start = Start::load(&f);
            let (id, started) = (start.get("id"), start.get("started"));
            (!id.is_empty()).then(|| {
                let line = [
                    id,
                    start.get("outcome"),
                    started,
                    start.get("ended"),
                    &start.began(),
                ]
                .join("\t");
                (started.to_owned(), line)
            })
        })
        .collect();
    lines.sort();
    Ok(lines
        .into_iter()
        .map(|(_, line)| line)
        .collect::<Vec<_>>()
        .join("\n"))
}

/// One start's fields.
#[derive(Default)]
pub(super) struct Start {
    pub(super) f: BTreeMap<&'static str, String>,
    pub(super) note: String,
}

pub(super) const START_KEYS: [&str; 9] = [
    "id", "schedule", "started", "ended", "outcome", "minutes", "tokens", "session", "shift",
];

impl Start {
    pub(super) fn get(&self, k: &str) -> &str {
        self.f.get(k).map_or("", String::as_str)
    }

    pub(super) fn set(&mut self, k: &'static str, v: impl Into<String>) {
        self.f.insert(k, v.into());
    }

    pub(super) fn load(file: &Path) -> Self {
        let mut r = Self::default();
        for k in START_KEYS {
            r.set(k, header(file, k));
        }
        r.note = body(file);
        r
    }

    /// What the start began: a plan's shift, or a prompt's conversation; empty when neither.
    fn began(&self) -> String {
        ["shift", "session"]
            .iter()
            .find(|k| !self.get(k).is_empty())
            .map_or_default(|k| format!("{k} {}", self.get(k)))
    }

    pub(super) fn validate(&self) -> Out<()> {
        if !id_ok(self.get("schedule")) {
            return Err("a start needs the schedule it belongs to".into());
        }
        if !utc_ok(self.get("started")) {
            return Err("--started needs UTC, YYYY-MM-DDTHH:MM:SSZ".into());
        }
        if !self.get("ended").is_empty() && !utc_ok(self.get("ended")) {
            return Err("--ended needs UTC, YYYY-MM-DDTHH:MM:SSZ".into());
        }
        if !self.get("outcome").is_empty()
            && !matches!(
                self.get("outcome"),
                "done" | "stopped" | "skipped" | "missed" | "failed"
            )
        {
            return Err("--outcome must be done, stopped, skipped, missed or failed".into());
        }
        for k in ["session", "shift"] {
            if !self.get(k).is_empty() && !plain(self.get(k), 500) {
                return Err(format!("--{k} needs one line, at most 500 characters"));
            }
        }
        if self.note.chars().count() > 16000 {
            return Err("note stays within 16000 characters".into());
        }
        if self.note.ends_with("\n## Prompt") || self.note.ends_with("\n## Context") {
            return Err("note cannot contain a record heading".into());
        }
        Ok(())
    }

    pub(super) fn render(&self) -> String {
        let mut out = format!(
            "---\nid: {}\nschedule: {}\nstarted: {}\n",
            self.get("id"),
            self.get("schedule"),
            self.get("started")
        );
        for k in &START_KEYS[3..] {
            out.push_str(&opt_line(k, self.get(k)));
        }
        out.push_str("---\n");
        if !self.note.is_empty() {
            writeln!(out, "{}", self.note).expect("a String takes any text");
        }
        out
    }

    pub(super) fn print(&self, file: &Path) -> String {
        let mut out = format!(
            "start {}\nfile: {}\nschedule: {}\nstarted: {}\n",
            self.get("id"),
            file.display(),
            self.get("schedule"),
            self.get("started")
        );
        for k in &START_KEYS[3..] {
            out.push_str(&print_line(k, self.get(k)));
        }
        out.push_str(&print_line("note", &self.note));
        out
    }

    pub(super) fn apply(&mut self, f: &Flags) -> Out<()> {
        for (k, flag) in [
            ("schedule", "schedule"),
            ("started", "started"),
            ("ended", "ended"),
            ("outcome", "outcome"),
            ("session", "session"),
            ("shift", "shift"),
        ] {
            if f.seen(flag) {
                self.set(k, f.trimmed(flag));
            }
        }
        for (k, max, message) in [
            (
                "minutes",
                10_000_000,
                "--minutes needs a whole number, zero or more",
            ),
            (
                "tokens",
                100_000_000,
                "--tokens needs a whole number, zero or more",
            ),
        ] {
            if f.seen(k) {
                let raw = f.trimmed(k);
                let v = if raw.is_empty() {
                    raw
                } else {
                    whole(&raw, 0, max).ok_or(message)?
                };
                self.set(k, v);
            }
        }
        if f.seen("note") {
            self.note = f.raw("note");
        }
        Ok(())
    }

    pub(super) fn save(&self, dir: &Path) -> Out<PathBuf> {
        let starts = starts_in(dir)?;
        let folder = starts.join(self.get("schedule"));
        fs::create_dir_all(&folder).map_err(|_| format!("cannot create {}", folder.display()))?;
        if folder.is_symlink() || starts.is_symlink() {
            return Err("the starts folder is a link".into());
        }
        let file = folder.join(format!("{}.md", self.get("id")));
        write_atomic(&file, &self.render())?;
        Ok(file)
    }
}
