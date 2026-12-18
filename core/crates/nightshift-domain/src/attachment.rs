//! What a message carries besides its words, and how each piece reaches the agent: an image the
//! agent's host takes as an image goes as one; anything else goes by its path, for an agent that
//! reads files where the app keeps them. Limits come from the host and from the person, never
//! from a number of the app's own.

use std::fmt::Write as _;

/// Where an attachment comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A file the person dropped, pasted or picked, kept in the conversation's own folder.
    Upload,
    /// One of the project's own records, which stays where it is.
    Record,
}

impl Kind {
    /// The contract's key for it.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Upload => "upload",
            Self::Record => "record",
        }
    }

    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "upload" => Some(Self::Upload),
            "record" => Some(Self::Record),
            _ => None,
        }
    }
}

/// One attachment, as the app keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    pub id: String,
    pub kind: Kind,
    /// The file's own name, as the person sees it.
    pub name: String,
    pub media_type: String,
    /// Its size when it was attached; zero for a folder.
    pub bytes: u64,
    /// Where it is on the app's computer.
    pub path: String,
    /// Which of the project's records it is, by the contract's key; `None` for an upload.
    pub record: Option<String>,
}

/// How a host's agent reaches a file on the app's computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// It reads the file at its path: the agent runs where the app does, or shares its folders.
    Path,
    /// It has no way to receive a file.
    Nowhere,
}

/// How a host's agent is given an image it takes as one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageBy {
    /// The image itself, in base64, inside the message.
    Data,
    /// Its path, which the host reads and shows its model.
    Path,
}

/// What a host's agent takes in a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Takes {
    pub image_by: ImageBy,
    /// The media types it takes as images; none when it takes no image.
    pub image_types: Vec<String>,
    /// The largest image it takes, counted as the base64 text that carries it; `None` when the
    /// host states no limit.
    pub image_bytes: Option<u64>,
    pub reach: Reach,
}

/// How one attachment goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    /// In the message, as an image the agent sees.
    Image,
    /// By its path, which the agent reads.
    Path,
}

impl Delivery {
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Path => "path",
        }
    }
}

/// Why an attachment cannot go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// It is larger than the limit the person set, in bytes.
    PersonLimit(u64),
    /// It is gone from where it was kept.
    Missing,
    /// The agent cannot read files on the app's computer and its host offers no other way.
    Unreachable,
}

impl Refusal {
    /// The contract's key for it.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::PersonLimit(_) => "personLimit",
            Self::Missing => "missing",
            Self::Unreachable => "unreachable",
        }
    }

    /// The limit it names, for a limit the person set.
    #[must_use]
    pub fn limit(self) -> Option<u64> {
        match self {
            Self::PersonLimit(limit) => Some(limit),
            Self::Missing | Self::Unreachable => None,
        }
    }

    /// In words for a log or an agent.
    #[must_use]
    pub fn describe(self, name: &str) -> String {
        match self {
            Self::PersonLimit(limit) => {
                format!("{name} is larger than the {limit}-byte limit set for attachments")
            }
            Self::Missing => format!("{name} is no longer where it was kept"),
            Self::Unreachable => format!(
                "{name} cannot reach this agent: it reads no files on the app's computer, and its host offers no other way to receive one"
            ),
        }
    }
}

/// The length of the base64 text that carries `bytes` bytes.
#[must_use]
pub fn base64_len(bytes: u64) -> u64 {
    bytes.div_ceil(3).saturating_mul(4)
}

/// Whether an attachment `bytes` long is within the person's limit, when they set one.
///
/// # Errors
/// The limit it is past.
pub fn within(bytes: u64, person_limit: Option<u64>) -> Result<(), Refusal> {
    match person_limit {
        Some(limit) if bytes > limit => Err(Refusal::PersonLimit(limit)),
        _ => Ok(()),
    }
}

/// How `a` goes to an agent that takes `takes`, with the person's own limit. An image the host
/// takes as one, within its limit, goes as an image; anything else, an image past that limit
/// included, goes by its path to an agent that reads paths.
///
/// # Errors
/// Past the person's limit, or for an agent that cannot be reached at all.
pub fn deliver(
    a: &Attachment,
    takes: &Takes,
    person_limit: Option<u64>,
) -> Result<Delivery, Refusal> {
    within(a.bytes, person_limit)?;
    let as_image = a.kind == Kind::Upload
        && takes
            .image_types
            .iter()
            .any(|t| t.eq_ignore_ascii_case(&a.media_type))
        && takes
            .image_bytes
            .is_none_or(|max| base64_len(a.bytes) <= max);
    if as_image {
        return Ok(Delivery::Image);
    }
    match takes.reach {
        Reach::Path => Ok(Delivery::Path),
        Reach::Nowhere => Err(Refusal::Unreachable),
    }
}

/// One attachment of a message on its way, with how it goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Going {
    pub attachment: Attachment,
    pub delivery: Delivery,
    /// An image itself in base64, for a host that takes images inside the message; `None` for
    /// one that reads them from their path.
    pub data: Option<String>,
}

/// A message as it goes to the agent: the person's words, and what it carries.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outgoing {
    pub text: String,
    pub attachments: Vec<Going>,
}

impl Outgoing {
    /// Words alone.
    #[must_use]
    pub fn text(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            attachments: Vec::new(),
        }
    }

    /// The same message with every image going by its path instead, for an agent that turns out
    /// to take no image inside a message.
    #[must_use]
    pub fn by_path(mut self) -> Self {
        for g in &mut self.attachments {
            if g.delivery == Delivery::Image {
                g.delivery = Delivery::Path;
                g.data = None;
            }
        }
        self
    }

    /// The images it carries as images.
    pub fn images(&self) -> impl Iterator<Item = &Going> {
        self.attachments
            .iter()
            .filter(|g| g.delivery == Delivery::Image)
    }

    /// What the agent reads: the person's words, then every attachment by name and path, so an
    /// agent finds each file it is given, an image it sees included.
    #[must_use]
    pub fn words(&self) -> String {
        if self.attachments.is_empty() {
            return self.text.clone();
        }
        let mut out = self.text.trim_end().to_owned();
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        out.push_str("Attached:");
        for g in &self.attachments {
            let a = &g.attachment;
            let what = match (a.kind, g.delivery) {
                (_, Delivery::Image) => "image, shown in this message".to_owned(),
                (Kind::Record, Delivery::Path) => {
                    format!("the project's {}", a.record.as_deref().unwrap_or("record"))
                }
                (Kind::Upload, Delivery::Path) => "file".to_owned(),
            };
            put!(out, "\n- {} ({what}): {}", a.name, a.path);
        }
        out
    }
}

/// A name for a file kept on disk: the person's own name with anything that could step out of
/// its folder or trouble a file system taken out. Never empty.
#[must_use]
pub fn file_name(given: &str) -> String {
    let last = given.rsplit(['/', '\\']).next().unwrap_or("");
    let kept: String = last
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let kept = kept.trim().trim_start_matches('.').trim().to_owned();
    if kept.is_empty() {
        "attachment".to_owned()
    } else {
        kept
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn upload(media: &str, bytes: u64) -> Attachment {
        Attachment {
            id: "a1".into(),
            kind: Kind::Upload,
            name: "shot.png".into(),
            media_type: media.into(),
            bytes,
            path: "/app/attachments/s/a1/shot.png".into(),
            record: None,
        }
    }

    fn takes(limit: Option<u64>, reach: Reach) -> Takes {
        Takes {
            image_by: ImageBy::Data,
            image_types: vec!["image/png".into(), "image/jpeg".into()],
            image_bytes: limit,
            reach,
        }
    }

    #[test]
    fn an_image_the_host_takes_goes_as_an_image_and_one_past_its_limit_goes_by_path() {
        let host = takes(Some(4_000), Reach::Path);
        assert_eq!(
            deliver(&upload("image/png", 3_000), &host, None),
            Ok(Delivery::Image)
        );
        // 3,001 bytes take 4,004 characters of base64: past the host's limit.
        assert_eq!(
            deliver(&upload("image/png", 3_001), &host, None),
            Ok(Delivery::Path)
        );
        assert_eq!(
            deliver(&upload("image/heic", 10), &host, None),
            Ok(Delivery::Path)
        );
        assert_eq!(
            deliver(&upload("image/png", 10), &takes(None, Reach::Path), None),
            Ok(Delivery::Image)
        );
    }

    #[test]
    fn a_limit_the_person_set_is_applied_and_named() {
        let refused = deliver(
            &upload("text/plain", 2_048),
            &takes(None, Reach::Path),
            Some(1_024),
        );
        assert_eq!(refused, Err(Refusal::PersonLimit(1_024)));
        assert_eq!(refused.unwrap_err().limit(), Some(1_024));
        assert!(refused
            .unwrap_err()
            .describe("notes.txt")
            .contains("1024-byte limit"));
        assert_eq!(
            deliver(
                &upload("text/plain", 1_024),
                &takes(None, Reach::Path),
                Some(1_024)
            ),
            Ok(Delivery::Path)
        );
    }

    #[test]
    fn an_agent_that_reads_no_paths_takes_only_images_and_refuses_the_rest_plainly() {
        let remote = takes(Some(4_000), Reach::Nowhere);
        assert_eq!(
            deliver(&upload("image/png", 30), &remote, None),
            Ok(Delivery::Image)
        );
        assert_eq!(
            deliver(&upload("image/png", 9_000), &remote, None),
            Err(Refusal::Unreachable)
        );
        assert_eq!(
            deliver(&upload("application/pdf", 30), &remote, None),
            Err(Refusal::Unreachable)
        );
    }

    #[test]
    fn a_record_always_goes_by_its_path() {
        let mut receipt = upload("image/png", 10);
        receipt.kind = Kind::Record;
        assert_eq!(
            deliver(&receipt, &takes(None, Reach::Path), None),
            Ok(Delivery::Path)
        );
    }

    #[test]
    fn the_agent_reads_every_attachment_by_name_and_path() {
        let message = Outgoing {
            text: "Look at these".into(),
            attachments: vec![
                Going {
                    attachment: upload("image/png", 10),
                    delivery: Delivery::Image,
                    data: None,
                },
                Going {
                    attachment: Attachment {
                        kind: Kind::Record,
                        name: "27-files.md".into(),
                        path: "/p/.nightshift/receipts/27-files.md".into(),
                        record: Some("receipt".into()),
                        ..upload("text/markdown", 10)
                    },
                    delivery: Delivery::Path,
                    data: None,
                },
            ],
        };
        let words = message.words();
        assert!(words.starts_with("Look at these\n\nAttached:"));
        assert!(words
            .contains("- shot.png (image, shown in this message): /app/attachments/s/a1/shot.png"));
        assert!(words.contains(
            "- 27-files.md (the project's receipt): /p/.nightshift/receipts/27-files.md"
        ));
        assert_eq!(message.images().count(), 1);
        assert_eq!(Outgoing::text("hi").words(), "hi");
    }

    #[test]
    fn a_kept_name_cannot_leave_its_folder() {
        assert_eq!(file_name("../../etc/passwd"), "passwd");
        assert_eq!(file_name("C:\\Users\\me\\shot.png"), "shot.png");
        assert_eq!(file_name(".."), "attachment");
        assert_eq!(file_name(".env"), "env");
        assert_eq!(file_name("a:b?.txt"), "a_b_.txt");
        assert_eq!(file_name("خطة.md"), "خطة.md");
    }
}
