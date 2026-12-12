//! The shell runtime's answers, kept as fixtures. With `NS_CONTRACT_RECORD=1` a call runs the
//! shell, and what it printed, its exit status and every file it created, changed or removed in
//! the throwaway folders it was handed are written to `tests/fixtures/shell/<test>/<n>.json`.
//! Without it the same call is answered from that file: the folders get the same changes and the
//! caller gets the same output, so no test needs the shell to run.
//!
//! A call is the `n`th one its test makes. Paths in it are written relative to the folders it
//! names (`<root0>`, `<root1>`, ...), the repository (`<repo>`) and the home folder (`<home>`), so
//! a fixture recorded on one machine answers on another.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{json, Value};

/// How a call ended: its exit status, read the way a test reads a process's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status(i32);

impl Status {
    pub fn success(self) -> bool {
        self.0 == 0
    }

    /// The exit code; `None` for a process ended by a signal, recorded as -1.
    pub fn code(self) -> Option<i32> {
        (self.0 >= 0).then_some(self.0)
    }
}

/// What a call printed and how it ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ran {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub status: Status,
}

impl Ran {
    pub fn new(stdout: Vec<u8>, stderr: Vec<u8>, code: i32) -> Self {
        Self {
            stdout,
            stderr,
            status: Status(code),
        }
    }

    pub fn code(&self) -> Option<i32> {
        self.status.code()
    }

    pub fn stdout_text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }

    pub fn stderr_text(&self) -> String {
        String::from_utf8_lossy(&self.stderr).into_owned()
    }

    pub fn success(&self) -> bool {
        self.status.success()
    }
}

thread_local! {
    static CALLS: Cell<usize> = const { Cell::new(0) };
}

fn recording() -> bool {
    std::env::var("NS_CONTRACT_RECORD").as_deref() == Ok("1")
}

fn fixture_file() -> PathBuf {
    let test = std::thread::current()
        .name()
        .unwrap_or("main")
        .replace("::", "/");
    let n = CALLS.with(|c| {
        let n = c.get();
        c.set(n + 1);
        n
    });
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/shell")
        .join(test)
        .join(format!("{n}.json"))
}

/// Where tests make their throwaway folders: the temporary folder, and the build folder for a
/// test whose folders must outlast it.
fn throwaway_bases() -> [PathBuf; 3] {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    [
        std::env::temp_dir(),
        manifest.join("../../target"),
        manifest.join("target"),
    ]
}

/// The throwaway folders a call names: each first path component under the temporary folder
/// that any argument, variable or the working folder mentions, in order of first mention.
fn roots(cmd: &Command) -> Vec<PathBuf> {
    let mut texts: Vec<String> = vec![cmd.get_program().to_string_lossy().into_owned()];
    texts.extend(cmd.get_args().map(|a| a.to_string_lossy().into_owned()));
    texts.extend(
        cmd.get_envs()
            .filter_map(|(_, v)| v.map(|v| v.to_string_lossy().into_owned())),
    );
    if let Some(dir) = cmd.get_current_dir() {
        texts.push(dir.display().to_string());
    }
    let mut temps: Vec<String> = Vec::new();
    for base in throwaway_bases() {
        temps.push(base.display().to_string());
        if let Ok(c) = fs::canonicalize(&base) {
            temps.push(c.display().to_string());
        }
    }
    let mut found: Vec<(usize, usize, PathBuf)> = Vec::new();
    for (t, text) in texts.iter().enumerate() {
        for temp in &temps {
            let base = format!("{}/", temp.trim_end_matches('/'));
            for (at, _) in text.match_indices(&base) {
                let rest = &text[at + base.len()..];
                let name: String = rest
                    .chars()
                    .take_while(|c| !matches!(c, '/' | '\'' | '"' | ' ' | '\n' | ';' | ')'))
                    .collect();
                if !name.is_empty() {
                    found.push((t, at, Path::new(temp).join(name)));
                }
            }
        }
    }
    found.sort_by_key(|(t, at, _)| (*t, *at));
    let mut out: Vec<PathBuf> = Vec::new();
    for (_, _, p) in found {
        let canon = fs::canonicalize(&p).unwrap_or(p);
        if !out.contains(&canon) {
            out.push(canon);
        }
    }
    out
}

/// The paths a fixture writes as tokens: each folder as given (`<name>`) and canonical
/// (`<name.c>`). Text is made portable by replacing the longest spelling first, and made local by
/// putting each token back as this machine spells it.
struct Tokens {
    replace: Vec<(String, String)>,
    restore: Vec<(String, String)>,
}

impl Tokens {
    fn new(roots: &[PathBuf]) -> Self {
        let mut bases: Vec<(String, PathBuf)> = Vec::new();
        for (i, root) in roots.iter().enumerate() {
            // The folder as the test spelled its base, so both spellings go back as they came.
            let given = root
                .file_name()
                .and_then(|n| {
                    throwaway_bases()
                        .into_iter()
                        .find(|b| fs::canonicalize(b).is_ok_and(|c| root.starts_with(c)))
                        .map(|b| b.join(n))
                })
                .unwrap_or_else(|| root.clone());
            bases.push((format!("root{i}"), given));
        }
        bases.push((
            "repo".into(),
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.."),
        ));
        if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
            bases.push(("home".into(), home));
        }
        let (mut replace, mut restore) = (Vec::new(), Vec::new());
        for (name, given) in bases {
            let canon = fs::canonicalize(&given).unwrap_or_else(|_| given.clone());
            let (g, c) = (normal_path(&given), canon.display().to_string());
            restore.push((format!("<{name}.c>"), c.clone()));
            restore.push((format!("<{name}>"), g.clone()));
            replace.push((c.clone(), format!("<{name}.c>")));
            if g != c {
                replace.push((g, format!("<{name}>")));
            }
        }
        replace.sort_by_key(|(path, _)| std::cmp::Reverse(path.len()));
        restore.push(("<pid>".into(), std::process::id().to_string()));
        // A longer token goes back first, so `<root1.c>` is never read as `<root1>`.
        restore.sort_by_key(|(token, _)| std::cmp::Reverse(token.len()));
        Self { replace, restore }
    }
}

/// A path without `.` or `..` steps, as given.
fn normal_path(p: &Path) -> String {
    let mut parts: Vec<String> = Vec::new();
    for c in p.components() {
        match c {
            std::path::Component::ParentDir => {
                parts.pop();
            }
            std::path::Component::CurDir => {}
            other => parts.push(other.as_os_str().to_string_lossy().into_owned()),
        }
    }
    // On Windows the drive and the root are two components, which this join spells `C:///`.
    let joined = crate::support::spelled(&parts.join("/")).replace(":///", ":/");
    joined
        .strip_prefix("//")
        .map_or(joined.clone(), |rest| format!("/{rest}"))
}

fn portable(text: &str, tokens: &Tokens) -> String {
    let text = tokens
        .replace
        .iter()
        .fold(crate::support::spelled(text), |t, (path, token)| {
            t.replace(&crate::support::spelled(path), token)
        });
    // The test process names itself as a live pid in some records; elsewhere its digits stay.
    let pid = std::process::id().to_string();
    regex::Regex::new(&format!(r"\b{pid}\b"))
        .expect("compiles")
        .replace_all(&text, "<pid>")
        .into_owned()
}

fn local(text: &str, tokens: &Tokens) -> String {
    tokens
        .restore
        .iter()
        .fold(text.to_owned(), |t, (token, path)| {
            t.replace(token.as_str(), path)
        })
}

fn bytes_value(b: &[u8], tokens: &Tokens) -> Value {
    match std::str::from_utf8(b) {
        Ok(text) => json!({ "text": portable(text, tokens) }),
        Err(_) => json!({ "hex": b.iter().fold(String::new(), |mut h, x| {
            use std::fmt::Write as _;
            write!(h, "{x:02x}").expect("a String takes any text");
            h
        }) }),
    }
}

fn value_bytes(v: &Value, tokens: &Tokens) -> Vec<u8> {
    if let Some(text) = v.get("text").and_then(Value::as_str) {
        return local(text, tokens).into_bytes();
    }
    let hex = v.get("hex").and_then(Value::as_str).unwrap_or_default();
    (0..hex.len() / 2)
        .filter_map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok())
        .collect()
}

/// A file's bytes and when it was last changed.
type Seen = (Vec<u8>, Option<std::time::SystemTime>);

/// Every file and folder under `root`, relative to it; a root that is a file is the one entry
/// `""`.
fn snapshot(root: &Path) -> (BTreeMap<String, Seen>, Vec<String>) {
    let mut files = BTreeMap::new();
    let mut dirs = Vec::new();
    let seen = |p: &Path| -> Seen {
        (
            fs::read(p).unwrap_or_default(),
            fs::metadata(p).and_then(|m| m.modified()).ok(),
        )
    };
    if fs::symlink_metadata(root).is_ok_and(|m| m.is_file()) {
        files.insert(String::new(), seen(root));
        return (files, dirs);
    }
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .display()
                .to_string();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.is_dir() {
                dirs.push(rel);
                stack.push(path);
            } else if meta.is_file() {
                files.insert(rel, seen(&path));
            }
        }
    }
    dirs.sort();
    (files, dirs)
}

/// The path a change names: the root itself for `""`.
fn under(root: &Path, rel: &str) -> PathBuf {
    if rel.is_empty() {
        root.to_path_buf()
    } else {
        root.join(rel)
    }
}

fn args_of(cmd: &Command, tokens: &Tokens) -> Vec<String> {
    let arg = |a: &std::ffi::OsStr| portable(&a.to_string_lossy(), tokens);
    let mut out = vec![arg(cmd.get_program())];
    out.extend(cmd.get_args().map(arg));
    out
}

/// Run `cmd`, or answer it from its fixture: see the module's note.
pub fn shell(cmd: &mut Command, stdin: Option<&[u8]>) -> Ran {
    crate::support::git_identity();
    let file = fixture_file();
    let roots = roots(cmd);
    let tokens = Tokens::new(&roots);
    let args = args_of(cmd, &tokens);
    if recording() {
        record(cmd, stdin, &file, &roots, &tokens, &args)
    } else {
        replay(&file, &roots, &tokens, &args)
    }
}

fn record(
    cmd: &mut Command,
    stdin: Option<&[u8]>,
    file: &Path,
    roots: &[PathBuf],
    tokens: &Tokens,
    args: &[String],
) -> Ran {
    let before: Vec<_> = roots.iter().map(|r| snapshot(r)).collect();
    cmd.stdin(if stdin.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    })
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    let mut child = cmd.spawn().expect("the shell runs");
    if let Some(input) = stdin {
        child
            .stdin
            .take()
            .expect("stdin is piped")
            .write_all(input)
            .expect("the input is written");
    }
    let out = child.wait_with_output().expect("the shell ends");
    let ran = Ran::new(out.stdout, out.stderr, out.status.code().unwrap_or(-1));
    let mut changes: Vec<Value> = Vec::new();
    for (i, root) in roots.iter().enumerate() {
        let (old_files, old_dirs) = &before[i];
        let (new_files, new_dirs) = snapshot(root);
        for d in new_dirs.iter().filter(|d| !old_dirs.contains(d)) {
            changes.push(json!({ "root": i, "dir": portable(d, tokens) }));
        }
        for (rel, (bytes, when)) in &new_files {
            let old = old_files.get(rel);
            if old.map(|o| &o.0) != Some(bytes) {
                // A write that put the file's old modification time back is part of the answer.
                let kept = old.is_some_and(|o| o.1.is_some() && o.1 == *when);
                changes.push(json!({ "root": i, "path": portable(rel, tokens), "bytes": bytes_value(bytes, tokens), "keptTime": kept }));
            }
        }
        for rel in old_files.keys().filter(|r| !new_files.contains_key(*r)) {
            changes.push(json!({ "root": i, "path": portable(rel, tokens), "removed": true }));
        }
        for d in old_dirs.iter().filter(|d| !new_dirs.contains(d)) {
            changes.push(json!({ "root": i, "dir": portable(d, tokens), "removed": true }));
        }
    }
    let doc = json!({
        "args": args,
        "stdout": bytes_value(&ran.stdout, tokens),
        "stderr": bytes_value(&ran.stderr, tokens),
        "code": ran.status.0,
        "changes": changes,
    });
    fs::create_dir_all(file.parent().expect("a fixture has a folder"))
        .expect("the fixture folder is made");
    fs::write(
        file,
        serde_json::to_string_pretty(&doc).expect("a fixture serialises") + "\n",
    )
    .expect("the fixture is written");
    ran
}

fn replay(file: &Path, roots: &[PathBuf], tokens: &Tokens, args: &[String]) -> Ran {
    let text = fs::read_to_string(file).unwrap_or_else(|_| {
        panic!("no recorded shell answer at {}; record it with NS_CONTRACT_RECORD=1 while the shell runtime is present", file.display())
    });
    let doc: Value = serde_json::from_str(&text).expect("a fixture parses");
    let recorded: Vec<String> = doc["args"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    assert_eq!(
        args,
        recorded.as_slice(),
        "this call differs from the one recorded in {}",
        file.display()
    );
    for change in doc["changes"].as_array().into_iter().flatten() {
        let index = usize::try_from(change["root"].as_u64().unwrap_or(0)).expect("a root index");
        let root = &roots[index];
        let removed = change["removed"].as_bool() == Some(true);
        if let Some(dir) = change["dir"].as_str() {
            let path = under(root, &local(dir, tokens));
            if removed {
                drop(fs::remove_dir_all(&path));
            } else {
                fs::create_dir_all(&path).expect("a recorded folder is made");
            }
            continue;
        }
        let path = under(
            root,
            &local(change["path"].as_str().unwrap_or_default(), tokens),
        );
        if removed {
            drop(fs::remove_file(&path));
            continue;
        }
        let before = fs::metadata(&path).and_then(|m| m.modified()).ok();
        fs::create_dir_all(path.parent().expect("a file has a folder"))
            .expect("its folder is made");
        fs::write(&path, value_bytes(&change["bytes"], tokens))
            .expect("a recorded file is written");
        if let (Some(when), true) = (before, change["keptTime"].as_bool() == Some(true)) {
            fs::File::options()
                .write(true)
                .open(&path)
                .and_then(|f| f.set_modified(when))
                .expect("the kept time is put back");
        }
    }
    Ran::new(
        value_bytes(&doc["stdout"], tokens),
        value_bytes(&doc["stderr"], tokens),
        i32::try_from(doc["code"].as_i64().unwrap_or(-1)).unwrap_or(-1),
    )
}
