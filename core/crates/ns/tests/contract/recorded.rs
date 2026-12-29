//! The shell runtime's recorded answers, kept as fixtures in `tests/fixtures/shell/<test>/<n>.json`:
//! what each call printed, its exit status and every file it created, changed or removed in the
//! throwaway folders it was handed. A call is answered from its file: the folders get the same
//! changes and the caller gets the same output, so no test runs the shell.
//!
//! A call is the `n`th one its test makes. Paths in it are written relative to the folders it
//! names (`<root0>`, `<root1>`, ...), the repository (`<repo>`) and the home folder (`<home>`), so
//! a fixture answers on any machine.

use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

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
    /// How many calls of each argument list a test has made, for reordering its recordings.
    static SEEN: std::cell::RefCell<std::collections::HashMap<Vec<String>, usize>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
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
fn throwaway_bases() -> [PathBuf; 4] {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    [
        std::env::temp_dir(),
        manifest.join("../../target"),
        manifest.join("target"),
        crate::support::lasting_base(),
    ]
}

/// Whether `c` ends the name of a folder in a call's text.
fn ends_a_name(c: char) -> bool {
    matches!(c, '/' | '\'' | '"' | ' ' | '\n' | ';' | ')')
}

/// Each folder right under `temp` that `text` names, with where in the text it is named. A folder on
/// the way to the repository, given as each spelling of its path in `repos`, is where the checkout
/// is and none of a test's own; one a test makes inside the repository, as in its build folder, is.
fn mentions(text: &str, temp: &str, repos: &[String]) -> Vec<(usize, PathBuf)> {
    let base = format!("{}/", temp.trim_end_matches('/'));
    let checkouts: Vec<std::ops::Range<usize>> = repos
        .iter()
        .flat_map(|repo| text.match_indices(repo.as_str()))
        .map(|(at, repo)| at..at + repo.len())
        .filter(|path| text[path.end..].chars().next().is_none_or(ends_a_name))
        .collect();
    text.match_indices(&base)
        .filter(|(at, _)| {
            !checkouts
                .iter()
                .any(|path| path.start <= *at && at + base.len() <= path.end)
        })
        .filter_map(|(at, _)| {
            let name: String = text[at + base.len()..]
                .chars()
                .take_while(|c| !ends_a_name(*c))
                .collect();
            (!name.is_empty()).then(|| (at, Path::new(temp).join(name)))
        })
        .collect()
}

/// The folder the repository is checked out in.
fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// The throwaway folders a call names: each first path component under the temporary folder
/// that any argument, variable or the working folder mentions, in order of first mention.
fn roots(cmd: &Command) -> Vec<PathBuf> {
    // Both sides as the fixtures spell paths: Windows names one folder with either separator,
    // and with or without the `\\?\` in front that canonicalizing adds.
    let spelled = crate::support::spelled;
    let mut texts: Vec<String> = vec![spelled(&cmd.get_program().to_string_lossy())];
    texts.extend(cmd.get_args().map(|a| spelled(&a.to_string_lossy())));
    texts.extend(
        cmd.get_envs()
            .filter_map(|(_, v)| v.map(|v| spelled(&v.to_string_lossy()))),
    );
    if let Some(dir) = cmd.get_current_dir() {
        texts.push(spelled(&dir.display().to_string()));
    }
    let mut temps: Vec<String> = Vec::new();
    for base in throwaway_bases() {
        temps.push(spelled(&base.display().to_string()));
        if let Ok(c) = nightshift_application::system::fs::resolved(&base) {
            temps.push(spelled(&c.display().to_string()));
        }
    }
    let repo = repository();
    let mut repos = vec![normal_path(&repo)];
    if let Ok(resolved) = nightshift_application::system::fs::resolved(&repo) {
        repos.push(spelled(&resolved.display().to_string()));
    }
    let mut found: Vec<(usize, usize, PathBuf)> = Vec::new();
    for (t, text) in texts.iter().enumerate() {
        for temp in &temps {
            found.extend(
                mentions(text, temp, &repos)
                    .into_iter()
                    .map(|(at, folder)| (t, at, folder)),
            );
        }
    }
    found.sort_by_key(|(t, at, _)| (*t, *at));
    let mut out: Vec<PathBuf> = Vec::new();
    for (_, _, p) in found {
        let canon = nightshift_application::system::fs::resolved(&p).unwrap_or(p);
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
                        .find(|b| {
                            nightshift_application::system::fs::resolved(b)
                                .is_ok_and(|c| root.parent() == Some(c.as_path()))
                        })
                        .map(|b| b.join(n))
                })
                .unwrap_or_else(|| root.clone());
            bases.push((format!("root{i}"), given));
        }
        bases.push(("repo".into(), repository()));
        if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
            bases.push(("home".into(), home));
        }
        let (mut replace, mut restore) = (Vec::new(), Vec::new());
        for (name, given) in bases {
            let canon = nightshift_application::system::fs::resolved(&given)
                .unwrap_or_else(|_| given.clone());
            let (g, c) = (normal_path(&given), canon.display().to_string());
            // Put back with `/` between folders on Windows too: a path written into JSON or shell
            // text there must not carry backslashes the text would read as escapes.
            restore.push((format!("<{name}.c>"), crate::support::spelled(&c)));
            restore.push((format!("<{name}>"), crate::support::spelled(&g)));
            replace.push((c.clone(), format!("<{name}.c>")));
            if g != c {
                replace.push((g, format!("<{name}>")));
            }
        }
        replace.sort_by_key(|(path, _)| std::cmp::Reverse(path.len()));
        restore.push(("<pid>".into(), std::process::id().to_string()));
        restore.push(("<plugin-version>".into(), plugin_version()));
        // A longer token goes back first, so `<root1.c>` is never read as `<root1>`.
        restore.sort_by_key(|(token, _)| std::cmp::Reverse(token.len()));
        Self { replace, restore }
    }
}

/// The version the plugin has now: a release moves it, and no recording depends on it.
fn plugin_version() -> String {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../plugins/nightshift/.claude-plugin/plugin.json");
    let text = fs::read_to_string(manifest).expect("the plugin's manifest");
    let manifest: Value = serde_json::from_str(&text).expect("the manifest parses");
    manifest["version"].as_str().expect("a version").to_owned()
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

/// `text` with `path` replaced by `token` wherever it stands as a whole path or the start of a
/// longer one, never where it is only the start of another name: a checkout at `/work` leaves
/// `runtime/workers.sh` as it is.
fn whole_paths(text: &str, path: &str, token: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(path) {
        let after = &rest[at + path.len()..];
        let continues = after
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
        out.push_str(&rest[..at]);
        out.push_str(if continues { path } else { token });
        rest = after;
    }
    out.push_str(rest);
    out
}

fn portable(text: &str, tokens: &Tokens) -> String {
    let text = tokens
        .replace
        .iter()
        .fold(crate::support::spelled(text), |t, (path, token)| {
            whole_paths(&t, &crate::support::spelled(path), token)
        });
    unnumbered(&text)
}

/// The text with the test process's own number as `<pid>`: some records name it as a live one.
fn unnumbered(text: &str) -> String {
    let pid = std::process::id();
    regex::Regex::new(&format!(r"\b{pid}\b"))
        .expect("compiles")
        .replace_all(text, "<pid>")
        .into_owned()
}

/// A call's arguments in the one spelling two calls are compared in. A folder and its canonical
/// path are the same where no link stands in front of it (no `/var` to `/private/var` as on
/// macOS), so the two forms of a token read as one; a drive path reads as the fixtures spell it;
/// and a number in a recorded call that happens to be this process's own reads as in the call.
fn one_spelling(args: &[String]) -> Vec<String> {
    let token = regex::Regex::new(r"<(root[0-9]+|repo|home)\.c>").expect("compiles");
    args.iter()
        .map(|x| unnumbered(&token.replace_all(&crate::support::spelled(x), "<$1>")))
        .collect()
}

fn local(text: &str, tokens: &Tokens) -> String {
    tokens
        .restore
        .iter()
        .fold(text.to_owned(), |t, (token, path)| {
            t.replace(token.as_str(), path)
        })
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

/// Answer `cmd` from its fixture: see the module's note. With `NIGHTSHIFT_RERECORD` set, a call
/// to a retired runtime script is answered by the core's own verb instead, and that answer is
/// written as the call's fixture: the way an expected answer is brought up to a change the core
/// makes on purpose, to be read in the fixture's diff before it is kept.
pub fn shell(cmd: &mut Command) -> Ran {
    shell_with_input(cmd, None)
}

/// [`shell`] for a call that reads `stdin`, such as a hook reading its event: a re-recorded call
/// is handed the same input.
pub fn shell_with_input(cmd: &mut Command, stdin: Option<&[u8]>) -> Ran {
    crate::support::git_identity();
    let file = fixture_file();
    let roots = roots(cmd);
    let tokens = Tokens::new(&roots);
    let args = args_of(cmd, &tokens);
    if std::env::var_os("NIGHTSHIFT_RERECORD").is_some() {
        if let Some(ran) = rerecord(cmd, stdin, &file, &roots, &tokens, &args) {
            return ran;
        }
    }
    if let Some(from) = std::env::var_os("NIGHTSHIFT_REORDER_FROM") {
        take_matching(Path::new(&from), &file, &args);
    }
    replay(&file, &roots, &tokens, &args)
}

/// With `NIGHTSHIFT_REORDER_FROM` naming a copy of the fixtures, the recording of this test whose
/// call is this one is written as this call's fixture: the way recordings follow a change in the
/// order a test makes its calls, such as files listed in a new order. Nothing is re-recorded.
fn take_matching(from: &Path, file: &Path, args: &[String]) {
    let Some(dir) = file.parent() else { return };
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/shell");
    let Ok(rel) = dir.strip_prefix(&base) else {
        return;
    };
    let want = one_spelling(args);
    // The k-th call with these arguments takes the k-th recording of them, in recorded order.
    let k = SEEN.with(|s| {
        let mut s = s.borrow_mut();
        let n = s.entry(want.clone()).or_insert(0);
        *n += 1;
        *n - 1
    });
    let mut files: Vec<PathBuf> = fs::read_dir(from.join(rel))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .collect();
    let number = |p: &PathBuf| {
        p.file_stem()
            .and_then(|s| s.to_string_lossy().parse::<usize>().ok())
            .unwrap_or(usize::MAX)
    };
    files.sort_by_key(number);
    let mut matched = 0;
    for path in files {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(doc) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let got: Vec<String> = doc["args"].as_array().map_or_default(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        });
        if one_spelling(&got) == want {
            if matched == k {
                fs::write(file, text).expect("the fixture is written");
                return;
            }
            matched += 1;
        }
    }
}

/// Every file and folder under `root`, with each file's bytes.
fn snapshot(root: &Path) -> (std::collections::BTreeMap<String, Vec<u8>>, Vec<String>) {
    let mut files = std::collections::BTreeMap::new();
    let mut dirs = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
        {
            let path = e.path();
            let rel = crate::support::fixture_path(path.strip_prefix(root).unwrap_or(&path));
            if rel == ".git" || rel.starts_with(".git/objects") || rel.starts_with(".git/hooks") {
                continue;
            }
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                dirs.push(rel);
                stack.push(path);
            } else {
                files.insert(rel, fs::read(&path).unwrap_or_default());
            }
        }
    }
    dirs.sort();
    (files, dirs)
}

fn bytes_value(bytes: &[u8], tokens: &Tokens) -> Value {
    match std::str::from_utf8(bytes) {
        Ok(text) => serde_json::json!({ "text": crate::support::dated(&portable(text, tokens)) }),
        Err(_) => serde_json::json!({
            "hex": bytes.iter().fold(String::new(), |mut s, b| {
                use std::fmt::Write as _;
                write!(s, "{b:02x}").expect("a string takes text");
                s
            })
        }),
    }
}

/// The core's verb, with the script call's arguments, environment and folder: a runtime script's
/// own verb, and `ns hook` for the plugin's hook script, run as the plugin it ships in.
fn native_call(cmd: &Command) -> Option<Command> {
    let mut given = cmd.get_args();
    let script = given.next()?.to_string_lossy().into_owned();
    let mut native = Command::new(env!("CARGO_BIN_EXE_ns"));
    if let Some(plugin) = script.strip_suffix("/hooks/run.sh") {
        native.arg("hook").env("NIGHTSHIFT_PLUGIN_ROOT", plugin);
    } else {
        let verb = script
            .strip_suffix(".sh")?
            .rsplit_once("/runtime/")?
            .1
            .to_owned();
        native
            .arg(&verb)
            .env("NIGHTSHIFT_PLUGIN_ROOT", crate::support::plugin_root());
    }
    native.args(given);
    for (k, v) in cmd.get_envs() {
        match v {
            Some(v) => native.env(k, v),
            None => native.env_remove(k),
        };
    }
    if let Some(dir) = cmd.get_current_dir() {
        native.current_dir(dir);
    }
    if !cmd.get_envs().any(|(k, _)| k == std::ffi::OsStr::new("TZ")) {
        native.env("TZ", crate::support::RECORDED_ZONE);
    }
    Some(native)
}

/// What changed under `root` since `before`: new folders, new or rewritten files, then removals.
fn root_changes(
    i: usize,
    before: &(std::collections::BTreeMap<String, Vec<u8>>, Vec<String>),
    root: &Path,
    tokens: &Tokens,
) -> Vec<Value> {
    let mut changes = Vec::new();
    let (old_files, old_dirs) = before;
    let (new_files, new_dirs) = snapshot(root);
    for d in new_dirs.iter().filter(|d| !old_dirs.contains(d)) {
        changes.push(
            serde_json::json!({ "root": i, "dir": crate::support::dated(&portable(d, tokens)) }),
        );
    }
    for (path, bytes) in &new_files {
        if old_files.get(path) != Some(bytes) {
            changes.push(serde_json::json!({
                "root": i,
                "path": crate::support::dated(&portable(path, tokens)),
                "bytes": bytes_value(bytes, tokens),
            }));
        }
    }
    for path in old_files.keys().filter(|p| !new_files.contains_key(*p)) {
        changes.push(serde_json::json!({
            "root": i, "path": portable(path, tokens), "removed": true
        }));
    }
    for d in old_dirs.iter().filter(|d| !new_dirs.contains(d)) {
        changes.push(serde_json::json!({
            "root": i, "dir": portable(d, tokens), "removed": true
        }));
    }
    changes
}

/// Run the core's verb in place of the runtime script `cmd` names, record what it printed and
/// every change it made under the call's folders as the fixture `file`, and answer with it.
fn rerecord(
    cmd: &Command,
    stdin: Option<&[u8]>,
    file: &Path,
    roots: &[PathBuf],
    tokens: &Tokens,
    args: &[String],
) -> Option<Ran> {
    use std::io::Write as _;
    let mut native = native_call(cmd)?;
    let before: Vec<_> = roots.iter().map(|r| snapshot(r)).collect();
    let mut child = native
        .stdin(if stdin.is_some() {
            std::process::Stdio::piped()
        } else {
            std::process::Stdio::null()
        })
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("the core runs");
    if let Some(input) = stdin {
        child
            .stdin
            .take()
            .expect("stdin is piped")
            .write_all(input)
            .expect("the input is written");
    }
    let out = child.wait_with_output().expect("the core ends");
    for root in roots {
        crate::support::wait_stop_settled(root);
    }
    let mut changes = Vec::new();
    for (i, root) in roots.iter().enumerate() {
        changes.extend(root_changes(i, &before[i], root, tokens));
    }
    let doc = serde_json::json!({
        "args": args,
        "stdout": bytes_value(&out.stdout, tokens),
        "stderr": bytes_value(&out.stderr, tokens),
        "code": out.status.code().unwrap_or(-1),
        "changes": changes,
    });
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir).expect("the fixture folder is made");
    }
    let text = serde_json::to_string_pretty(&doc).expect("a fixture serializes") + "\n";
    fs::write(file, text).expect("the fixture is written");
    Some(Ran::new(
        out.stdout,
        out.stderr,
        out.status.code().unwrap_or(-1),
    ))
}

fn replay(file: &Path, roots: &[PathBuf], tokens: &Tokens, args: &[String]) -> Ran {
    let text = fs::read_to_string(file).unwrap_or_else(|_| {
        panic!(
            "no recorded shell answer at {}: a new call needs its expected answer written there",
            file.display()
        )
    });
    let doc: Value = serde_json::from_str(&text).expect("a fixture parses");
    let recorded: Vec<String> = doc["args"].as_array().map_or_default(|a| {
        a.iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect()
    });
    assert_eq!(
        one_spelling(args),
        one_spelling(&recorded),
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

/// The folders right under `temp` a call's `text` names, for a repository checked out at `repo`.
fn named(text: &str, temp: &str, repo: &str) -> Vec<PathBuf> {
    mentions(text, temp, &[repo.to_owned()])
        .into_iter()
        .map(|(_, folder)| folder)
        .collect()
}

#[test]
fn a_checkout_under_the_temporary_folder_is_not_taken_for_a_tests_folder() {
    let fixture = [PathBuf::from("/t/ns-contract-1")];
    for repo in [
        "/t/clone/nightshift",
        "/t/with space/nightshift",
        "/t/nightshift",
    ] {
        let call = format!("bash {repo}/plugins/start.sh --project /t/ns-contract-1");
        assert_eq!(named(&call, "/t", repo), fixture, "{repo}");
    }
    // Beside a checkout whose name it only begins with, a folder is a test's own.
    assert_eq!(
        named("/t/nightshift-1/a", "/t", "/t/nightshift"),
        [PathBuf::from("/t/nightshift-1")]
    );
}

#[test]
fn a_folder_a_test_makes_in_the_build_folder_stays_its_own() {
    let repo = "/t/clone/nightshift";
    let built = format!("{repo}/core/target");
    let call = format!("{built}/ns-made/file");
    assert_eq!(
        named(&call, &built, repo),
        [Path::new(&built).join("ns-made")]
    );
    assert_eq!(named(&call, "/t", repo), Vec::<PathBuf>::new());
}
