//! Taking files that should not be in Git out of it: what the agent is told, and which offer
//! follows from whether any commit that holds them was pushed, or the index holds them alone.

/// What an agent of this conversation is told as it starts.
pub const INSTRUCTIONS: &str = "This conversation takes named files out of Git with the person. Follow Nightshift's page for taking files out of Git. Ask before any change, never rewrite a commit that was pushed, and never push.";

/// The conversation's title, and the button that starts it.
pub const TITLE: &str = "Take them out of Git";

/// What the agent may offer, once it knows whether any commit that holds the files was pushed,
/// and whether the index holds them when no commit does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Offer {
    /// No commit holds the files, and the index does not hold them either.
    Nothing,
    /// The index holds the files, and no commit does: they can leave the index only.
    Index,
    /// Every commit that holds them is still only on this computer: they can leave Git and those
    /// commits.
    Rewrite,
    /// A commit that holds them was pushed: they can leave Git from now on, and the copies already
    /// pushed stay in the history.
    FromNowOn,
}

impl Offer {
    /// The offer its contract key names.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Nothing => "nothing",
            Self::Index => "index",
            Self::Rewrite => "rewrite",
            Self::FromNowOn => "from-now-on",
        }
    }
}

/// The offer when `holding` commits hold the files, `pushed` of them were pushed, and `in_index`
/// is whether the index holds any of the files.
#[must_use]
pub fn offer(holding: usize, pushed: usize, in_index: bool) -> Offer {
    if holding == 0 {
        if in_index {
            Offer::Index
        } else {
            Offer::Nothing
        }
    } else if pushed == 0 {
        Offer::Rewrite
    } else {
        Offer::FromNowOn
    }
}

/// The first message of the conversation, naming `files` in `repository`.
#[must_use]
pub fn request(files: &[String], repository: &str) -> String {
    let listed = files
        .iter()
        .map(|path| format!("- {path}"))
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        "Take these files out of Git. The repository is {repository}. Pass that folder as --repository.\n{listed}\n\nRead and follow Nightshift's page for taking files out of Git (the features list names it out-of-git; the page is skills/nightshift/references/setup/out-of-git.md in the Nightshift plugin). Use the files array from ns untrack --held --json: those are the names Git uses from the repository top. Find out from the remote as it is now whether any commit that holds them was pushed. Show the files and the commits you would change, and wait for a yes. Do nothing if the person says no."
    )
}

#[cfg(test)]
mod tests {
    use super::{offer, request, Offer};

    #[test]
    fn a_pushed_commit_leaves_only_taking_the_files_out_from_now_on() {
        assert_eq!(offer(0, 0, false), Offer::Nothing);
        assert_eq!(offer(0, 0, true), Offer::Index);
        assert_eq!(offer(2, 0, false), Offer::Rewrite);
        assert_eq!(offer(2, 0, true), Offer::Rewrite);
        assert_eq!(offer(2, 1, false), Offer::FromNowOn);
        assert_eq!(offer(1, 1, true), Offer::FromNowOn);
    }

    #[test]
    fn the_first_message_names_the_files_and_the_repository() {
        let said = request(
            &["receipts/one.md".to_owned(), "notes.env".to_owned()],
            "/tmp/harbor",
        );
        assert!(said.contains("/tmp/harbor"));
        assert!(said.contains("receipts/one.md"));
        assert!(said.contains("notes.env"));
        assert!(said.contains("out-of-git.md"));
        assert!(said.contains("files array"));
    }
}
