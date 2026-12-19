//! The Antigravity watchman: it watches the transcript the session record names, resumes the
//! recorded conversation with `agy --conversation` first and starts a fresh `agy` otherwise.

use nightshift_infra::progress;
use nightshift_infra::revival::{self, Child, Revival};
use nightshift_infra::shift_records::session_line;
use nightshift_infra::watch;

use super::{Baseline, Clocked, Programs, Spawned, Watch, WatchHost};

/// The programs an Antigravity session runs as.
const PROGRAMS: Programs = Programs {
    names: &["agy", "antigravity"],
    tree: "antigravity",
};

#[derive(Default)]
pub struct Antigravity {
    transcript_seen: Baseline,
}

fn transcript(w: &Watch) -> String {
    session_line(&w.site, 2)
}

impl Antigravity {
    fn spawn_rung(w: &mut Watch, rung: usize) -> Spawned {
        w.link_work_target();
        let before = progress::read(&w.site).snapshot;
        let scope = nightshift_infra::recovery::effective_scope(&w.site, "antigravity");
        if scope != "host-default" {
            w.refuse_scope(&scope, true);
            return Spawned::Failed;
        }
        let sid = w.session();
        let project = w.project.display().to_string();
        let argv: Vec<String> = if !w.agent_is_default {
            let prompt = if rung == 1 {
                &w.prompt_resume
            } else {
                &w.prompt_fresh
            };
            w.agent
                .split_whitespace()
                .map(str::to_owned)
                .chain(std::iter::once(prompt.clone()))
                .collect()
        } else if rung == 1 && !sid.is_empty() {
            w.log(&format!("watchman: reviving under launch scope {scope}"));
            vec![
                "agy".into(),
                "--conversation".into(),
                sid.clone(),
                "--add-dir".into(),
                project,
                format!("-p={}", w.prompt_resume),
            ]
        } else {
            w.log(&format!("watchman: reviving under launch scope {scope}"));
            vec![
                "agy".into(),
                "--add-dir".into(),
                project,
                format!("-p={}", w.prompt_fresh),
            ]
        };
        let child = revival::run_child(
            &w.site,
            &Revival {
                host: "antigravity",
                session: &sid,
                work_target: &w.work_target,
                project_env: "NIGHTSHIFT_PROJECT_DIR",
                project: &w.project,
                argv,
            },
        );
        if child == Child::LeaseRefused {
            w.log(
                "watchman: process lease transfer failed — not spawning beside an unfenced session",
            );
            return Spawned::Failed;
        }
        if watch::revival_proved(&w.site, w.interval_min, &before, false) {
            return Spawned::Revived;
        }
        w.log("watchman: revival child returned without moving the shift — not counting it as a resume");
        Spawned::Failed
    }
}

impl WatchHost for Antigravity {
    fn setup(&mut self, _w: &mut Watch) {
        self.transcript_seen.clear();
    }

    fn verdict(&mut self, w: &Watch, peek: bool) -> (String, Option<i64>) {
        super::process_verdict(
            w,
            &PROGRAMS,
            &transcript(w),
            self.transcript_seen.grew(&transcript(w)),
            peek,
        )
    }

    fn spawn(&mut self, w: &mut Watch, attempt: usize, _total: usize) -> Spawned {
        Self::spawn_rung(w, if attempt == 1 { 1 } else { 2 })
    }

    fn clock_out(&mut self, w: &mut Watch, _why: &str) -> Clocked {
        // The clock-out revival's own outcome is read from the ended marker that follows.
        let _ = Self::spawn_rung(w, 1);
        super::clock_out_pending(w)
    }

    fn rung_label(&self, w: &Watch, attempt: usize, _total: usize) -> String {
        if !w.agent_is_default {
            return "owner agent".into();
        }
        if attempt == 1 && !w.session().is_empty() {
            "resuming the recorded conversation".into()
        } else {
            "fresh session".into()
        }
    }

    fn revived_notice(&self, w: &Watch, how: &str) -> Option<String> {
        let id = w.session();
        let thread = if id.is_empty() {
            String::new()
        } else {
            format!(": agy --conversation {id}")
        };
        w.log(&format!(
            "watchman: revival returned — the night continues{thread}"
        ));
        let one = if id.is_empty() {
            String::new()
        } else {
            format!(". One thread: agy --conversation {id}")
        };
        Some(format!(
            "the shift session {how} and the watchman revived it{one}"
        ))
    }

    fn rebaseline(&mut self, w: &Watch) {
        self.transcript_seen.mark(&transcript(w));
    }

    fn transcript(&self, w: &Watch) -> String {
        transcript(w)
    }

    fn resume_command(&self, w: &Watch) -> String {
        let id = w.session();
        if id.is_empty() {
            String::new()
        } else {
            format!("agy --conversation {id}")
        }
    }
}
