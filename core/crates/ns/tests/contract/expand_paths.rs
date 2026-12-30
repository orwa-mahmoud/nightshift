//! The paths of the records in a session prompt are moved to where the layout keeps them, as the
//! shell moves them, for a run and for none, and lead to the folder the project keeps them in.

use std::process::Command;

use nightshift_application::project::site::Site;
use nightshift_domain::layout::expand_injected;

use crate::support::Fixture;

#[test]
fn injected_paths_expand_as_the_shell_expands_them() {
    let lib = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../plugins/nightshift/lib/lib.sh");
    let texts = [
        "Read .nightshift/punch-list.md and .nightshift/shift-log.md, then $NS/STOP.",
        "Resume in $NIGHTSHIFT_WORKSPACE: .nightshift/receipts/ and .nightshift/punch-list.mdx stay.",
        "Already absolute: /x/.nightshift/punch-list.md and C:\\w\\.nightshift\\run\\x.",
        "Two lines .nightshift/run/shift-policy.json\nand .nightshift/parking-lot.md",
        "nothing to move",
    ];
    for run in [Some("night"), None] {
        let f = Fixture::new("expand");
        f.file("state-version", "5\n");
        f.file("shifts/night/punch-list.md", "# Punch List — night\n");
        if run.is_none() {
            f.file("shifts/day/punch-list.md", "# Punch List — day\n");
        }
        let site = Site::open(&f.project, run.map(str::to_owned)).expect("the site opens");
        let ws = f.project.display().to_string();
        for text in texts {
            let mut cmd = Command::new("bash");
            cmd.arg("-c")
                .arg(format!(
                    ". '{}'; ns_expand_injected_paths \"$1\" \"$2\"",
                    lib.display()
                ))
                .arg("bash")
                .arg(&ws)
                .arg(text)
                .env_remove("NIGHTSHIFT_SHIFT");
            if let Some(r) = run {
                cmd.env("NIGHTSHIFT_SHIFT", r);
            }
            let theirs = String::from_utf8(crate::recorded::shell(&mut cmd).stdout).expect("utf-8");
            let ours = expand_injected(
                site.table(),
                &ws,
                &site.records_name(),
                nightshift_domain::layout::LAYOUT_VERSION,
                run.unwrap_or(""),
                text,
            );
            assert_eq!(
                crate::support::spelled(&ours),
                crate::support::spelled(&theirs),
                "{text:?} for run {run:?}"
            );
        }
    }
}
