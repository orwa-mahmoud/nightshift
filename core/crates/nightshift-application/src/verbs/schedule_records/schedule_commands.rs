//! The records of the schedules themselves: made, changed, paused, removed and shown.

use crate::system::fs;
use crate::system::fs::OnDisk as _;
use std::path::Path;

use super::sched::Sched;
use crate::planning::plans;
use crate::project::site::Site;
use nightshift_domain::schedule::{date_ok, id_ok};

use super::start_commands::starts_in;
use super::{find_in, list_dir, person_dir, Ctx, Out};
use crate::app::settings;
use crate::app::skills::Skills;

impl Ctx {
    pub(super) fn add_schedule(&mut self) -> Out<String> {
        if !self.flags.pos.is_empty() {
            return Err("add takes no positional id; pass --id".into());
        }
        if self.flags.seen("start") {
            return Err("add of a schedule does not take --start".into());
        }
        let mut s = Sched::blank();
        s.apply(&self.flags)?;
        if s.get("cadence").is_empty() {
            return Err("add needs --cadence".into());
        }
        if s.get("name").is_empty() {
            return Err("add needs --name".into());
        }
        s.validate()?;
        self.note_plan(&s)?;
        self.note_skill(&s);
        let scope = s.get("scope").to_owned();
        let dir = self.dir_for(&scope)?;
        self.lock(&dir)?;
        let id = if self.flags.seen("id") {
            let id = self.flags.trimmed("id");
            if !id_ok(&id) {
                return Err("--id must be a letter and three letters or digits".into());
            }
            if find_in(&dir, &id).is_some() {
                return Err(format!("schedule {id} already exists"));
            }
            id
        } else {
            Self::new_id(&dir, |d, id| find_in(d, id).is_some())
                .ok_or("could not give the schedule an id")?
        };
        s.set("id", id.clone());
        s.set(
            "created",
            crate::system::clock::local_now(crate::system::clock::Precision::Minute),
        );
        let file = s.save(&dir, None)?;
        Ok(format!(
            "added schedule {id}\n{}",
            Sched::load(&file)?.print(&file)?
        ))
    }

    pub(super) fn change_schedule(&mut self) -> Out<String> {
        let id = self.flags.id("change")?;
        let hit = self.locked_schedule(&id, &self.flags.scope())?;
        let mut s = Sched::load(&hit.file)?;
        let old_scope = s.get("scope").to_owned();
        s.apply(&self.flags)?;
        if s.get("scope") != old_scope {
            return Err(format!(
                "scope stays {old_scope}; remove the schedule and add it again to move it"
            ));
        }
        s.validate()?;
        self.note_plan(&s)?;
        self.note_skill(&s);
        let file = s.save(hit.file.parent().unwrap_or(Path::new(".")), Some(&hit.file))?;
        Ok(format!(
            "updated schedule {}\n{}",
            s.get("id"),
            Sched::load(&file)?.print(&file)?
        ))
    }

    /// Says that the plan just given to a project's schedule is none that waits, when others do: a
    /// schedule may name a plan before it is made, and a misspelled one is heard now.
    fn note_plan(&mut self, s: &Sched) -> Out<()> {
        if !self.flags.seen("plan") || s.get("scope") != "project" {
            return Ok(());
        }
        let site = Site::open(&self.workspace()?, None).map_err(|e| e.to_string())?;
        if let Err(why) = plans::named(&site, s.get("plan")) {
            if !plans::waiting(&site).is_empty() {
                crate::verbs::note(&format!(
                    "{why}. The schedule starts nothing until a plan of that name waits"
                ));
            }
        }
        Ok(())
    }

    /// Says that the skill just given to a schedule is none of the person's own: its agent may have
    /// one of that name itself, and a misspelled one is heard now.
    fn note_skill(&self, s: &Sched) {
        let skill = s.get("skill");
        if !self.flags.seen("skill") || skill.is_empty() {
            return;
        }
        let listed = settings::folder().and_then(|folder| {
            let listing = Skills::new(folder).listing().map_err(|e| e.to_string())?;
            Ok(listing.find_by_key(skill).is_some())
        });
        match listed {
            Ok(true) => {}
            Ok(false) => crate::verbs::note(&format!(
                "{skill} is not in your library. The agent follows it if it has a skill of that name itself"
            )),
            Err(why) => crate::verbs::note(&format!("your skills could not be read: {why}")),
        }
    }

    pub(super) fn set_status(&mut self, pause: bool) -> Out<String> {
        let id = self.flags.id(if pause { "pause" } else { "resume" })?;
        let until = if pause && self.flags.seen("until") {
            self.flags.trimmed("until")
        } else {
            String::new()
        };
        if !until.is_empty() && !date_ok(&until) {
            return Err("--until needs a real YYYY-MM-DD".into());
        }
        let hit = self.locked_schedule(&id, &self.flags.scope())?;
        let mut s = Sched::load(&hit.file)?;
        s.set("status", if pause { "paused" } else { "active" });
        s.set("until", until);
        s.validate()?;
        let file = s.save(hit.file.parent().unwrap_or(Path::new(".")), Some(&hit.file))?;
        Ok(format!(
            "updated schedule {}\n{}",
            s.get("id"),
            Sched::load(&file)?.print(&file)?
        ))
    }

    pub(super) fn remove_schedule(&mut self) -> Out<String> {
        let id = self.flags.id("remove")?;
        let hit = self.locked_schedule(&id, &self.flags.scope())?;
        if hit.file.is_link() {
            return Err(format!("refusing to remove a link: {}", hit.file.display()));
        }
        let starts = starts_in(hit.file.parent().unwrap_or(Path::new(".")))?.join(&id);
        if starts.is_link() {
            return Err(format!("the runs of {id} are a link; not removing"));
        }
        if starts.holds_folder() {
            fs::remove_dir_all(&starts)
                .map_err(|e| format!("cannot remove the runs of {id}: {e}"))?;
        }
        fs::remove_file(&hit.file).map_err(|_| format!("cannot remove schedule {id}"))?;
        Ok(format!("removed schedule {id}\n"))
    }

    pub(super) fn list(&mut self) -> Out<String> {
        if self.flags.seen("start") {
            return Err("list does not take --start; pass --schedule to list its runs".into());
        }
        if !self.flags.pos.is_empty() {
            return Err("list takes no positional id; pass --schedule to list its runs".into());
        }
        let scope = if self.flags.seen("scope") {
            self.flags.trimmed("scope")
        } else {
            "all".to_owned()
        };
        if self.flags.seen("schedule") {
            return self.list_starts(&scope);
        }
        if !matches!(scope.as_str(), "all" | "project" | "person") {
            return Err("--scope must be project, person or all".into());
        }
        let mut lines: Vec<String> = Vec::new();
        if matches!(scope.as_str(), "all" | "project") {
            if let Some(dir) = self.project_dir()? {
                lines.extend(list_dir("project", &dir));
            }
        }
        if matches!(scope.as_str(), "all" | "person") {
            lines.extend(list_dir("person", &person_dir()?));
        }
        Ok(if lines.is_empty() {
            "none\n".into()
        } else {
            format!("{}\n", lines.join("\n"))
        })
    }

    pub(super) fn show_schedule(&mut self) -> Out<String> {
        let id = self.flags.id("show")?;
        let hit = self.locate_schedule(&id, &self.flags.scope())?;
        Sched::load(&hit.file)?.print(&hit.file)
    }
}
