//! The records of what a schedule started, one file for each start.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::{Path, PathBuf};

use super::start::{start_lines, Start};
use crate::planning::schedule_starts;
use crate::project::state_dir::is_plain_file;
use nightshift_domain::fits::{titled, RUN};
use nightshift_domain::schedule::id_ok;

use super::{entries, header, listed, utc_now, Ctx, Hit, Out};

pub(super) const START_FIELDS: [&str; 8] = [
    "outcome", "started", "ended", "minutes", "tokens", "session", "shift", "note",
];

/// The folder the schedules in `dir` record their starts in.
pub(super) fn starts_in(dir: &Path) -> Out<PathBuf> {
    schedule_starts::folder(dir)
        .map_err(|e| format!("cannot open the runs kept in {}: {e}", dir.display()))
}

fn start_taken(starts: &Path, id: &str) -> bool {
    crate::project::state_dir::is_plain_folder(starts)
        && entries(starts)
            .iter()
            .filter(|d| crate::project::state_dir::is_plain_folder(d))
            .any(|d| {
                let f = d.join(format!("{id}.md"));
                is_plain_file(&f) && header(&f, "id") == id
            })
}

impl Ctx {
    fn scan_starts(
        scope: &'static str,
        base: &Path,
        id: &str,
        of: &str,
        hit: &mut Option<(Hit, PathBuf)>,
    ) -> Out<()> {
        let starts = starts_in(base)?;
        if !crate::project::state_dir::is_plain_folder(&starts) {
            return Ok(());
        }
        for d in entries(&starts)
            .into_iter()
            .filter(|d| crate::project::state_dir::is_plain_folder(d))
        {
            let sid = d
                .file_name()
                .map_or_default(|n| n.to_string_lossy().into_owned());
            if !id_ok(&sid) || (!of.is_empty() && sid != of) {
                continue;
            }
            let f = d.join(format!("{id}.md"));
            if !is_plain_file(&f) || header(&f, "id") != id {
                continue;
            }
            if hit.is_some() {
                return Err(format!(
                    "run {id} matches more than one schedule; pass --schedule"
                ));
            }
            *hit = Some((Hit { scope, file: f }, base.to_path_buf()));
        }
        Ok(())
    }

    /// The one start `id` (of schedule `of`, when given): where it was found and its schedules folder.
    fn locate_start(&mut self, id: &str, scope: &str, of: &str) -> Out<(Hit, PathBuf)> {
        let mut hit = None;
        for (scope, dir) in self.folders(scope)? {
            if id_ok(id) {
                Self::scan_starts(scope, &dir, id, of, &mut hit)?;
            }
        }
        match hit {
            Some(found) => Ok(found),
            None => Err(self.no_start(id, scope, of)?),
        }
    }

    /// Why `id` names no start of a schedule of `scope`, or of the schedule `of` when one is given,
    /// and the starts there are, the newest first.
    fn no_start(&mut self, id: &str, scope: &str, of: &str) -> Out<String> {
        if !of.is_empty() {
            self.locate_schedule(of, scope)?;
        }
        let mut there = Vec::new();
        for (_, dir) in self.folders(scope)? {
            let starts = starts_in(&dir)?;
            let kept = if of.is_empty() {
                entries(&starts)
            } else {
                vec![starts.join(of)]
            };
            there.extend(kept.iter().flat_map(|one| listed(one, "started")));
        }
        there.sort_by(|(_, a), (_, b)| b.cmp(a));
        let there = there.iter().map(|(id, started)| titled(id, started));
        Ok(RUN.refusal(id, there))
    }

    fn locked_start(&mut self, cmd: &str) -> Out<(String, Hit, PathBuf)> {
        let id = self.flags.id(cmd)?;
        let scope = self.flags.scope();
        let of = if self.flags.seen("schedule") {
            self.flags.trimmed("schedule")
        } else {
            String::new()
        };
        let (hit, dir) = self.locate_start(&id, &scope, &of)?;
        self.lock(&dir)?;
        let (hit, dir) = self.locate_start(&id, hit.scope, &of)?;
        Ok((id, hit, dir))
    }

    pub(super) fn add_start(&mut self) -> Out<String> {
        let of = self.flags.trimmed("schedule");
        if of.is_empty() {
            return Err("add of a run needs --schedule".into());
        }
        if !self.flags.pos.is_empty() {
            return Err("add takes no positional id; pass --id".into());
        }
        let hit = self.locked_schedule(&of, &self.flags.scope())?;
        let dir = hit.file.parent().unwrap_or(Path::new(".")).to_path_buf();
        let mut r = Start::default();
        r.set("schedule", of.clone());
        r.set("started", utc_now());
        r.apply(&self.flags)?;
        r.set("schedule", of);
        if r.get("started").is_empty() {
            r.set("started", utc_now());
        }
        r.validate()?;
        let id = if self.flags.seen("id") {
            let id = self.flags.trimmed("id");
            if !id_ok(&id) {
                return Err("--id must be a letter and three letters or digits".into());
            }
            if start_taken(&starts_in(&dir)?, &id) {
                return Err(format!("run {id} already exists"));
            }
            id
        } else {
            Self::new_id(&starts_in(&dir)?, start_taken).ok_or("could not give the run an id")?
        };
        r.set("id", id.clone());
        let file = r.save(&dir)?;
        Ok(format!(
            "added run {id}\n{}",
            Start::load(&file).print(&file)
        ))
    }

    pub(super) fn change_start(&mut self) -> Out<String> {
        let (_, hit, dir) = self.locked_start("change")?;
        let mut r = Start::load(&hit.file);
        let old = r.get("schedule").to_owned();
        r.apply(&self.flags)?;
        if r.get("schedule") != old {
            return Err(format!("a run stays on schedule {old}"));
        }
        r.validate()?;
        let file = r.save(&dir)?;
        Ok(format!(
            "updated run {}\n{}",
            r.get("id"),
            Start::load(&file).print(&file)
        ))
    }

    pub(super) fn list_starts(&mut self, scope: &str) -> Out<String> {
        let of = self.flags.trimmed("schedule");
        if of.is_empty() {
            return Err("list of runs needs --schedule".into());
        }
        let scope = match scope {
            "all" | "" => "",
            "project" | "person" => scope,
            _ => return Err("--scope must be project, person or all".into()),
        };
        let hit = self.locate_schedule(&of, scope)?;
        let lines = start_lines(
            hit.file.parent().unwrap_or(Path::new(".")),
            &header(&hit.file, "id"),
        )?;
        Ok(if lines.is_empty() {
            "none\n".into()
        } else {
            format!("{lines}\n")
        })
    }

    pub(super) fn show_start(&mut self) -> Out<String> {
        let id = self.flags.id("show")?;
        let of = if self.flags.seen("schedule") {
            self.flags.trimmed("schedule")
        } else {
            String::new()
        };
        let (hit, _) = self.locate_start(&id, &self.flags.scope(), &of)?;
        Ok(Start::load(&hit.file).print(&hit.file))
    }

    pub(super) fn remove_start(&mut self) -> Out<String> {
        let (id, hit, _) = self.locked_start("remove")?;
        if hit.file.is_link() {
            return Err(format!("refusing to remove a link: {}", hit.file.display()));
        }
        fs::remove_file(&hit.file).map_err(|_| format!("cannot remove run {id}"))?;
        Ok(format!("removed run {id}\n"))
    }
}
