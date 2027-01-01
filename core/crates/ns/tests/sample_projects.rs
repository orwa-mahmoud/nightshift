//! `ns sample-projects`: the six projects are ones Nightshift reads as real, and a folder that
//! already holds something is never touched.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn ns(home: &Path, args: &[&str]) -> Output {
    let plugin = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift");
    Command::new(env!("CARGO_BIN_EXE_ns"))
        .args(args)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("APPDATA", home.join("config"))
        .env("NIGHTSHIFT_PLUGIN_ROOT", plugin)
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("NIGHTSHIFT_SHIFT")
        .output()
        .expect("ns runs")
}

fn fresh(name: &str) -> PathBuf {
    nightshift_application::connect(nightshift_infra::adapters());
    let dir =
        std::env::temp_dir().join(format!("nightshift-samples-{name}-{}", std::process::id()));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).expect("cleared");
    }
    std::fs::create_dir_all(&dir).expect("made");
    dir
}

fn printed(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr)
}

#[test]
fn the_samples_are_projects_nightshift_reads_and_lists() {
    let home = fresh("made");
    let to = home.join("try");
    let out = ns(
        &home,
        &["sample-projects", "--add", &to.display().to_string()],
    );
    assert_eq!(out.status.code(), Some(0), "{}", printed(&out));
    let listed = printed(&ns(&home, &["projects", "list"]));
    assert_eq!(listed.lines().count(), 6, "{listed}");
    let open = |project: &str, args: &[&str]| {
        let at = to.join(project).display().to_string();
        let mut all = args.to_vec();
        all.extend(["--project", &at]);
        let out = ns(&home, &all);
        assert_eq!(out.status.code(), Some(0), "{project}: {}", printed(&out));
        serde_json::from_slice::<serde_json::Value>(&out.stdout)
            .ok()
            .and_then(|v| v.as_array().map(Vec::len))
            .unwrap_or_else(|| panic!("{project}: {}", printed(&out)))
    };
    assert_eq!(open("lanternworks", &["draft", "list", "--json"]), 4);
    assert_eq!(open("breakwater", &["snag", "list", "--json"]), 3);
    let decisions = std::fs::read_dir(to.join("harborlight/.nightshift/inbox/decisions"))
        .expect("decisions")
        .count();
    assert_eq!(decisions, 10);
    let plan = nightshift_application::shift::punch_file::read(
        &to.join("tidepool/.nightshift/plans/evening-notes/contract.md"),
    )
    .expect("a plan");
    assert_eq!(plan.matches("\n- [ ] ").count(), 3, "{plan}");
    for project in ["harborlight", "tidepool", "breakwater", "beacon"] {
        let passed = Command::new("python3")
            .args(["-m", "unittest", "discover", "-s", "tests"])
            .current_dir(to.join(project))
            .output()
            .expect("python3");
        assert!(passed.status.success(), "{project}: {}", printed(&passed));
    }
    std::fs::remove_dir_all(&home).expect("cleared");
}

#[test]
fn a_folder_that_holds_something_is_left_as_it_is() {
    let home = fresh("held");
    std::fs::write(home.join("mine.txt"), "mine").expect("written");
    let out = ns(&home, &["sample-projects", &home.display().to_string()]);
    assert_eq!(out.status.code(), Some(1), "{}", printed(&out));
    let held: Vec<_> = std::fs::read_dir(&home)
        .expect("read")
        .filter_map(Result::ok)
        .map(|e| e.file_name())
        .collect();
    assert_eq!(held, ["mine.txt"]);
    std::fs::remove_dir_all(&home).expect("cleared");
}
