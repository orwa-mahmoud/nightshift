//! Messages between the owner and a running shift: one file per shift that both sides append to and
//! nobody rewrites, the owner's lines under `## Owner · <time>` and the worker's under
//! `## Agent · <time>`, the text between headings kept as written but for a line that reads as one.

use crate::system::fs::OnDisk as _;
use crate::system::fs::{self, OpenOptions};
use std::io::{self, Write as _};

use nightshift_domain::shift_records::message_text;

use crate::project::site::Site;
use crate::system::clock::{local_now, Precision};

/// Who wrote a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Author {
    Owner,
    Worker,
}

impl Author {
    /// The heading a message of this author opens with, before its time.
    #[must_use]
    pub fn heading(self) -> &'static str {
        match self {
            Self::Owner => "## Owner · ",
            Self::Worker => "## Agent · ",
        }
    }
}

/// Append one message with the local time, in a single write so a reader sees all of it or none.
///
/// # Errors
/// The layout keeps no messages file, the file is a link, or the write failed.
pub fn append(site: &Site, who: Author, text: &str) -> io::Result<()> {
    let file = site
        .path("messages")
        .ok_or_else(|| io::Error::other("this layout keeps no messages file"))?;
    if file.is_link() {
        return Err(io::Error::other(format!(
            "{} is a symlink; not writing through it",
            file.display()
        )));
    }
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let empty = fs::metadata(&file).map_or(true, |m| m.len() == 0);
    let mut out = OpenOptions::new().create(true).append(true).open(&file)?;
    if empty {
        out.write_all(b"# Messages\n")?;
    }
    let message = format!(
        "\n{}{}\n\n{}\n",
        who.heading(),
        local_now(Precision::Second),
        message_text(text)
    );
    out.write_all(message.as_bytes())
}
