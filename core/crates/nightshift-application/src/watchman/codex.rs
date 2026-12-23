//! The Codex watchman: it reads the rollout the session record names, resumes a resumable
//! thread first and otherwise starts a fresh `codex exec`, and reads Codex's own usage-limit
//! errors and resets.

use std::io::BufRead as _;
use std::path::{Path, PathBuf};

use nightshift_domain::session_words::codex_identity_kind;
use nightshift_infra::host_adapter::CODEX_READS_INPUT;
use nightshift_infra::revival::{self, Revival};
use nightshift_infra::shift_records::session_line;
use nightshift_infra::{hosts, limits, progress, watch};

use super::{detail, Baseline, Clocked, Programs, Spawned, Watch, WatchHost};

const PROGRAMS: Programs = Programs {
    names: &["codex"],
    tree: "codex",
};

#[derive(Default)]
pub struct Codex {
    /// When the last errored turn this watchman logged completed.
    wedge_seen: Option<i64>,
    /// The rollout's size at the wake's baseline.
    rollout_seen: Baseline,
}

fn rollout(w: &Watch) -> String {
    session_line(&w.site, 2)
}

/// The folder the conversation of `rollout` was started in, as the rollout's first line has it.
fn started_in(rollout: &str) -> Option<PathBuf> {
    let file = std::fs::File::open(rollout).ok()?;
    let first = std::io::BufReader::new(file).lines().next()?.ok()?;
    let meta: serde_json::Value = serde_json::from_str(&first).ok()?;
    let dir = PathBuf::from(meta.pointer("/payload/cwd")?.as_str()?);
    dir.is_dir().then_some(dir)
}

/// How a revival starts Codex.
struct Launch {
    argv: Vec<String>,
    /// Whether it resumes the recorded conversation.
    resumes: bool,
    dir: PathBuf,
}

impl Codex {
    fn grew(&self, w: &Watch) -> bool {
        self.rollout_seen.grew(&rollout(w))
    }

    /// The verdict a failed last turn gives, or `None` when the last turn did not fail.
    fn turn_verdict(&mut self, w: &Watch, peek: bool) -> Option<(String, Option<i64>)> {
        let path = rollout(w);
        let error = limits::codex_turn_error(Path::new(&path));
        if error.is_empty() || self.grew(w) {
            return None;
        }
        let limit = error == "usage_limit_exceeded";
        let reset = limit
            .then(|| limits::codex_limit_reset(Path::new(&path)))
            .filter(|r| *r > 0);
        if !peek {
            self.note_failed_turn(w, &path, &error, limit && reset.is_none());
        }
        if limit {
            if let Some(verdict) = Self::limit_verdict(w, reset) {
                return Some((verdict.into(), reset));
            }
        }
        if !peek {
            w.note("api-error", &error);
        }
        Some(("wedge".into(), reset))
    }

    /// Records a failed turn once: the pause it began, and the log lines that say the session is
    /// wedged on `error`, and whether a usage limit's reset is `reset_unknown`.
    fn note_failed_turn(&mut self, w: &Watch, path: &str, error: &str, reset_unknown: bool) {
        let failed = limits::codex_turn_error_at(Path::new(path));
        if failed == self.wedge_seen {
            return;
        }
        self.wedge_seen = failed;
        if let Err(e) = nightshift_infra::usage::pause(
            &w.site,
            &format!("the session stopped on an API error ({error})"),
            failed,
        ) {
            eprintln!("nightshift: the pause was not recorded: {e}");
        }
        w.tell(&format!("watchman: the last turn ended on an API error ({error}) — the session is wedged, not working"));
        if reset_unknown {
            w.tell("watchman: Codex usage limit reset time is unknown");
        }
    }

    /// The verdict a usage limit gives: wait for a reset still ahead, or stay usage-limited when
    /// the owner turned off watching after one; `None` to treat it as any failed turn.
    fn limit_verdict(w: &Watch, reset: Option<i64>) -> Option<&'static str> {
        if reset.is_some_and(|r| nightshift_infra::clock::epoch_now() < r) {
            return Some("wait");
        }
        (nightshift_infra::shift_end::rule(
            &w.site,
            "watchAfterUsageLimit",
            "NIGHTSHIFT_WATCH_AFTER_USAGE_LIMIT",
        ) == "false")
            .then_some("usage-limited")
    }

    fn spawn_rung(w: &mut Watch, rung: usize) -> Spawned {
        w.link_work_target();
        let before = progress::read(&w.site).snapshot;
        let scope = nightshift_infra::recovery::effective_scope(&w.site, "codex");
        if nightshift_infra::recovery::refusal(&scope).is_some() {
            w.refuse_scope(&scope);
            return Spawned::Failed;
        }
        let sid = w.session();
        let launch = if w.agent_is_default {
            let Some(launch) = Self::launch(w, rung, &scope, &sid) else {
                return Spawned::Failed;
            };
            launch
        } else {
            Launch {
                argv: w.agent.split_whitespace().map(str::to_owned).collect(),
                resumes: rung == 1,
                dir: w.work_target.clone(),
            }
        };
        let child = revival::run_child(
            &w.site,
            &Revival {
                host: "codex",
                session: &sid,
                work_target: &launch.dir,
                project_env: "CODEX_PROJECT_DIR",
                project: &w.project,
                argv: launch.argv,
                is_owners: !w.agent_is_default,
                prompt: if launch.resumes {
                    &w.prompt_resume
                } else {
                    &w.prompt_fresh
                },
            },
        );
        if let Some(ended) = w.cut_short(child) {
            return ended;
        }
        let limited = limits::codex_turn_error(Path::new(&rollout(w))) == "usage_limit_exceeded";
        if watch::revival_proved(&w.site, w.interval_min, &before, limited) {
            return Spawned::Revived;
        }
        detail("watchman: revival child returned without moving the shift — not counting it as a resume");
        Spawned::Failed
    }

    /// The `codex exec` command for a revival under `scope`: the first rung resumes the
    /// recorded thread `sid` when it is resumable, any other starts a fresh session on the
    /// project. A resumed thread goes on in the folder it was started in, which is the one its
    /// sandbox opens to it. `None` for a scope that names no sandbox to launch in.
    fn launch(w: &Watch, rung: usize, scope: &str, sid: &str) -> Option<Launch> {
        let sandbox = scope.strip_prefix("recorded:");
        let kind = codex_identity_kind(sid);
        let resume = rung == 1 && kind == "resumable";
        if !resume && kind != "resumable" && kind != "missing" {
            w.tell(&format!("watchman: recorded Codex identity is {kind} — starting a fresh session; the punch list is the handover"));
        }
        detail(&format!("watchman: reviving under launch scope {scope}"));
        let mode = match (scope, sandbox) {
            ("host-default", _) => None,
            (_, Some(mode)) => Some(mode),
            _ => return None,
        };
        let dir = resume
            .then(|| started_in(&rollout(w)))
            .flatten()
            .unwrap_or_else(|| w.work_target.clone());
        let outside = nightshift_infra::host_adapter::codex_outside_git(&dir);
        let mut argv: Vec<String> = vec!["codex".into(), "exec".into()];
        if resume {
            argv.push("resume".into());
            argv.extend(outside);
            if let Some(mode) = mode {
                argv.extend(["-c".into(), format!("sandbox_mode=\"{mode}\"")]);
            }
            argv.push(sid.to_owned());
        } else {
            if let Some(mode) = mode {
                argv.extend(["-s".into(), mode.to_owned()]);
            }
            argv.extend(outside);
            argv.extend(["--add-dir".into(), w.project.display().to_string()]);
        }
        argv.push(CODEX_READS_INPUT.to_owned());
        Some(Launch {
            argv,
            resumes: resume,
            dir,
        })
    }
}

impl WatchHost for Codex {
    fn setup(&mut self, _w: &mut Watch) {
        self.wedge_seen = None;
        self.rollout_seen.clear();
    }

    fn verdict(&mut self, w: &Watch, peek: bool) -> (String, Option<i64>) {
        if let Some(v) = self.turn_verdict(w, peek) {
            return v;
        }
        super::process_verdict(w, &PROGRAMS, &rollout(w), self.grew(w), peek)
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
        if attempt == 1 && codex_identity_kind(&w.session()) == "resumable" {
            "resuming the recorded conversation".into()
        } else {
            "fresh session".into()
        }
    }

    fn log_revived(&self, w: &Watch, how: &str) {
        let id = w.session();
        let kind = codex_identity_kind(&id);
        if w.agent_is_default && kind != "resumable" && kind != "missing" {
            w.note("fresh-fallback", "");
            w.log(&format!("watchman: revival returned after the session {how} — a fresh session; the punch list is the handover"));
            return;
        }
        let way = hosts::resume_command(w.host, &id, &w.project);
        let thread = if way.is_empty() {
            way
        } else {
            format!(": {way}")
        };
        w.log(&format!(
            "watchman: revival returned after the session {how} — the night continues{thread}"
        ));
    }

    fn rebaseline(&mut self, w: &Watch) {
        self.rollout_seen.mark(&rollout(w));
    }

    fn transcript(&self, w: &Watch) -> String {
        rollout(w)
    }

    fn resume_command(&self, w: &Watch) -> String {
        let id = w.session();
        if codex_identity_kind(&id) == "resumable" {
            hosts::resume_command(w.host, &id, &w.project)
        } else {
            String::new()
        }
    }
}
