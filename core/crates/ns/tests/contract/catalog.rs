//! Catalogs read as the shell reads them: every catalog's index with its stderr, and the file in
//! force for a key, across shipped, user, configured and project folders.

use std::path::Path;
use std::process::Command;

use nightshift_application::project::site::Site;
use nightshift_application::rules::catalog;

use crate::support::{plugin_root, Fixture};

fn site(f: &Fixture, user: &Path) {
    f.file("state-version", "2\n");
    f.file("rules.json", "{\"catalogs\": {\"evidence\": {\"paths\": [\"extra\", \"~/nowhere-xyz\"]}}, \"gates\": {\"stacksPaths\": [\"stacks\"]}}\n");
    f.file(
        "catalogs/evidence/screenshots.md",
        "# Screenshots — mine\nCompare both widths.\n\n```evidence-check\nfiles: *.png\nmin: 2\ntype: image\n```\n",
    );
    f.file("catalogs/evidence/Bad-Name.md", "# Bad\n");
    f.file(
        "catalogs/evidence/broken.md",
        "# Broken\n\n```evidence-check\nfiles: *.png\nmin: 0\ncolour: red\n```\n",
    );
    std::fs::create_dir_all(f.project.join("extra")).expect("a configured folder");
    std::fs::write(f.project.join("extra/logs.md"), "<!-- a note -->\n# Logs — from the extra folder\nInspect the request log.\n\n```evidence-check\nfiles: *.log\nmin: 1\ntype: text\n```\n").expect("an entry");
    f.file(
        "catalogs/shifts/tidy.md",
        "# Tidy — finite\n\n```text\n- [ ] **Tidy up.**\n  - Verify: it is tidy\n```\n",
    );
    f.file(
        "catalogs/shifts/nover.md",
        "# No verify — open-ended\n\n```text\n- [ ] **Do.**\n```\n",
    );
    f.file(
        "catalogs/gates/rust.md",
        "# Rust\n\nMatch: stack\nRun cargo test.\n",
    );
    f.file(
        "catalogs/gates/twice.md",
        "# Twice\n\nMatch: stack\nMatch: plugin\n",
    );
    std::fs::create_dir_all(f.project.join("stacks")).expect("a stacks folder");
    std::fs::write(
        f.project.join("stacks/zig.md"),
        "# Zig\nMatch: fallback\nRun zig build test.\n",
    )
    .expect("an entry");
    std::fs::create_dir_all(user.join("nightshift/catalogs/edge-cases")).expect("the user folder");
    std::fs::write(
        user.join("nightshift/catalogs/edge-cases/mine.md"),
        "# Mine — user pack\nCheck for stale reads.\n",
    )
    .expect("a user entry");
}

fn shell(f: &Fixture, user: &Path, call: &str, args: &[&str]) -> (String, String) {
    let lib = plugin_root().join("lib/lib.sh");
    let out = {
        let mut command = Command::new("bash");
        command
            .arg("-c")
            .arg(format!(". '{}'; {call}", lib.display()))
            .arg("bash")
            .arg(plugin_root())
            .arg(&f.project)
            .args(args)
            .env("XDG_CONFIG_HOME", user);
        crate::recorded::shell(&mut command)
    };
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn catalogs_read_as_the_shell_reads_them() {
    let f = Fixture::new("catalog");
    let user = f.project.join("user-config");
    site(&f, &user);
    std::env::set_var("XDG_CONFIG_HOME", &user);
    // On Windows the person's folder is `%APPDATA%\nightshift`.
    std::env::set_var("APPDATA", &user);
    let native = Site::open(&f.project, None).expect("the site opens");
    for name in ["evidence", "shifts", "gates", "edge-cases"] {
        let (out, _) = shell(
            &f,
            &user,
            "_ns_catalog_index test \"$1\" \"$3\" \"$2\" 2>/dev/null",
            &[name],
        );
        let ours: String = catalog::index("test", &plugin_root(), Some(&native), name)
            .iter()
            .map(|e| {
                [
                    e.key.as_str(),
                    &e.title,
                    &e.description,
                    &e.source,
                    &e.replaced,
                    &e.file.display().to_string(),
                ]
                .join("\t")
            })
            .fold(String::new(), |s, l| s + &l + "\n");
        assert_eq!(
            crate::support::spelled(&ours),
            crate::support::spelled(&out),
            "the {name} index"
        );
        for key in [
            "screenshots",
            "logs",
            "broken",
            "tidy",
            "nover",
            "rust",
            "zig",
            "twice",
            "mine",
            "none",
        ] {
            let (expected, _) = shell(
                &f,
                &user,
                "ns_catalog_file test \"$1\" \"$3\" \"$2\" \"$4\"",
                &[name, key],
            );
            let ours = catalog::file("test", &plugin_root(), Some(&native), name, key)
                .map_or_default(|p| p.display().to_string());
            assert_eq!(
                crate::support::spelled(&ours),
                crate::support::spelled(&expected),
                "{name} {key}"
            );
        }
    }
}
