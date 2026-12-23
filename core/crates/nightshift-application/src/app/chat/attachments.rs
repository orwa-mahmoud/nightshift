//! What a message carries besides its words. A file the person drops, pastes or picks is written
//! to the conversation's own folder as it arrives, never held whole, and goes to the agent as an
//! image or by its path, as the agent's host takes it. One of the project's own records goes by
//! its path and is never copied; it is found again when the project keeps its records in another
//! folder. Each is checked again when its message goes out, so a message is never sent without a
//! file it names.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use nightshift_domain::attachment::{
    self as domain, Attachment, Delivery, Going, ImageBy, Kind, Outgoing, Refusal, Takes,
};
use nightshift_domain::layout::STATE_FOLDER;
use nightshift_infra::workspace::records_folder;

use super::super::contract::{entries, value, values};
use super::super::records::{inside, relative};
use super::{Chat, ChatError};

/// The folder of the app's folder that holds each conversation's attachments, one folder each.
const FOLDER: &str = "attachments";
/// The folder each conversation's instructions are written in, one file each.
const INSTRUCTIONS_FOLDER: &str = "instructions";
/// The name an upload is written under until all of it has arrived.
const ARRIVING: &str = ".arriving";
/// How much of an upload is read at a time.
const PIECE: usize = 64 * 1024;
/// The media type an attached folder is named by.
const FOLDER_TYPE: &str = "inode/directory";
/// The media type of a Markdown record, and of a file whose type nothing names.
const MARKDOWN_TYPE: &str = "text/markdown";
const ANY_TYPE: &str = "application/octet-stream";

/// The attachment as it is kept; a record with its `place` in the records folder, which stays the
/// same when that folder is moved.
fn stored_json(a: &Attachment, place: Option<&str>) -> String {
    json!({
        "kind": a.kind.key(), "name": a.name, "mediaType": a.media_type, "bytes": a.bytes,
        "path": a.path, "record": a.record, "place": place,
    })
    .to_string()
}

/// The place in the default records folder of a record kept without its place.
fn default_place(a: &Attachment) -> Option<String> {
    let path = a.path.replace('\\', "/");
    let (_, place) = path.rsplit_once(&format!("/{STATE_FOLDER}/"))?;
    (a.kind == Kind::Record).then(|| place.to_owned())
}

/// The attachment kept as `text`, and a record's place in the records folder.
fn from_stored(id: &str, text: &str) -> Result<(Attachment, Option<String>), ChatError> {
    let v: Value = serde_json::from_str(text)
        .map_err(|e| ChatError::Store(format!("the attachment {id} is not JSON: {e}")))?;
    let s = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
    let lacks = || ChatError::Store(format!("the attachment {id} lacks a field it needs"));
    let a = Attachment {
        id: id.to_owned(),
        kind: s("kind")
            .as_deref()
            .and_then(Kind::from_key)
            .ok_or_else(lacks)?,
        name: s("name").ok_or_else(lacks)?,
        media_type: s("mediaType").ok_or_else(lacks)?,
        bytes: v.get("bytes").and_then(Value::as_u64).ok_or_else(lacks)?,
        path: s("path").ok_or_else(lacks)?,
        record: s("record"),
    };
    let place = s("place").or_else(|| default_place(&a));
    Ok((a, place))
}

fn refusal_json(r: Refusal) -> Value {
    json!({ "code": value("ATTACHMENT_REFUSALS", r.key()), "limit": r.limit() })
}

/// The attachment as the contract shapes it, with how it would go now.
fn view_json(a: &Attachment, present: bool, went: Result<Delivery, Refusal>) -> Value {
    let went = if present { went } else { Err(Refusal::Missing) };
    json!({
        "id": a.id, "kind": a.kind.key(), "name": a.name, "mediaType": a.media_type,
        "bytes": a.bytes, "path": a.path, "record": a.record, "present": present,
        "delivery": went.ok().map(Delivery::key),
        "refusal": went.err().map(refusal_json),
    })
}

/// The media type a record is named by, from what it is.
fn record_type(path: &Path) -> String {
    if path.is_dir() {
        return FOLDER_TYPE.to_owned();
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext == "md" {
        return MARKDOWN_TYPE.to_owned();
    }
    entries("RECEIPT_IMAGE_TYPES")
        .into_iter()
        .find(|(e, _)| *e == ext)
        .map_or_else(|| ANY_TYPE.to_owned(), |(_, t)| t.to_owned())
}

/// A record's path inside `project`'s records folder, as the record views name it (from the
/// project or from the records folder), checked to stay inside it, links followed.
fn record_path(project: &Path, given: &str) -> Option<PathBuf> {
    let root = nightshift_infra::paths::resolved(records_folder(project)).ok()?;
    let place = inside(project, &root, given.trim_end_matches('/'))?;
    let real = nightshift_infra::paths::resolved(root.join(place)).ok()?;
    real.starts_with(&root).then_some(real)
}

/// The media type an upload is kept under: the one the request named, in lower case, or the type
/// of a file whose type nothing names.
fn upload_media_type(given: &str) -> String {
    let given = given.trim();
    if given.is_empty() {
        ANY_TYPE.to_owned()
    } else {
        given.to_ascii_lowercase()
    }
}

/// Writes `body` to `arriving` a piece at a time. Answers the bytes written, or, as soon as they
/// pass `limit`, the bytes read so far as the refusal.
fn write_arriving(
    arriving: &Path,
    body: &mut dyn Read,
    limit: Option<u64>,
) -> Result<Result<u64, u64>, std::io::Error> {
    let mut file = std::fs::File::create(arriving)?;
    let mut piece = vec![0_u8; PIECE];
    let mut total: u64 = 0;
    loop {
        let n = body.read(&mut piece)?;
        if n == 0 {
            break;
        }
        total += u64::try_from(n).unwrap_or(u64::MAX);
        if limit.is_some_and(|max| total > max) {
            return Ok(Err(total));
        }
        file.write_all(&piece[..n])?;
    }
    file.flush()?;
    Ok(Ok(total))
}

impl Chat {
    /// Where a conversation's uploads are kept: a folder of the app's own, one per conversation,
    /// which its agent is given to read.
    pub(super) fn attachments_folder(&self, id: &str) -> PathBuf {
        self.folder.join(FOLDER).join(id)
    }

    /// The file a conversation's agent is handed its instructions in, beside its attachments.
    pub(super) fn instructions_file(&self, id: &str) -> PathBuf {
        self.folder
            .join(INSTRUCTIONS_FOLDER)
            .join(format!("{id}.md"))
    }

    /// What the conversation's agent takes in a message.
    fn takes(&self, id: &str) -> Result<Takes, ChatError> {
        crate::host_registry::chat_takes(&self.session(id)?.host).map_err(ChatError::Store)
    }

    /// The largest attachment the person allows; `None` when they set no limit.
    fn person_limit(&self) -> Result<Option<u64>, ChatError> {
        Ok(super::super::settings::attachment_limit(
            &self.person_settings()?,
        ))
    }

    /// The project whose records the conversation carries.
    fn project_of(&self, id: &str) -> Result<PathBuf, ChatError> {
        let s = self.lock();
        let l = s.get(id).ok_or_else(|| ChatError::Unknown(id.to_owned()))?;
        if l.stored.summary.project_id.is_none() {
            return Err(ChatError::Invalid(
                "only a conversation about a project carries its records".into(),
            ));
        }
        Ok(PathBuf::from(&l.stored.cwd))
    }

    /// One of the conversation's attachments; one of another conversation is not found. A record
    /// that is no longer where it was attached is looked for in the folder the project keeps its
    /// records in now.
    fn attachment_of(&self, id: &str, attachment: &str) -> Result<Attachment, ChatError> {
        let (mut a, place) = match self.with_store(|store| store.attachment(attachment))? {
            Some((session, text)) if session == id => from_stored(attachment, &text)?,
            _ => return Err(ChatError::Unknown(attachment.to_owned())),
        };
        if let Some(place) = place.filter(|_| !Path::new(&a.path).exists()) {
            if let Some(found) = record_path(&self.project_of(id)?, &place) {
                a.path = found.display().to_string();
            }
        }
        Ok(a)
    }

    /// The attachment as it stands now, against the conversation's agent as it is now.
    fn view_of(a: &Attachment, takes: &Takes, limit: Option<u64>) -> Value {
        view_json(
            a,
            Path::new(&a.path).exists(),
            domain::deliver(a, takes, limit),
        )
    }

    /// Each attachment named, as it stands now; one the store no longer holds is left out.
    pub(super) fn views(&self, id: &str, ids: &[String]) -> Vec<Value> {
        if ids.is_empty() {
            return Vec::new();
        }
        let (takes, limit) = match (self.takes(id), self.person_limit()) {
            (Ok(t), Ok(l)) => (t, l),
            (Err(e), _) | (_, Err(e)) => {
                eprintln!(
                    "ns ui: the attachments of {id} could not be weighed against its agent: {e:?}"
                );
                return Vec::new();
            }
        };
        ids.iter()
            .filter_map(|a| self.attachment_of(id, a).ok())
            .map(|a| Self::view_of(&a, &takes, limit))
            .collect()
    }

    fn keep(&self, id: &str, a: &Attachment, place: Option<&str>) -> Result<Value, ChatError> {
        self.with_store(|store| store.put_attachment(id, &a.id, &stored_json(a, place)))?;
        Ok(Self::view_of(a, &self.takes(id)?, self.person_limit()?))
    }

    /// Take a file the person dropped, pasted or picked, read from `body` as it arrives and kept
    /// in the conversation's folder under its own name. `length` is the size the request
    /// announced, when it did. Answers the attachment as it stands.
    ///
    /// # Errors
    /// No such session; a file past the person's limit, which is not kept; or a write that fails.
    pub fn upload(
        &self,
        id: &str,
        name: &str,
        media_type: &str,
        length: Option<u64>,
        body: &mut dyn Read,
    ) -> Result<Value, ChatError> {
        self.session(id)?;
        let limit = self.person_limit()?;
        let named = domain::file_name(name);
        let media = upload_media_type(media_type);
        let refused = |bytes: u64, limit: u64| {
            let a = Attachment {
                id: String::new(),
                kind: Kind::Upload,
                name: named.clone(),
                media_type: media.clone(),
                bytes,
                path: String::new(),
                record: None,
            };
            ChatError::TooLarge(view_json(&a, true, Err(Refusal::PersonLimit(limit))))
        };
        if let (Some(len), Some(max)) = (length, limit) {
            if len > max {
                return Err(refused(len, max));
            }
        }
        let attachment = nightshift_infra::ids::random_id();
        let dir = self.attachments_folder(id).join(&attachment);
        let write_failed = |what: &str, e: std::io::Error| {
            ChatError::Store(format!("{what} {} failed: {e}", dir.display()))
        };
        std::fs::create_dir_all(&dir).map_err(|e| write_failed("making", e))?;
        let arriving = dir.join(ARRIVING);
        let total = match write_arriving(&arriving, body, limit) {
            Ok(Ok(total)) => total,
            Ok(Err(total)) => {
                std::fs::remove_dir_all(&dir).map_err(|e| write_failed("removing", e))?;
                return Err(refused(total, limit.unwrap_or(total)));
            }
            Err(e) => {
                if let Err(cleanup) = std::fs::remove_dir_all(&dir) {
                    eprintln!(
                        "ns ui: an upload to {} that failed was not cleared: {cleanup}",
                        dir.display()
                    );
                }
                return Err(write_failed("writing an upload in", e));
            }
        };
        let path = dir.join(&named);
        std::fs::rename(&arriving, &path).map_err(|e| write_failed("naming an upload in", e))?;
        self.keep(
            id,
            &Attachment {
                id: attachment,
                kind: Kind::Upload,
                name: named,
                media_type: media,
                bytes: total,
                path: path.display().to_string(),
                record: None,
            },
            None,
        )
    }

    /// Attach one of the project's own records by its path inside the project, as the record
    /// views name it. `name` is what the person knows it by; without one it goes by its file's
    /// name. Nothing is copied: the agent reads the record where it is.
    ///
    /// # Errors
    /// No such session, a conversation with no project, a record kind the contract does not
    /// name, or a path that is not a record inside the project's records folder.
    pub fn attach_record(
        &self,
        id: &str,
        record: &str,
        path: &str,
        name: Option<&str>,
    ) -> Result<Value, ChatError> {
        if !values("RECORD_ATTACHMENTS").contains(&record) {
            return Err(ChatError::Invalid(format!(
                "record is one of {}",
                values("RECORD_ATTACHMENTS").join(", ")
            )));
        }
        let project = self.project_of(id)?;
        let real =
            record_path(&project, path).ok_or_else(|| ChatError::Unknown(path.to_owned()))?;
        let bytes = if real.is_dir() {
            0
        } else {
            std::fs::metadata(&real)
                .map_err(|e| ChatError::Store(format!("reading {} failed: {e}", real.display())))?
                .len()
        };
        // One line, as every name in a message's list of what it carries.
        let called = name
            .map(nightshift_domain::line_ends::one_line)
            .filter(|n| !n.is_empty());
        self.keep(
            id,
            &Attachment {
                id: nightshift_infra::ids::random_id(),
                kind: Kind::Record,
                name: called.unwrap_or_else(|| {
                    real.file_name()
                        .map_or_else(|| path.to_owned(), |n| n.to_string_lossy().into_owned())
                }),
                media_type: record_type(&real),
                bytes,
                path: real.display().to_string(),
                record: Some(record.to_owned()),
            },
            Some(&relative(&records_folder(&project), &real)),
        )
    }

    /// Take an attachment off before it is sent: its record goes, and an upload's own folder.
    ///
    /// # Errors
    /// No such session or attachment, one a waiting message carries, or a removal that fails.
    pub fn detach(&self, id: &str, attachment: &str) -> Result<(), ChatError> {
        let a = self.attachment_of(id, attachment)?;
        let carried = self
            .with_store(|store| store.line(id))?
            .messages
            .iter()
            .any(|m| m.attachments.iter().any(|x| x == attachment));
        if carried {
            return Err(ChatError::Invalid(
                "a waiting message carries this attachment: take it off that message first".into(),
            ));
        }
        self.with_store(|store| store.remove_attachment(attachment))?;
        if a.kind == Kind::Upload {
            let dir = self.attachments_folder(id).join(attachment);
            match std::fs::remove_dir_all(&dir) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    return Err(ChatError::Store(format!(
                        "removing {} failed: {e}",
                        dir.display()
                    )))
                }
            }
        }
        Ok(())
    }

    /// An uploaded image itself, for its preview: its media type and bytes.
    ///
    /// # Errors
    /// No such session or attachment, one that is no image upload, or one gone from its folder.
    pub fn attached_image(
        &self,
        id: &str,
        attachment: &str,
    ) -> Result<(String, Vec<u8>), ChatError> {
        let a = self.attachment_of(id, attachment)?;
        let image = a.kind == Kind::Upload
            && entries("RECEIPT_IMAGE_TYPES")
                .iter()
                .any(|(_, t)| t.eq_ignore_ascii_case(&a.media_type));
        if !image {
            return Err(ChatError::Unknown(attachment.to_owned()));
        }
        match std::fs::read(&a.path) {
            Ok(bytes) => Ok((a.media_type, bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Err(ChatError::Unknown(attachment.to_owned()))
            }
            Err(e) => Err(ChatError::Store(format!("reading {} failed: {e}", a.path))),
        }
    }

    /// Whether a message may go with these words and attachments: it needs one or the other.
    pub(super) fn has_content(text: &str, attachments: &[String]) -> Result<(), ChatError> {
        if text.trim().is_empty() && attachments.is_empty() {
            return Err(ChatError::Invalid(
                "a message needs some text or an attachment".into(),
            ));
        }
        Ok(())
    }

    /// Every named attachment is the conversation's.
    pub(super) fn check_attachments(
        &self,
        id: &str,
        attachments: &[String],
    ) -> Result<(), ChatError> {
        for a in attachments {
            self.attachment_of(id, a)?;
        }
        Ok(())
    }

    /// The message as it goes to the conversation's agent: each attachment checked to be where
    /// it was kept and weighed against the agent as it is now, and each image the host takes
    /// inside the message read in. A message with any attachment that cannot go is refused
    /// whole, with each such attachment as it stands.
    ///
    /// # Errors
    /// An attachment that is gone or that the agent cannot take; or the store.
    pub(super) fn outgoing(
        &self,
        id: &str,
        text: &str,
        attachments: &[String],
    ) -> Result<Outgoing, ChatError> {
        if attachments.is_empty() {
            return Ok(Outgoing::text(text));
        }
        let (takes, limit) = (self.takes(id)?, self.person_limit()?);
        let mut going = Vec::new();
        let mut refused = Vec::new();
        for named in attachments {
            let a = self.attachment_of(id, named)?;
            let present = Path::new(&a.path).exists();
            match (present, domain::deliver(&a, &takes, limit)) {
                (true, Ok(delivery)) => going.push((a, delivery)),
                (present, went) => refused.push(view_json(&a, present, went)),
            }
        }
        if !refused.is_empty() {
            return Err(ChatError::Refused(refused));
        }
        let mut out = Outgoing {
            text: text.to_owned(),
            attachments: Vec::new(),
        };
        for (a, delivery) in going {
            let data = if delivery == Delivery::Image && takes.image_by == ImageBy::Data {
                match std::fs::read(&a.path) {
                    Ok(bytes) => Some(nightshift_domain::base64::encode(&bytes)),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        return Err(ChatError::Refused(vec![view_json(&a, false, Ok(delivery))]));
                    }
                    Err(e) => {
                        return Err(ChatError::Store(format!("reading {} failed: {e}", a.path)))
                    }
                }
            } else {
                None
            };
            out.attachments.push(Going {
                attachment: a,
                delivery,
                data,
            });
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder that is removed when the test ends.
    struct Folder(PathBuf);

    impl Folder {
        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            if let Err(e) = std::fs::remove_dir_all(&self.0) {
                eprintln!("the test folder {} stayed: {e}", self.0.display());
            }
        }
    }

    #[test]
    fn a_record_path_stays_inside_the_records_folder() {
        let dir = std::env::temp_dir().join(format!("ns-attach-records-{}", std::process::id()));
        match std::fs::remove_dir_all(&dir) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => panic!("an earlier turn's folder {} stayed: {e}", dir.display()),
        }
        let project = Folder(dir);
        let records = project.path().join(STATE_FOLDER).join("shifts/r1/receipts");
        std::fs::create_dir_all(&records).unwrap();
        std::fs::write(records.join("27.md"), "# 27").unwrap();
        std::fs::write(project.path().join("secret.txt"), "no").unwrap();
        let found = record_path(project.path(), ".nightshift/shifts/r1/receipts/27.md").unwrap();
        assert!(found.ends_with("shifts/r1/receipts/27.md"));
        assert_eq!(
            record_path(project.path(), "shifts/r1/receipts/27.md"),
            Some(found)
        );
        assert!(record_path(project.path(), ".nightshift/shifts/r1")
            .unwrap()
            .is_dir());
        for outside in [
            "../secret.txt",
            ".nightshift/../secret.txt",
            "/etc/passwd",
            "",
            "shifts//r1",
        ] {
            assert_eq!(record_path(project.path(), outside), None, "{outside}");
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(project.path().join("secret.txt"), records.join("link.md"))
                .unwrap();
            assert_eq!(
                record_path(project.path(), "shifts/r1/receipts/link.md"),
                None
            );
        }
        assert_eq!(record_type(&records.join("27.md")), MARKDOWN_TYPE);
        assert_eq!(record_type(&records), FOLDER_TYPE);
    }
}
