//! The revisions a Reviewer or a Judge reads: whose work it is, the checkout it is read in, and the
//! commit and files it held when the reading began.

const FIELD: &str = "read=";
const FOLDER: &str = "folder=";

/// One checkout as it stands: its last commit, and the tree of every file in it, changes that are
/// not committed and new files included.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Revision {
    pub commit: String,
    pub tree: String,
}

impl Revision {
    /// Whether both hold the same files, whoever committed them since.
    #[must_use]
    pub fn same_files(&self, other: &Self) -> bool {
        !self.tree.is_empty() && self.tree == other.tree
    }

    /// The commit, short enough to read.
    #[must_use]
    pub fn short(&self) -> String {
        self.commit.chars().take(7).collect()
    }
}

/// One checkout a reader borrows. It belongs to `owner`, who alone may change or remove it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    /// The shift or agent whose work it is.
    pub owner: String,
    /// The repository's name in a workspace; empty for a project's only one.
    pub repository: String,
    pub path: String,
    pub branch: String,
    pub revision: Revision,
}

/// The record of a reader that works in `folder` and reads `reads`.
#[must_use]
pub fn render(folder: &str, reads: &[Read]) -> String {
    reads
        .iter()
        .fold(format!("{FOLDER}{folder}\n"), |mut out, r| {
            let cells = [
                &r.owner,
                &r.repository,
                &r.path,
                &r.branch,
                &r.revision.commit,
                &r.revision.tree,
            ];
            out.push_str(FIELD);
            out.push_str(&cells.map(String::as_str).join("\t"));
            out.push('\n');
            out
        })
}

/// The folder and the checkouts a reader's record names; a line that is not whole is no checkout.
#[must_use]
pub fn parse(record: &str) -> (String, Vec<Read>) {
    let folder = record.lines().find_map(|l| l.strip_prefix(FOLDER));
    let reads = record
        .lines()
        .filter_map(|l| l.strip_prefix(FIELD))
        .filter_map(|l| {
            let cells: Vec<&str> = l.split('\t').collect();
            let [owner, repository, path, branch, commit, tree] = cells.as_slice() else {
                return None;
            };
            Some(Read {
                owner: (*owner).to_owned(),
                repository: (*repository).to_owned(),
                path: (*path).to_owned(),
                branch: (*branch).to_owned(),
                revision: Revision {
                    commit: (*commit).to_owned(),
                    tree: (*tree).to_owned(),
                },
            })
        })
        .collect();
    (folder.unwrap_or_default().to_owned(), reads)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_gives_back_what_the_reader_borrowed() {
        let reads = vec![
            Read {
                owner: "night-builder-aa11".into(),
                repository: "api".into(),
                path: "/w/a b/api".into(),
                branch: "x".into(),
                revision: Revision {
                    commit: "c1".into(),
                    tree: "t1".into(),
                },
            },
            Read {
                owner: "night".into(),
                repository: String::new(),
                path: "/w".into(),
                branch: String::new(),
                revision: Revision::default(),
            },
        ];
        assert_eq!(
            parse(&render("/w/a b", &reads)),
            ("/w/a b".into(), reads.clone())
        );
        assert_eq!(parse("folder=/w\nread=cut\tshort\n").1, Vec::new());
    }

    #[test]
    fn a_commit_of_the_files_already_read_is_the_same_work() {
        let at = |commit: &str, tree: &str| Revision {
            commit: commit.into(),
            tree: tree.into(),
        };
        assert!(at("a", "t").same_files(&at("b", "t")));
        assert!(!at("a", "t").same_files(&at("a", "u")));
        assert!(!at("a", "").same_files(&at("a", "")));
    }
}
