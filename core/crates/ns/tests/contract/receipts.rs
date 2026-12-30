//! An item's receipt is found and named as the shell runtime finds and names it.

use std::process::Command;

use crate::support::Fixture;
use nightshift_application::project::site::Site;
use nightshift_application::receipt::receipts::{base, want};

fn shell(fixture: &Fixture, call: &str) -> String {
    let lib = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../plugins/nightshift/lib/lib.sh");
    let out = {
        let mut command = Command::new("bash");
        command
            .arg("-c")
            .arg(format!(". '{}'; {call}", lib.display()))
            .env("NIGHTSHIFT_SHIFT", "night")
            .current_dir(&fixture.project);
        crate::recorded::shell(&mut command)
    };
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn receipts_are_found_and_named_as_the_shell_does() {
    let site = Fixture::new("receipts");
    site.file("state-version", "5\n");
    site.file(
        "shifts/night/punch-list.md",
        "# Punch List — night\n\n## Items\n\n- [ ] **1. Fix the resolver.** <!-- id: aa11 -->\n- [x] **P03 Trim logs.** <!-- id: bb22 -->\n- [ ] Untitled thing <!-- id: cc33 -->\n- [ ] **4. Has old receipt.** <!-- id: dd44 -->\n- [ ] **12 — Dashed.** <!-- id: ee55 -->\n- [ ] **No id here.**\n",
    );
    site.file("shifts/night/receipts/01-old-name-aa11.md", "x\n");
    site.file("shifts/night/receipts/04-has-old-receipt.md", "y\n");
    site.file("shifts/night/receipts/.hidden-cc33.md", "z\n");
    let project = site.project.to_string_lossy().into_owned();
    let native = Site::open(&site.project, Some("night".to_owned())).expect("the site opens");
    for (label, id) in [
        ("1. Fix the resolver.", "aa11"),
        ("P03", "bb22"),
        ("Untitled thing", "cc33"),
        ("4. Has old receipt.", "dd44"),
        ("12 — Dashed.", "ee55"),
        ("No id here.", ""),
    ] {
        let expected = shell(
            &site,
            &format!("ns_receipt_base '{project}' '{label}' '{id}'"),
        );
        let id_arg = (!id.is_empty()).then_some(id);
        assert_eq!(
            base(&native, label, id_arg),
            expected,
            "the receipt of {label}"
        );
        let looked_up = shell(&site, &format!("ns_receipt_base '{project}' '{label}'"));
        assert_eq!(
            base(&native, label, None),
            looked_up,
            "the receipt of {label}, id looked up"
        );
        if !id.is_empty() {
            let expected = shell(
                &site,
                &format!("ns_receipt_want '{project}' '{label}' '{id}'"),
            );
            assert_eq!(
                want(&native, label, id),
                expected,
                "the wanted name of {label}"
            );
        }
    }
}
