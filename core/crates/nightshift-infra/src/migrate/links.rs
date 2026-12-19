//! Keeping links whole across a migration: where each moved record landed, and every Markdown
//! link that pointed at its old place.

use nightshift_domain::migrate::carried;

use super::{
    before, fs, inside_of, io, is_md, kind, walk, BTreeSet, Change, Links, Mode, Moves, Path, Plan,
    Record, StateKind,
};

impl Plan<'_> {
    /// Every path in the state directory once the moves of `map` are made, folders above each
    /// one included, and the Markdown files whose links are checked. `map` holds each move as
    /// `(where it is before the first move, where it ends)`.
    pub(super) fn landed(&self, map: &Moves) -> (BTreeSet<String>, Vec<String>) {
        let mut after: BTreeSet<String> = BTreeSet::new();
        let mut files: Vec<String> = Vec::new();
        walk(&self.ns, &self.ns, &mut |rel, is_file| {
            let now = carried(map, rel);
            let mut p = now.as_str();
            after.insert(p.to_owned());
            while let Some(cut) = p.rfind('/') {
                p = &p[..cut];
                after.insert(p.to_owned());
            }
            if is_file && is_md(rel) && !nightshift_domain::naming::is_kept_original(rel) {
                files.push(rel.to_owned());
            }
        });
        files.sort_unstable_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
        (after, files)
    }

    /// The folders a Markdown file now at `now`, found at `rel`, was ever read from: `dir` first,
    /// then its own folder, then the folder of each earlier path of the key it lies in.
    pub(super) fn old_dirs(&self, rel: &str, now: &str, dir: &str) -> Vec<String> {
        let mut olds = vec![dir.to_owned()];
        let own = rel.rsplit_once('/').map_or("", |(d, _)| d).to_owned();
        if own != dir {
            olds.push(own);
        }
        for key in self.keys() {
            let Some(inside) = self.cur(&key).and_then(|cur| inside_of(now, &cur)) else {
                continue;
            };
            for p in self.paths(&key) {
                if p.is_empty() || p.contains('*') {
                    continue;
                }
                let full = format!("{p}{inside}");
                let d = full.rsplit_once('/').map_or("", |(d, _)| d).to_owned();
                if !olds.contains(&d) {
                    olds.push(d);
                }
            }
        }
        olds
    }

    /// The Markdown files with a link that would not resolve once the moves of `map` are made,
    /// and old paths written as plain text in the punch list, the parking lot and the snag log:
    /// `link` and `path` records, or with `rewrite`, once the moves are made, each file written
    /// again. `map` holds each move as `(where it is before the first move, where it ends)`.
    pub(super) fn links(
        &self,
        map: &Moves,
        rewrite: bool,
        out: &mut Vec<Record>,
    ) -> io::Result<()> {
        let behind = kind(self.site.workspace()) != StateKind::Current;
        let mut carry = self.carry();
        carry.extend(map.iter().cloned());
        let (after, files) = if rewrite {
            self.landed(&[])
        } else {
            self.landed(map)
        };
        let root = self.ns.clone();
        let exists = |p: &str| {
            if p.is_empty() {
                return true;
            }
            if p == ".." || p.starts_with("../") {
                return root.join(p).exists();
            }
            after.contains(p)
        };
        for rel in files {
            self.file_links(&rel, (map, &carry), (rewrite, behind), &exists, out)?;
        }
        Ok(())
    }

    /// The links of one Markdown file at `rel`, checked as [`Plan::links`] says: its records
    /// added to `out`, or with `rewrite` the file written again. `behind` says the workspace is
    /// not yet in the current layout.
    pub(super) fn file_links(
        &self,
        rel: &str,
        (map, carry): (&Moves, &Moves),
        (rewrite, behind): (bool, bool),
        exists: &dyn Fn(&str) -> bool,
        out: &mut Vec<Record>,
    ) -> io::Result<()> {
        let path = self.abs(rel);
        if fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink()) {
            return Ok(());
        }
        let (was, now) = if rewrite {
            (before(map, rel), rel.to_owned())
        } else {
            (rel.to_owned(), carried(map, rel))
        };
        let dir = now.rsplit_once('/').map_or("", |(d, _)| d).to_owned();
        let mut olds = self.old_dirs(&was, &now, &dir);
        // A file an apply cut short already moved still has the links of its first place.
        let first = before(map, &was);
        let first_dir = first.rsplit_once('/').map_or("", |(d, _)| d).to_owned();
        if !olds.contains(&first_dir) {
            olds.push(first_dir);
        }
        let textpaths = (behind || rel != now)
            && ["punch-list", "parking-lot", "snag-log"]
                .iter()
                .any(|k| self.cur(k).as_deref() == Some(now.as_str()));
        let text = fs::read_to_string(&path).unwrap_or_default();
        let links = Links {
            exists,
            moves: carry,
            dir,
            olds,
            mode: if rewrite { Mode::Apply } else { Mode::Plan },
            textpaths,
        };
        let (written, changes) = links.run(&text);
        if rewrite {
            if written != text {
                crate::write::replace(&path, &written)?;
            }
            return Ok(());
        }
        out.extend(changes.into_iter().map(|c| match c {
            Change::Plain(a, b) => Record::Path(now.clone(), a, b),
            Change::Link(a, b) => Record::Link(now.clone(), a, b),
        }));
        Ok(())
    }

    /// A path as the plan writes it: relative to the state directory with `/` between its parts
    /// when it lies inside, else whole.
    pub(super) fn written(&self, path: &Path) -> (String, bool) {
        match path.strip_prefix(&self.ns) {
            Ok(rel) => (
                rel.components()
                    .map(|c| c.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/"),
                true,
            ),
            Err(_) => (path.display().to_string(), false),
        }
    }
}
