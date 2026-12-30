//! A host replaces its plugin while a shift runs, and the new copy names a core that is not on the
//! computer: the watchman brings that core and goes over to the new copy, and while it cannot, it
//! keeps trying and tells the owner once.

#![cfg(unix)]

use std::fs;
use std::path::PathBuf;

use nightshift_domain::digest::sha256_hex;

use crate::support::{copy_tree, native_watchman, plugin_root, Fixture, WatchCall};

const RULES: &str =
    include_str!("../../../../../plugins/nightshift/config/nightshift-rules-template.json");
const NEW: &str = "99.0.0";
const NO_CORE: &str = "the core it needs could not be installed";
const HOSTS: [&str; 4] = ["claude", "codex", "cursor", "antigravity"];

/// The core of the new release: it names its version, and keeps what it was run with.
const CORE: &str = "#!/bin/sh\n[ \"$1\" != version ] || { echo 99.0.0; exit; }\necho \"$NIGHTSHIFT_PLUGIN_ROOT $*\" >> \"$HOME/new-core\"\n";

/// A shift worked in `host`, whose plugin was replaced by one at version [`NEW`].
struct Updated {
    f: Fixture,
    host: &'static str,
}

impl Updated {
    fn new(host: &'static str) -> Self {
        let f = Fixture::new(&format!("plugin-update-{host}"));
        f.file("state-version", "5\n");
        f.file("rules.json", RULES);
        f.file("runtime/work-mode", "artifact\n");
        f.file(
            "shifts/night/punch-list.md",
            "# Punch List — night\n\n## Items\n\n- [ ] **1. Fix it.** <!-- id: aa11 -->\n",
        );
        f.file("shifts/night/runtime/.shift-armed", "");
        f.file(
            "shifts/night/runtime/.shift-session",
            &format!("s1\n\n\n\n{host}\n"),
        );
        let u = Self { f, host };
        fs::create_dir_all(u.f.project.join(".nightshift/shifts/night/inbox")).expect("an inbox");
        let copy = u.copy();
        copy_tree(&plugin_root(), &copy, &|_| false);
        crate::support::write_record(copy.join("runtime/core-locations"), "bin/ns\n")
            .expect("no core beside it");
        let platform =
            nightshift_application::installed::core_release::platform().expect("a known platform");
        crate::support::write_record(
            copy.join("runtime/core-release.tsv"),
            format!(
                "version\t{NEW}\nsource\tfile:///nowhere/{{version}}\nasset\t{platform}\tns-new\t{}\n",
                sha256_hex(CORE.as_bytes())
            ),
        )
        .expect("the release it names");
        match host {
            "claude" => crate::support::write_record(
                u.home(".claude/plugins/installed_plugins.json"),
                serde_json::json!({ "plugins": { "nightshift@nightshift": [{ "installPath": copy }] } })
                    .to_string(),
            )
            .expect("Claude Code's record"),
            "codex" => crate::support::write_record(
                u.home(".codex/config.toml"),
                "[plugins.\"nightshift@nightshift\"]\nenabled = true\n",
            )
            .expect("Codex's record"),
            _ => {}
        }
        fs::create_dir_all(u.home("release/99.0.0")).expect("the release's folder");
        u
    }

    fn home(&self, rel: &str) -> PathBuf {
        self.f.project.join("home").join(rel)
    }

    /// Where the host keeps the new copy.
    fn copy(&self) -> PathBuf {
        self.home(match self.host {
            "claude" => ".claude/plugins/cache/nightshift/nightshift/new",
            "codex" => ".codex/plugins/cache/nightshift/nightshift/new",
            "cursor" => ".cursor/plugins/cache/nightshift/nightshift/new",
            _ => ".gemini/config/plugins/nightshift",
        })
    }

    fn publish(&self, core: &str) {
        crate::support::write_record(self.home("release/99.0.0/ns-new"), core)
            .expect("the core is published");
    }

    /// `looks` of the watchman the old copy started, which the update has removed. Its exit code.
    fn watch(&self, looks: &str) -> i32 {
        let mirror = format!("file://{}", self.home("release/{version}").display());
        let text = |path: PathBuf| path.display().to_string();
        let env = [
            ("HOME", text(self.home(""))),
            ("CODEX_HOME", text(self.home(".codex"))),
            ("CLAUDE_CONFIG_DIR", text(self.home(".claude"))),
            ("XDG_DATA_HOME", text(self.home("data"))),
            ("NIGHTSHIFT_CORE_MIRROR", mirror),
            ("NIGHTSHIFT_PLUGIN_ROOT", text(self.home("old-copy"))),
            ("NIGHTSHIFT_WATCH_AGENT", "false".to_owned()),
        ]
        .map(|(k, v)| (k.to_owned(), v));
        let call = WatchCall {
            host: self.host,
            args: &["--shift", "night", "--max-wakes", looks],
            env: &env,
        };
        native_watchman(&self.f, &call).2
    }

    fn log(&self) -> String {
        crate::support::read_record(
            self.f
                .project
                .join(".nightshift/shifts/night/runtime/shift-log.md"),
        )
        .unwrap_or_default()
    }

    /// The notices with `words` in the shift, by the status each has: none while it stands.
    fn notices(&self, words: &str) -> Vec<String> {
        let dir = self
            .f
            .project
            .join(".nightshift/shifts/night/inbox/decisions");
        fs::read_dir(dir)
            .into_iter()
            .flatten()
            .filter_map(|e| crate::support::read_record(e.ok()?.path()).ok())
            .filter(|t| t.contains(words))
            .map(|t| nightshift_domain::record::get(&t, "status"))
            .collect()
    }
}

#[test]
fn the_watchman_brings_the_core_of_an_updated_plugin_and_goes_over_to_it() {
    for host in HOSTS {
        let u = Updated::new(host);
        u.publish(CORE);
        assert_eq!(u.watch("3"), 0, "{host}: {}", u.log());
        let ran = crate::support::read_record(u.home("new-core")).unwrap_or_default();
        let copy =
            nightshift_application::system::fs::resolved(u.copy()).expect("the copy is there");
        assert!(
            ran.contains(&format!("{} watchman --host {host}", copy.display())),
            "{host}: {ran}\n{}",
            u.log()
        );
        assert!(u.notices(NO_CORE).is_empty(), "{host}");
    }
}

#[test]
fn without_a_network_the_watchman_keeps_trying_and_the_owner_is_told_once() {
    for host in HOSTS {
        let u = Updated::new(host);
        assert_eq!(u.watch("4"), 7, "{host}: {}", u.log());
        assert_eq!(u.watch("1"), 7, "{host}: {}", u.log());
        assert_eq!(u.notices(NO_CORE), [""], "{host}: {}", u.log());
        u.publish(CORE);
        assert_eq!(u.watch("3"), 0, "{host}: {}", u.log());
        assert!(u.home("new-core").is_file(), "{host}: {}", u.log());
        assert_eq!(u.notices(NO_CORE), ["ignored"], "{host}");
    }
}

#[test]
fn a_core_that_is_not_the_released_one_is_never_installed() {
    let u = Updated::new("codex");
    u.publish("#!/bin/sh\necho 99.0.0\necho ran >> \"$HOME/new-core\"\n");
    assert_eq!(u.watch("2"), 7, "{}", u.log());
    assert!(
        u.log().contains("does not match the SHA-256"),
        "{}",
        u.log()
    );
    assert!(!u.home("new-core").exists());
    assert!(!u.home("data/nightshift/core/99.0.0").exists());
}
