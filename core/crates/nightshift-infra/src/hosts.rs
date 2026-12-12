//! The hosts Nightshift runs under, from the descriptors the plugin ships in `hosts/<host>.conf`,
//! compiled in. A descriptor's data fields are read as text, never run.

use std::fmt::Write as _;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Every descriptor the plugin ships, by host name, in name order.
const DESCRIPTORS: &[(&str, &str)] = &[
    (
        "antigravity",
        include_str!("../../../../plugins/nightshift/hosts/antigravity.conf"),
    ),
    (
        "claude",
        include_str!("../../../../plugins/nightshift/hosts/claude.conf"),
    ),
    (
        "codex",
        include_str!("../../../../plugins/nightshift/hosts/codex.conf"),
    ),
    (
        "cursor",
        include_str!("../../../../plugins/nightshift/hosts/cursor.conf"),
    ),
];

/// Every host with a descriptor, in name order.
#[must_use]
pub fn names() -> Vec<&'static str> {
    DESCRIPTORS.iter().map(|(name, _)| *name).collect()
}

/// Whether the plugin ships a descriptor for `name`.
#[must_use]
pub fn known(name: &str) -> bool {
    DESCRIPTORS.iter().any(|(n, _)| *n == name)
}

/// A descriptor's `NS_HOST_<FIELD>` value: the first assignment, single-quoted or one plain word;
/// empty when the descriptor does not set it; `None` for a host with no descriptor.
#[must_use]
pub fn field(host: &str, name: &str) -> Option<String> {
    let (_, source) = DESCRIPTORS.iter().find(|(n, _)| *n == host)?;
    let prefix = format!("NS_HOST_{name}=");
    for line in source.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let Some(value) = line.strip_prefix(&prefix) else {
            continue;
        };
        if let Some(quoted) = value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')) {
            return Some(quoted.to_owned());
        }
        if value.contains('\'') || value.contains(char::is_whitespace) {
            return Some(String::new());
        }
        return Some(value.to_owned());
    }
    Some(String::new())
}

/// The full path of `bin` on `PATH`, as `command -v` finds it; on Windows also as `bin` with each
/// extension `PATHEXT` names (`claude.exe`, an npm `codex.cmd`).
#[must_use]
pub fn on_path(bin: &str) -> Option<PathBuf> {
    if bin.is_empty() {
        return None;
    }
    if bin.contains(['/', '\\']) {
        let path = PathBuf::from(bin);
        return is_executable(&path).then_some(path);
    }
    let names: Vec<String> = std::iter::once(bin.to_owned())
        .chain(
            windows_extensions()
                .into_iter()
                .map(|ext| format!("{bin}{ext}")),
        )
        .collect();
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths).find_map(|dir| {
            names
                .iter()
                .map(|name| dir.join(name))
                .find(|p| is_executable(p))
        })
    })
}

/// The extensions Windows runs a bare program name with, from `PATHEXT`; none elsewhere.
fn windows_extensions() -> Vec<String> {
    if !cfg!(windows) {
        return Vec::new();
    }
    std::env::var("PATHEXT")
        .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_owned())
        .split(';')
        .filter(|e| !e.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.is_file()
}

/// How long a probe may run before it is ended, so a CLI waiting on the network cannot hold the
/// list: `NS_HOSTS_PROBE_SECONDS`, 10 by default.
fn probe_limit() -> Duration {
    let seconds = std::env::var("NS_HOSTS_PROBE_SECONDS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(10);
    Duration::from_secs(seconds)
}

/// What a probe prints, with no prompt and stdin closed; its errors too, interleaved as written,
/// when `merge` is set.
#[must_use]
pub fn probe(bin: &str, args: &str, merge: bool) -> String {
    let file = std::env::temp_dir().join(format!(
        "ns-hosts-{}-{}",
        std::process::id(),
        PROBES.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    ));
    let Ok(out) = std::fs::File::create(&file) else {
        return String::new();
    };
    let err = if merge {
        out.try_clone().map_or_else(|_| Stdio::null(), Stdio::from)
    } else {
        Stdio::null()
    };
    let mut command = Command::new(bin);
    command
        .args(args.split_whitespace())
        .stdin(Stdio::null())
        .stdout(Stdio::from(out))
        .stderr(err);
    if let Ok(mut child) = command.spawn() {
        let started = Instant::now();
        let limit = probe_limit();
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if started.elapsed() < limit => {
                    std::thread::sleep(Duration::from_millis(100));
                }
                _ => {
                    if let Err(e) = child.kill() {
                        if e.kind() != std::io::ErrorKind::InvalidInput {
                            eprintln!("ns: the probe {bin} was not stopped: {e}");
                        }
                    }
                    if let Err(e) = child.wait() {
                        eprintln!("ns: the probe {bin} was not reaped: {e}");
                    }
                    break;
                }
            }
        }
    }
    let mut text = Vec::new();
    if let Ok(mut f) = std::fs::File::open(&file) {
        if let Err(e) = f.read_to_end(&mut text) {
            eprintln!(
                "ns: the output of {bin} was not read from {}: {e}",
                file.display()
            );
        }
    }
    if let Err(e) = crate::write::drop_path(&file) {
        eprintln!(
            "ns: the probe output {} was not removed: {e}",
            file.display()
        );
    }
    String::from_utf8_lossy(&text).into_owned()
}

static PROBES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The version a `--version` probe printed: the first word that starts with a digit on its first
/// line with text, else that whole line.
#[must_use]
pub fn version_token(text: &str) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or_default();
    line.split_whitespace()
        .find(|w| w.starts_with(|c: char| c.is_ascii_digit()))
        .unwrap_or(line)
        .to_owned()
}

/// `yes`, `no` or `unknown`, from what a sign-in probe printed.
#[must_use]
pub fn signed_in(text: &str, probed: bool) -> &'static str {
    if !probed {
        return "unknown";
    }
    let text = text.replace('\r', "");
    let lower = text.to_lowercase();
    let logged_in = |value: &str| {
        text.match_indices("\"loggedIn\"").any(|(at, key)| {
            let rest = text[at + key.len()..].trim_start();
            rest.strip_prefix(':')
                .is_some_and(|r| r.trim_start().starts_with(value))
        })
    };
    if lower.contains("not logged in") || lower.contains("not signed in") || logged_in("false") {
        "no"
    } else if lower.contains("logged in") || logged_in("true") {
        "yes"
    } else {
        "unknown"
    }
}

/// A model or worker name Nightshift accepts: ASCII letters, digits and `._:+-` (brackets, `=`
/// and commas aside), not starting with `-`, at most 120 characters.
#[must_use]
pub fn worker_name_ok(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 120
        && !name.starts_with('-')
        && name
            .chars()
            .filter(|c| !matches!(c, '[' | ']' | '=' | ','))
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | ':' | '+' | '-'))
}

/// The models a model-list probe printed, one per line as `<id>\t<label>` or `<id> - <label>`,
/// each once, with `default` after the one the CLI marks so. `model default` when there is none.
#[must_use]
pub fn models(text: &str) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        let pair = line.split_once('\t').or_else(|| line.split_once(" - "));
        let Some((id, label)) = pair else { continue };
        if !worker_name_ok(id) || seen.iter().any(|s| s == id) {
            continue;
        }
        seen.push(id.to_owned());
        out.push(if label.contains("(default)") {
            format!("model {id} default")
        } else {
            format!("model {id}")
        });
    }
    if out.is_empty() {
        out.push("model default".to_owned());
    }
    out
}

/// One host's block, as `ns hosts` prints it.
#[must_use]
pub fn report(host: &str) -> String {
    let get = |name| field(host, name).unwrap_or_default();
    let (bin, version_args, auth_args, model_args) = (
        get("BIN"),
        get("VERSION_ARGS"),
        get("AUTH_ARGS"),
        get("MODELS_ARGS"),
    );
    let mut out = format!("host {host}\ncli {bin}\n");
    if on_path(&bin).is_none() {
        out.push_str("installed not installed\nversion\nsigned-in\nmodel\n");
        return out;
    }
    out.push_str("installed yes\n");
    let version = version_token(&probe(&bin, &version_args, true));
    if version.is_empty() {
        out.push_str(
            "version
",
        );
    } else {
        put!(out, "version {version}\n");
    }
    let probed = !auth_args.is_empty();
    let auth = if probed {
        probe(&bin, &auth_args, true)
    } else {
        String::new()
    };
    put!(out, "signed-in {}\n", signed_in(&auth, probed));
    let listed = if model_args.is_empty() {
        vec!["model default".to_owned()]
    } else {
        models(&probe(&bin, &model_args, false))
    };
    for line in listed {
        out.push_str(&line);
        out.push('\n');
    }
    out
}

fn env_set(host: &str) -> bool {
    field(host, "DETECT_ENV")
        .unwrap_or_default()
        .split_whitespace()
        .any(|name| std::env::var_os(name).is_some_and(|v| !v.is_empty()))
}

/// Whether the environment names `host`, and no host that masks it.
#[must_use]
pub fn env_names(host: &str) -> bool {
    let masked = field(host, "DETECT_MASKED_BY").unwrap_or_default();
    !masked.split_whitespace().any(env_set) && env_set(host)
}

/// The host whose plugin directory holds the copy at `root`, or `any`.
#[must_use]
pub fn installing_host(root: &std::path::Path) -> String {
    let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let home = crate::paths::home().map(|h| std::fs::canonicalize(&h).unwrap_or(h));
    if let Some(home) = home {
        for name in names() {
            let Some(base) = field(name, "PLUGIN_DIR").filter(|b| !b.is_empty()) else {
                continue;
            };
            if root.starts_with(home.join(base)) {
                return name.to_owned();
            }
        }
    }
    "any".to_owned()
}

/// The refusal a state-changing verb prints from a copy installed for another host: the copy and
/// its host, then where the right copy is.
#[must_use]
pub fn ownership_refusal(root: &std::path::Path, host: &str) -> String {
    let owner = installing_host(root);
    let shown = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let repair = if host == "unknown" {
        "repair Run this from a checkout, or from the copy installed for the host this session is. Set NIGHTSHIFT_HOST to match the installed copy if the host is not detected.".to_owned()
    } else {
        format!(
            "repair Use the copy installed for {host}, under the user profile's {} directory.",
            field(host, "PLUGIN_DIR").unwrap_or_default()
        )
    };
    format!("refuse ownership this copy was installed for {owner} ({}); this session is {host}\n{repair}\n", shown.display())
}

/// The host this process runs under: `NIGHTSHIFT_HOST` when set, else the one host the
/// environment names, the copy's installing host breaking a tie, then a host that wins
/// detection. Never from searching.
#[must_use]
pub fn env_host() -> String {
    if let Some(h) = std::env::var("NIGHTSHIFT_HOST")
        .ok()
        .filter(|h| !h.is_empty())
    {
        return h;
    }
    let named: Vec<&str> = names().into_iter().filter(|h| env_names(h)).collect();
    match named.as_slice() {
        [] => return "unknown".to_owned(),
        [one] => return (*one).to_owned(),
        _ => {}
    }
    let owner = crate::plugin::root().map_or_else(|| "any".to_owned(), |r| installing_host(&r));
    named
        .iter()
        .find(|h| **h == owner)
        .or_else(|| {
            named
                .iter()
                .find(|h| field(h, "DETECT_WINS").as_deref() == Some("1"))
        })
        .or(named.first())
        .map(|h| (*h).to_owned())
        .unwrap_or_default()
}
