//! What lies inside the ignored folders of a worktree that have the name of build output: files a
//! person or an agent may have written there or keeps there, and repositories with work of their
//! own. Git says nothing of either, and they would go with the folder.

use crate::system::fs;
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use nightshift_domain::made_again::{
    filled, is_a_result, is_hashed, is_marked, is_named_so, is_secret, keeps_all, may_be_kept,
    stands_as_a_tools, Filled,
};

use crate::checkout::git::GIT_FOLDER;
use crate::project::state_dir::is_plain_file;

/// How long the ignored folders of one worktree may take to look through. What is not seen by then
/// keeps the worktree.
pub const TIME: Duration = Duration::from_secs(60);
/// How long after a package was installed a file of it may have been written: longer means somebody
/// else wrote it there.
const INSTALLING: Duration = Duration::from_secs(60);

const NODE_PACKAGE: &str = "package.json";
const VENV: &str = "pyvenv.cfg";
const EGG: &str = "EGG-INFO";
const CARGO: &str = ".fingerprint";
const CARGO_OWN: [&str; 3] = [CARGO, "deps", "incremental"];
const CMAKE_OWN: &str = "CMakeFiles";
/// The folder of a package manager's links to the commands of its packages.
const PACKAGES_COMMANDS: &str = ".bin";
const NODE_MODULES: &str = "node_modules";
/// Where pnpm keeps the packages themselves.
const PNPM: &str = ".pnpm";

/// Whether two plain files read the same.
pub(crate) fn reads_same(a: &Path, b: &Path) -> bool {
    let size = |p: &Path| is_plain_file(p).then(|| fs::metadata(p).ok().map(|m| m.len()))?;
    size(a).is_some()
        && size(a) == size(b)
        && matches!((fs::read(a), fs::read(b)), (Ok(a), Ok(b)) if a == b)
}

/// What is known of a folder being looked through.
#[derive(Clone)]
struct Inside {
    filled: Filled,
    /// The names of the folders between the one that was listed and this one, in lower case.
    up: Vec<String>,
    /// Inside one installed package, and when it was installed.
    installed: Option<SystemTime>,
    /// A compiler keeps this folder for itself, under names only it makes.
    tools: bool,
    /// Everything here is kept on purpose.
    kept: bool,
    /// Nothing says that a tool made the folder, so everything here may be somebody's.
    unclear: bool,
}

impl Inside {
    /// Whether the folder `name` in this one is a tool's own, such as `.cache` beside the packages.
    fn is_tools_beside(&self, name: &str) -> bool {
        // No package has a name with a dot in front, and nobody writes there.
        name == ".cache"
            || self.filled == Filled::Packages
                && self.installed.is_none()
                && name.starts_with('.')
                && name != PNPM
    }

    /// What is known of the folder `name` in this one, `cargo` when Cargo keeps this one.
    fn beneath(&self, name: &str, cargo: bool) -> Self {
        let mut next = self.clone();
        next.kept |= keeps_all(name);
        next.tools |= name == CMAKE_OWN
            || is_hashed(name)
            || cargo && CARGO_OWN.contains(&name)
            || self.filled == Filled::Packages && name == PACKAGES_COMMANDS;
        if name == NODE_MODULES {
            (next.filled, next.installed) = (Filled::Packages, None);
        } else if self.installed.is_none() {
            // A tool's own folder inside another's, such as the cache in `node_modules`.
            next.filled = match filled(name) {
                Some(inner) if inner != Filled::Output => inner,
                // Beside the packages, such as `.cache` or `.vitest-cache`.
                _ if self.is_tools_beside(name) => Filled::Cache,
                _ => self.filled,
            };
        }
        // What other tools keep there under a name of their own is theirs.
        next.unclear &=
            matches!(filled(name), None | Some(Filled::Output)) && !self.is_tools_beside(name);
        next.up.push(name.to_ascii_lowercase());
        next
    }
}

/// What is known of a worktree beside what Git says of it, by path in the worktree.
#[derive(Debug, Clone, Default)]
pub struct Known {
    /// Files that were copied in from the owner's checkout.
    pub copies: Vec<String>,
    /// Files in folders with the name of build output that its agent wrote with a tool for files.
    pub edits: HashSet<String>,
    /// Files and folders the project says it makes again, without a slash at the end.
    pub again: Vec<String>,
    /// Its worker was told that the folder goes whole, so no ignored file keeps it.
    pub whole: bool,
}

impl Known {
    /// Whether the project makes `path` again: it is one of those it lists, or inside one.
    #[must_use]
    pub fn makes_again(&self, path: &str) -> bool {
        let path = path.trim_end_matches('/');
        self.again.iter().any(|listed| {
            path.strip_prefix(listed.as_str())
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        })
    }
}

/// The names in the folder `dir`; none when it cannot be read.
fn names_in(dir: &Path) -> impl Iterator<Item = String> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
}

/// Whether the folder `entry` of the worktree `folder`, which has the name of build output, is a
/// tool's: one of the tool's own name, or by where it stands or what the tool left in it.
#[must_use]
pub fn is_a_tools(folder: &Path, entry: &str) -> bool {
    let entry = entry.trim_end_matches('/');
    let (above, name) = entry.rsplit_once('/').unwrap_or(("", entry));
    filled(name) == Some(Filled::Cache)
        || stands_as_a_tools(above.is_empty(), names_in(&folder.join(above)))
        || is_marked(names_in(&folder.join(entry)))
}

/// One worktree whose ignored folders are looked through.
pub struct Ignored<'a> {
    folder: &'a Path,
    /// The owner's checkout, where the same file may be too.
    checkout: &'a Path,
    known: &'a Known,
    until: Instant,
    /// Reports and results in a build's output are kept too.
    results: bool,
    committed: OnceCell<HashMap<String, Vec<PathBuf>>>,
}

/// Whether the repository `dir` holds only commits that its remotes have, and no change or ignored
/// file beside them.
fn is_only_a_clone(dir: &Path) -> bool {
    let top = crate::checkout::git::toplevel(dir).and_then(|top| fs::resolved(top).ok());
    if top.is_none() || top != fs::resolved(dir).ok() {
        return false;
    }
    let own = crate::checkout::git::text(
        dir,
        &[
            "rev-list",
            "--count",
            "--all",
            "--reflog",
            "HEAD",
            "--not",
            "--remotes",
        ],
    );
    let changed = crate::checkout::git::text(
        dir,
        &[
            "--no-optional-locks",
            "status",
            "--porcelain",
            "--untracked-files=all",
            "--ignored=matching",
        ],
    );
    matches!((own, changed), (Ok(own), Ok(changed)) if own.trim() == "0" && changed.is_empty())
}

fn time_of(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).ok()?.modified().ok()
}

/// When the last package was installed into the Python environment `dir`.
fn environment_filled(dir: &Path) -> Option<SystemTime> {
    let folders = |dir: PathBuf| {
        fs::read_dir(dir)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .map(|e| e.path())
            .collect::<Vec<_>>()
    };
    let mut homes = vec![dir.join("Lib")];
    homes.extend(folders(dir.join("lib")));
    homes
        .into_iter()
        .flat_map(|home| folders(home.join("site-packages")))
        .filter(|p| p.extension().is_some_and(|x| x == "dist-info"))
        .filter_map(|p| time_of(&p))
        .chain(time_of(&dir.join(VENV)))
        .max()
}

impl<'a> Ignored<'a> {
    #[must_use]
    pub fn new(folder: &'a Path, checkout: &'a Path, known: &'a Known, time: Duration) -> Self {
        Self {
            folder,
            checkout,
            known,
            until: crate::system::clock::instant() + time,
            results: false,
            committed: OnceCell::new(),
        }
    }

    /// Keeps the reports and the results in a build's output as well.
    #[must_use]
    pub const fn with_results(mut self) -> Self {
        self.results = true;
        self
    }

    /// The files in the ignored folder `entry` that may be somebody's, and the repositories in it
    /// that hold work of their own, by their path in the worktree; the folder itself when nothing
    /// says that a tool made it and it holds anything that is nowhere else. Links are never followed.
    ///
    /// # Errors
    /// A folder cannot be read, or the time ran out.
    pub fn kept_in(&self, entry: &str) -> Result<Vec<String>, String> {
        let entry = entry.trim_end_matches('/');
        let name = entry.rsplit('/').next().unwrap_or(entry);
        let top = Inside {
            filled: filled(name).unwrap_or(Filled::Output),
            up: Vec::new(),
            installed: None,
            tools: false,
            kept: false,
            unclear: !is_a_tools(self.folder, entry),
        };
        let unclear = top.unclear;
        let mut out = Vec::new();
        let mut open = vec![(entry.to_owned(), top)];
        while let Some((dir, inside)) = open.pop() {
            self.look(&dir, &inside, &mut open, &mut out)
                .map_err(|why| format!("{dir} could not be looked through: {why}"))?;
        }
        // A folder that holds a secret is named file by file, so nobody adds it whole.
        if unclear && !out.is_empty() && !out.iter().any(|file| is_secret(file)) {
            return Ok(vec![format!("{entry}/")]);
        }
        out.sort();
        Ok(out)
    }

    /// The names of the folders and of the files in `at`, without the links.
    fn names_in(&self, at: &Path) -> Result<(Vec<String>, Vec<String>), String> {
        let (mut folders, mut files) = (Vec::new(), Vec::new());
        for item in fs::read_dir(at).map_err(|e| e.to_string())? {
            if crate::system::clock::instant() > self.until {
                return Err("it holds too much to look through in time".to_owned());
            }
            let item = item.map_err(|e| e.to_string())?;
            let name = item.file_name().to_string_lossy().into_owned();
            let kind = item.file_type().map_err(|e| e.to_string())?;
            if kind.is_dir() {
                folders.push(name);
            } else if !kind.is_symlink() {
                files.push(name);
            }
        }
        Ok((folders, files))
    }

    fn look(
        &self,
        dir: &str,
        inside: &Inside,
        open: &mut Vec<(String, Inside)>,
        out: &mut Vec<String>,
    ) -> Result<(), String> {
        let at = self.folder.join(dir);
        let (folders, files) = self.names_in(&at)?;
        let has = |all: &[String], name: &str| all.iter().any(|n| n == name);
        let bare = has(&files, "HEAD") && has(&folders, "objects") && has(&folders, "refs");
        if bare || has(&files, GIT_FOLDER) || has(&folders, GIT_FOLDER) {
            if bare || !is_only_a_clone(&at) {
                out.push(format!("{dir}/"));
            }
            return Ok(());
        }
        let here = Self::place(&at, inside, (&folders, &files));
        for name in files {
            let path = format!("{dir}/{name}");
            if self.is_somebodys(&path, &name, &here) {
                out.push(path);
            }
        }
        let cargo = has(&folders, CARGO);
        for name in folders {
            let next = here.beneath(&name, cargo);
            open.push((format!("{dir}/{name}"), next));
        }
        Ok(())
    }

    /// What is known of the folder `at` once its own entries were read: whether it is an installed
    /// package.
    fn place(at: &Path, inside: &Inside, (folders, files): (&[String], &[String])) -> Inside {
        let mut here = inside.clone();
        if here.filled != Filled::Packages || here.installed.is_some() {
            return here;
        }
        let has = |all: &[String], name: &str| all.iter().any(|n| n == name);
        here.installed = if has(files, VENV) {
            environment_filled(at)
        } else if has(files, NODE_PACKAGE) && !here.up.is_empty() {
            // Package managers give files the time they were packed or first fetched, so the folder
            // itself says when it was put there.
            let made = fs::metadata(at).and_then(|m| m.created()).ok();
            made.max(time_of(&at.join(NODE_PACKAGE)))
        } else if has(folders, EGG) {
            time_of(&at.join(EGG))
        } else {
            None
        };
        here
    }

    /// Whether the file `path`, called `name`, may be a person's or an agent's and is nowhere else.
    fn is_somebodys(&self, path: &str, name: &str, here: &Inside) -> bool {
        let at = self.folder.join(path);
        let nowhere_else =
            || !reads_same(&at, &self.checkout.join(path)) && !self.is_committed(&at, name);
        if self.known.edits.contains(path) {
            return nowhere_else();
        }
        if is_named_so(name) {
            return false;
        }
        if here.unclear {
            return nowhere_else();
        }
        if here.tools {
            return false;
        }
        // Packages of their own have readmes, certificates and scripts; loose files among them not.
        let within = if here.installed.is_some() {
            Filled::Output
        } else {
            here.filled
        };
        let result = self.results && within == Filled::Output && here.installed.is_none();
        let kept = here.kept
            || may_be_kept(name, within, &here.up)
            || result && is_a_result(name, &here.up);
        if !kept {
            return false;
        }
        if let Some(installed) = here.installed {
            let later = time_of(&at).is_none_or(|t| {
                t.duration_since(installed)
                    .is_ok_and(|after| after > INSTALLING)
            });
            if !later {
                return false;
            }
        }
        nowhere_else()
    }

    /// Whether a file of the worktree's commit, or one copied into it, has the same name and reads
    /// the same: builds copy such files into their output.
    fn is_committed(&self, at: &Path, name: &str) -> bool {
        let all = self.committed.get_or_init(|| {
            let said =
                crate::checkout::git::text(self.folder, &["ls-files", "-z"]).unwrap_or_default();
            let mut all: HashMap<String, Vec<PathBuf>> = HashMap::new();
            let copies = self.known.copies.iter().map(String::as_str);
            let paths: HashSet<&str> = said.split_terminator('\0').chain(copies).collect();
            for path in paths {
                let name = path.rsplit('/').next().unwrap_or(path);
                all.entry(name.to_owned())
                    .or_default()
                    .push(self.folder.join(path));
            }
            all
        });
        all.get(name)
            .is_some_and(|same| same.iter().any(|other| reads_same(at, other)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Bench(PathBuf);

    impl Drop for Bench {
        fn drop(&mut self) {
            if let Err(e) = fs::remove_dir_all(&self.0) {
                eprintln!("{} was not removed: {e}", self.0.display());
            }
        }
    }

    fn run(dir: &Path, args: &[&str]) -> String {
        let mut all = vec!["-c", "user.name=B", "-c", "user.email=b@example.com"];
        all.extend(args);
        crate::checkout::git::text(dir, &all)
            .expect("git answers")
            .trim()
            .to_owned()
    }

    impl Bench {
        fn new(name: &str) -> Self {
            let root =
                std::env::temp_dir().join(format!("ns-ignored-{name}-{}", std::process::id()));
            for dir in ["wt", "own"] {
                fs::create_dir_all(root.join(dir)).expect("made");
            }
            run(&root.join("wt"), &["init", "-q", "-b", "main"]);
            Self(root)
        }

        fn put(&self, path: &str, text: &str) -> PathBuf {
            let file = self.0.join(path);
            fs::create_dir_all(file.parent().expect("a folder")).expect("made");
            fs::write(&file, text).expect("written");
            file
        }

        fn kept(&self, entry: &str) -> Vec<String> {
            let (wt, own) = (self.0.join("wt"), self.0.join("own"));
            Ignored::new(&wt, &own, &Known::default(), TIME)
                .kept_in(entry)
                .expect("looked through")
        }
    }

    #[test]
    fn what_tools_fill_goes_and_what_somebody_put_there_is_named() {
        let b = Bench::new("tools");
        for file in [
            "build/CMakeFiles/app.dir/notes.txt",
            "build/app.bin",
            "build/reports/lint.txt",
            "target/debug/.fingerprint/x/y",
            "target/debug/deps/app.d",
            "target/debug/build/ssl-0123456789abcdef/out/README.md",
            "node_modules/left/package.json",
            "node_modules/left/README.md",
            "node_modules/left/test/server.pem",
            "node_modules/@scope/right/package.json",
            "node_modules/@scope/right/.env",
            "node_modules/.cache/babel/cache.db",
            ".venv/pyvenv.cfg",
            ".venv/lib/python3.13/site-packages/certifi/cacert.pem",
            ".pytest_cache/README.md",
        ] {
            b.put(&format!("wt/{file}"), "made");
        }
        for entry in [
            "build/",
            "target/",
            "node_modules/",
            ".venv/",
            ".pytest_cache/",
        ] {
            assert_eq!(b.kept(entry), Vec::<String>::new(), "{entry}");
        }
        for file in [
            "build/.env.production",
            "build/a/b/notes.md",
            "dist/app.sqlite",
            "coverage/evidence/run.bin",
            "target/debug/plan.docx",
            "node_modules/notes.md",
            ".venv/../.next/server.key",
        ] {
            let path = file.replace(".venv/../", "");
            b.put(&format!("wt/{path}"), "mine");
            let entry = path.split('/').next().expect("a folder");
            assert_eq!(b.kept(entry), [path.as_str()]);
            fs::remove_file(b.0.join("wt").join(&path)).expect("removed");
        }
    }

    #[test]
    fn a_file_added_to_a_package_later_is_somebodys() {
        let b = Bench::new("later");
        b.put("wt/node_modules/left/package.json", "{}");
        b.put("wt/node_modules/left/README.md", "theirs");
        let notes = b.put("wt/node_modules/left/notes.md", "mine");
        fs::File::options()
            .write(true)
            .open(notes)
            .and_then(|f| f.set_modified(SystemTime::now() + INSTALLING * 2))
            .expect("written a while after");
        assert_eq!(b.kept("node_modules/"), ["node_modules/left/notes.md"]);
    }

    #[test]
    fn a_copy_of_a_committed_file_or_of_the_owners_is_not_the_only_one() {
        let b = Bench::new("copies");
        b.put("wt/docs/guide.md", "guide");
        run(&b.0.join("wt"), &["add", "."]);
        b.put("wt/dist/guide.md", "guide");
        b.put("wt/dist/.env", "A=1");
        b.put("own/dist/.env", "A=1");
        assert_eq!(b.kept("dist/"), Vec::<String>::new());
        b.put("wt/dist/guide.md", "guide, and more");
        b.put("own/dist/.env", "A=2");
        assert_eq!(b.kept("dist/"), ["dist/.env", "dist/guide.md"]);
    }

    #[test]
    fn a_repository_goes_only_while_its_remote_has_all_of_it() {
        let b = Bench::new("nested");
        let origin = b.0.join("origin");
        fs::create_dir_all(&origin).expect("made");
        run(&origin, &["init", "-q", "-b", "main"]);
        run(&origin, &["commit", "-q", "--allow-empty", "-m", "theirs"]);
        let sdk = b.0.join("wt/target/sdk");
        let (from, to) = (origin.display().to_string(), sdk.display().to_string());
        run(&b.0, &["clone", "-q", &from, &to]);
        assert_eq!(b.kept("target/"), Vec::<String>::new());
        b.put("wt/target/sdk/new.rs", "mine");
        assert_eq!(b.kept("target/"), ["target/sdk/"]);
        run(&sdk, &["add", "."]);
        run(&sdk, &["commit", "-q", "-m", "mine"]);
        assert_eq!(b.kept("target/"), ["target/sdk/"]);
        // Taken back, only its own log still names the commit.
        run(&sdk, &["reset", "-q", "--hard", "HEAD~1"]);
        assert_eq!(b.kept("target/"), ["target/sdk/"]);
    }

    #[test]
    fn a_folder_too_large_for_the_time_is_not_taken_as_seen() {
        let b = Bench::new("slow");
        b.put("wt/build/app", "x");
        let (wt, own) = (b.0.join("wt"), b.0.join("own"));
        let none = Known::default();
        let said = Ignored::new(&wt, &own, &none, Duration::ZERO).kept_in("build/");
        assert!(said.is_err_and(|why| why.contains("too much")), "not seen");
    }

    #[test]
    fn a_folder_among_the_sources_is_somebodys_whatever_it_is_called() {
        let b = Bench::new("place");
        for file in [
            "src/index.js",
            "src/build/plan.js",
            "web/package.json",
            "web/dist/main.js",
            "lib/target/CACHEDIR.TAG",
            "lib/target/debug/app",
            "sub/node_modules/.vite/deps/a.js",
            "sub/coverage/.DS_Store",
        ] {
            b.put(&format!("wt/{file}"), "x");
        }
        assert_eq!(b.kept("src/build/"), ["src/build/"]);
        for made in [
            "web/dist/",
            "lib/target/",
            "sub/node_modules/",
            "sub/coverage/",
        ] {
            assert_eq!(b.kept(made), Vec::<String>::new(), "{made}");
        }
        // The owner's checkout has the same file, so this is not the only one.
        b.put("own/src/build/plan.js", "x");
        assert_eq!(b.kept("src/build/"), Vec::<String>::new());
        // A folder with a secret in it is never named whole.
        b.put("wt/src/build/more.js", "x");
        b.put("wt/src/build/.env", "A=1");
        assert_eq!(
            b.kept("src/build/"),
            ["src/build/.env", "src/build/more.js"]
        );
    }

    #[test]
    fn what_the_agent_wrote_itself_is_kept_in_a_tools_folder_too() {
        let b = Bench::new("edited");
        for file in ["build/app.js", "build/mine.js"] {
            b.put(&format!("wt/{file}"), "x");
        }
        let known = Known {
            edits: HashSet::from(["build/mine.js".to_owned()]),
            ..Known::default()
        };
        let (wt, own) = (b.0.join("wt"), b.0.join("own"));
        let within = Ignored::new(&wt, &own, &known, TIME);
        assert_eq!(
            within.kept_in("build/").expect("looked through"),
            ["build/mine.js"]
        );
    }
}
