//! The plugin copy each host has installed now: where its plugin cache keeps Nightshift, and
//! whether that copy can run a watchman. A watchman whose script is gone is replaced from here.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::hosts;

/// Whether `root` holds a copy that can run `host`'s watchman.
#[must_use]
pub fn usable(root: &Path, host: &str) -> bool {
    if !root.is_dir() {
        return false;
    }
    let script = if host == "windows" {
        root.join("runtime/windows/watchman.ps1")
    } else if hosts::known(host) {
        root.join("runtime").join(host).join("watchman.sh")
    } else {
        return false;
    };
    script.is_file()
        && ["lib/lib.sh", "lib/policy-emit.jq", "lib/rules-read.awk"]
            .iter()
            .all(|f| root.join(f).is_file())
}

/// A folder as its physical path, else as given.
fn canonical(dir: &Path) -> PathBuf {
    if dir.is_dir() {
        if let Ok(p) = fs::canonicalize(dir) {
            return p;
        }
    }
    dir.to_path_buf()
}

fn mtime(path: &Path) -> u64 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs())
}

/// The newest of `candidates` that is usable, the later one winning a tie.
fn newest(candidates: impl Iterator<Item = PathBuf>, host: &str) -> Option<PathBuf> {
    let mut best: Option<(u64, PathBuf)> = None;
    for dir in candidates {
        if !dir.is_dir() || !usable(&dir, host) {
            continue;
        }
        let m = mtime(&dir);
        if best.as_ref().is_none_or(|(b, _)| m >= *b) {
            best = Some((m, dir));
        }
    }
    best.map(|(_, d)| canonical(&d))
}

/// The children of `dir`, in name order.
fn children(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(dir)
        .map(|e| e.filter_map(Result::ok).map(|e| e.path()).collect())
        .unwrap_or_default();
    out.sort();
    out
}

/// The install paths Claude Code records for Nightshift, in file order.
fn claude_paths(file: &Path) -> Vec<PathBuf> {
    let Some(doc) = fs::read_to_string(file)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
    else {
        return Vec::new();
    };
    let Some(plugins) = doc.get("plugins").and_then(serde_json::Value::as_object) else {
        return Vec::new();
    };
    plugins
        .iter()
        .filter(|(k, _)| k.starts_with("nightshift@"))
        .flat_map(|(_, v)| match v {
            serde_json::Value::Array(rows) => rows.clone(),
            other => vec![other.clone()],
        })
        .filter_map(|row| {
            row.get("installPath")
                .and_then(serde_json::Value::as_str)
                .filter(|p| !p.is_empty())
                .map(PathBuf::from)
        })
        .collect()
}

/// The marketplaces Codex has Nightshift enabled from, in file order.
fn codex_markets(config: &Path) -> Vec<String> {
    let Ok(text) = fs::read_to_string(config) else {
        return Vec::new();
    };
    let (mut out, mut market, mut enabled) = (Vec::new(), String::new(), false);
    let close = |market: &str, enabled: bool, out: &mut Vec<String>| {
        if !market.is_empty() && enabled {
            out.push(market.to_owned());
        }
    };
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("[plugins.\"nightshift@") {
            close(&market, enabled, &mut out);
            rest.find("\"]")
                .map_or(rest, |at| &rest[..at])
                .clone_into(&mut market);
            enabled = true;
            continue;
        }
        if line.starts_with('[') {
            close(&market, enabled, &mut out);
            market.clear();
            continue;
        }
        let off = line
            .trim()
            .strip_prefix("enabled")
            .and_then(|r| r.trim_start().strip_prefix('='))
            .is_some_and(|r| r.trim() == "false");
        if !market.is_empty() && off {
            enabled = false;
        }
    }
    close(&market, enabled, &mut out);
    out
}

/// Every Nightshift manifest under `base`: the plugin roots that hold one.
fn cursor_roots(base: &Path) -> Vec<PathBuf> {
    let Ok(out) = Command::new("find")
        .arg(base)
        .args([
            "-name",
            "plugin.json",
            "(",
            "-path",
            "*/.claude-plugin/plugin.json",
            "-o",
        ])
        .args(["-path", "*/.cursor-plugin/plugin.json", "-o"])
        .args(["-path", "*/.codex-plugin/plugin.json", ")"])
        .output()
    else {
        return Vec::new();
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|m| !m.is_empty())
        .filter(|m| {
            let name = fs::read_to_string(m).ok().and_then(|t| {
                t.lines().find_map(|line| {
                    let rest = line
                        .trim_start()
                        .strip_prefix("\"name\"")?
                        .trim_start()
                        .strip_prefix(':')?
                        .trim_start()
                        .strip_prefix('"')?;
                    Some(rest[..rest.find('"')?].to_owned())
                })
            });
            name.as_deref() == Some("nightshift")
        })
        .filter_map(|m| Path::new(m).parent()?.parent().map(Path::to_path_buf))
        .collect()
}

/// The copy `host` has installed now, under the user's home; `None` when there is none.
#[must_use]
pub fn current(host: &str) -> Option<PathBuf> {
    let home = std::env::var_os("HOME").filter(|h| !h.is_empty())?;
    let home = Path::new(&home);
    let env_dir = |name: &str| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    match host {
        "claude" => {
            let root = env_dir("CLAUDE_CODE_PLUGIN_CACHE_DIR")
                .unwrap_or_else(|| home.join(".claude/plugins"));
            claude_paths(&root.join("installed_plugins.json"))
                .into_iter()
                .rfind(|p| usable(p, host))
                .map(|p| canonical(&p))
        }
        "codex" => {
            let root = env_dir("CODEX_HOME").unwrap_or_else(|| home.join(".codex"));
            codex_markets(&root.join("config.toml"))
                .iter()
                .filter_map(|market| {
                    let parent = root.join("plugins/cache").join(market).join("nightshift");
                    newest(children(&parent).into_iter(), host)
                })
                .next_back()
        }
        "cursor" => ["cache", "local"].iter().find_map(|kind| {
            let base = home.join(".cursor/plugins").join(kind);
            base.is_dir()
                .then(|| newest(cursor_roots(&base).into_iter(), host))
                .flatten()
        }),
        "antigravity" => {
            let dir = hosts::field(host, "PLUGIN_DIR")?;
            let p = home.join(dir).join("nightshift");
            (p.is_dir() && usable(&p, host)).then(|| canonical(&p))
        }
        _ => None,
    }
}

/// The command that starts `host`'s watchman on `project`, through `root`'s `ns` when given.
#[must_use]
pub fn watchman_start_command(host: &str, project: &Path, root: Option<&Path>) -> String {
    let bin = root
        .map(|r| r.join("runtime/ns"))
        .filter(|b| b.is_file())
        .map_or_else(|| "ns".to_owned(), |b| b.display().to_string());
    format!(
        "{bin} start-watchman --host {host} --project {}",
        project.display()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codex_markets_skip_a_disabled_one() {
        let dir = std::env::temp_dir().join(format!("ns-installs-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("a folder");
        let config = dir.join("config.toml");
        fs::write(
            &config,
            "[plugins.\"nightshift@a\"]\nenabled = true\n[plugins.\"nightshift@b\"]\n  enabled = false\n[other]\n[plugins.\"nightshift@c\"]\n",
        )
        .expect("written");
        assert_eq!(codex_markets(&config), vec!["a", "c"]);
        fs::remove_dir_all(&dir).expect("removed");
    }
}
