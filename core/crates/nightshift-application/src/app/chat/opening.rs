//! Starting a conversation: where its agent works, the shift it is for, and what it is called.

use nightshift_domain::agent_identity::Seat;
use nightshift_domain::character::Applied;
use nightshift_domain::chat::{self as domain, Purpose, State};

use super::{
    folder_for, token, Chat, ChatError, Live, Stored, Summary, ASSISTANT_FOLDER, REVIEWER_FOLDER,
};
use crate::app::projects;

/// How much of the first message becomes the conversation's title.
const TITLE_CHARS: usize = 60;

fn starting_title(purpose: Purpose, project: Option<&str>) -> String {
    project.map_or_else(
        || purpose.key().to_owned(),
        |p| format!("{} · {p}", purpose.key()),
    )
}

fn title_from(text: &str, project: Option<&str>) -> String {
    let line = nightshift_domain::line_ends::one_line(text);
    let short = if line.chars().count() > TITLE_CHARS {
        format!(
            "{}…",
            line.chars().take(TITLE_CHARS - 1).collect::<String>()
        )
    } else {
        line
    };
    project.map_or_else(|| short.clone(), |p| format!("{p}: {short}"))
}

impl Chat {
    /// Start a session; its agent starts with the first message.
    ///
    /// # Errors
    /// The host or purpose is not one, a project session names no listed project, or the record
    /// cannot be written.
    pub fn start(
        &self,
        seat: &Seat,
        purpose: Purpose,
        project: Option<String>,
    ) -> Result<Summary, ChatError> {
        self.start_on(seat, purpose, project, None)
    }

    /// The shift a shift session is for: the one named, when the project has it, else the project's
    /// only shift that is still going. Several going and none named is refused, since a project
    /// alone does not say which shift is meant.
    fn shift_for(folder: &str, named: Option<String>) -> Result<String, ChatError> {
        let shifts = crate::app::shifts::all(std::path::Path::new(folder)).map_err(|e| {
            ChatError::Invalid(format!("the project's shifts could not be read: {e:?}"))
        })?;
        if let Some(id) = named {
            if shifts.iter().any(|r| r.id == id) {
                return Ok(id);
            }
            return Err(ChatError::Invalid(crate::app::shifts::no_shift(
                &shifts, &id,
            )));
        }
        let going: Vec<&str> = shifts
            .iter()
            .filter(|r| {
                r.role == crate::app::shifts::Role::Shift
                    && r.archive.is_none()
                    && r.standing() != nightshift_domain::shift_records::ShiftState::Ended
            })
            .map(|r| r.id.as_str())
            .collect();
        match going.as_slice() {
            [only] => Ok((*only).to_owned()),
            [] => Err(ChatError::Invalid(
                "a session about a shift needs one, and the project has none going: name it with shiftId"
                    .into(),
            )),
            several => Err(ChatError::Invalid(format!(
                "a session about a shift needs it named with shiftId: the project has {} going ({})",
                several.len(),
                several.join(", ")
            ))),
        }
    }

    /// [`Chat::start`], for a session bound to one shift of its project.
    ///
    /// # Errors
    /// As [`Chat::start`], and a shift session whose shift cannot be told.
    pub fn start_on(
        &self,
        seat: &Seat,
        purpose: Purpose,
        project: Option<String>,
        shift: Option<String>,
    ) -> Result<Summary, ChatError> {
        Self::check_seat(seat).map_err(ChatError::Invalid)?;
        let project = if purpose == Purpose::Assistant {
            None
        } else {
            project
        };
        if purpose != Purpose::Assistant && project.is_none() {
            return Err(ChatError::Invalid(format!(
                "a {} session needs a project",
                purpose.key()
            )));
        }
        self.open(seat, purpose, project, shift)
    }

    /// Start a scheduled prompt's conversation, in its project's folder when it has one. It belongs
    /// to no shift: a plan's schedule starts one, a prompt's does not.
    ///
    /// # Errors
    /// The host offers no chat, the project is not in the person's list, or the session cannot be
    /// kept.
    pub(super) fn start_scheduled(
        &self,
        seat: &Seat,
        project: Option<String>,
    ) -> Result<Summary, ChatError> {
        Self::check_seat(seat).map_err(ChatError::Invalid)?;
        self.open(seat, Purpose::Assistant, project, None)
    }

    /// Start the conversation of a reviewer of what agents are told, called `title`. It works in the
    /// reviewers' folder, where no file of `project` is given to it.
    ///
    /// # Errors
    /// The host offers no chat, the project is not in the person's list, or the session cannot be
    /// kept.
    pub(in crate::app) fn start_audit(
        &self,
        seat: &Seat,
        project: Option<String>,
        title: &str,
    ) -> Result<Summary, ChatError> {
        Self::check_seat(seat).map_err(ChatError::Invalid)?;
        let id = self.open(seat, Purpose::Audit, project, None)?.id;
        self.rename(&id, title)
    }

    /// Start the conversation that takes `title`'s files out of Git. It works in the project's
    /// folder, and the person sees it and can write in it.
    ///
    /// # Errors
    /// The host offers no chat, the project is not in the person's list, or the session cannot be
    /// kept.
    pub(in crate::app) fn start_untrack(
        &self,
        seat: &Seat,
        project: Option<String>,
        title: &str,
    ) -> Result<Summary, ChatError> {
        Self::check_seat(seat).map_err(ChatError::Invalid)?;
        let id = self.open(seat, Purpose::Untrack, project, None)?.id;
        self.rename(&id, title)
    }

    /// Keeps a new conversation of `purpose` in `project`'s folder, or the app's own with none.
    pub(super) fn open(
        &self,
        seat: &Seat,
        purpose: Purpose,
        project: Option<String>,
        shift: Option<String>,
    ) -> Result<Summary, ChatError> {
        let project = project.map(|id| projects::Ids::read().replaced(&id).unwrap_or(id));
        let (cwd, name) = match project.as_deref() {
            None => (self.own_folder(ASSISTANT_FOLDER)?, None),
            Some(id) => folder_for(Some(id))
                .ok_or_else(|| ChatError::Invalid(crate::app::find::no_project(id)))?,
        };
        let cwd = if purpose == Purpose::Audit {
            self.own_folder(REVIEWER_FOLDER)?
        } else {
            cwd
        };
        let shift_id = if purpose == Purpose::Shift {
            Some(Self::shift_for(&cwd, shift)?)
        } else {
            None
        };
        let summary = Summary {
            shift_id,
            id: crate::record::ids::uuid().map_err(ChatError::Store)?,
            host: seat.host.clone(),
            connection: seat.connection.clone(),
            model: seat.model.clone(),
            effort: seat.effort.clone(),
            purpose,
            project_id: project,
            title: starting_title(purpose, name.as_deref()),
            state: State::Idle,
            created_at: crate::system::clock::utc_millis(),
            character: Applied::default(),
            ask_before: crate::app::settings::ask_before(&self.person_settings()?),
            skills: Vec::new(),
        };
        let mut stored = Stored {
            summary,
            host_session: None,
            fork: None,
            cwd,
            character: None,
        };
        stored.summary.character = Applied::of(stored.character(&self.book()?));
        let summary = stored.summary.clone();
        self.save(&stored)?;
        self.append(
            &summary.id,
            &domain::transcript_header(
                &summary.title,
                &summary.host,
                summary.model.as_deref(),
                purpose.key(),
                summary.project_id.as_deref(),
                &summary.created_at,
            ),
        )?;
        self.lock()
            .insert(summary.id.clone(), Live::new(stored, token()?));
        Ok(summary)
    }

    /// Name a conversation by the person's first message, unless it has a name already.
    pub(super) fn retitle(&self, id: &str, text: &str) -> Result<(), ChatError> {
        let summary = self.session(id)?;
        let name = folder_for(summary.project_id.as_deref()).and_then(|(_, n)| n);
        if summary.title != starting_title(summary.purpose, name.as_deref()) {
            return Ok(());
        }
        self.entitle(id, text)
    }

    /// Call a conversation by `text`, under its project's name.
    ///
    /// # Errors
    /// No such conversation, or it cannot be kept.
    pub(in crate::app) fn entitle(&self, id: &str, text: &str) -> Result<(), ChatError> {
        let summary = self.session(id)?;
        let name = folder_for(summary.project_id.as_deref()).and_then(|(_, n)| n);
        let retitled = {
            let mut s = self.lock();
            let live = s
                .get_mut(id)
                .ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
            live.stored.summary.title = title_from(text, name.as_deref());
            live.stored.clone()
        };
        self.save(&retitled)
    }
}
