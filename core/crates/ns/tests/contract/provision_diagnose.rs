//! An interrupted provisioning transaction is diagnosed as the shell diagnoses it: provable from a
//! stored blob or an inline copy, unprovable when the bytes moved, and malformed by field.

use std::process::Command;

use nightshift_application::checkout::provision::diagnose;
use nightshift_application::project::site::Site;

use crate::support::Fixture;

const DIGEST_HI: &str = "98ea6e4f216f2fb4b69fff9b3a44842c38686ca685f3f55dc48c5d3fb1107be4";

#[test]
fn diagnoses_match_the_shell() {
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../plugins/nightshift/runtime/provision-recover.sh");
    let cases: Vec<(&str, String)> = vec![
        ("none", String::new()),
        ("not-json", "{nope".into()),
        ("not-object", "[1]".into()),
        ("bad-stage", r#"{"stage":"later","capabilityId":"c"}"#.into()),
        ("no-cap", r#"{"stage":"apply","capabilityId":""}"#.into()),
        ("bad-failed", r#"{"stage":"apply","capabilityId":"c","failed":"yes"}"#.into()),
        ("bad-target", r#"{"stage":"apply","capabilityId":"c","workTarget":"relative"}"#.into()),
        ("bad-touched", r#"{"stage":"apply","capabilityId":"c","touched":[1]}"#.into()),
        ("owner-file", r#"{"stage":"apply","capabilityId":"c","baseline":{"punch-list.md":{"existed":false}}}"#.into()),
        ("bad-blob", r#"{"stage":"apply","capabilityId":"c","baseline":{"a.txt":{"existed":true,"digest":"d","blob":"zz"}}}"#.into()),
        ("blob-ok", format!(r#"{{"stage":"smoke","capabilityId":"cap.one","baseline":{{"a.txt":{{"existed":true,"digest":"{DIGEST_HI}","blob":"{DIGEST_HI}"}},"new.txt":{{"existed":false}}}}}}"#)),
        ("inline-ok", format!(r#"{{"stage":"apply","capabilityId":"cap.two","baseline":{{"a.txt":{{"existed":true,"digest":"{DIGEST_HI}","content":"aGkK"}}}}}}"#)),
        ("moved", r#"{"stage":"apply","capabilityId":"cap.three","baseline":{"a.txt":{"existed":true,"digest":"0000","content":"aGkK"}}}"#.into()),
        ("created-folder", r#"{"stage":"apply","capabilityId":"cap.four","baseline":{"made":{"existed":false}}}"#.into()),
    ];
    for (name, tx) in cases {
        let f = Fixture::new(&format!("prov-{name}"));
        f.file("state-version", "5\n");
        f.file("shifts/night/punch-list.md", "# Punch List — night\n");
        std::fs::create_dir_all(f.project.join("made")).expect("a folder");
        if !tx.is_empty() {
            f.file("shifts/night/runtime/provision-transaction.json", &tx);
        }
        f.file(
            &format!("shifts/night/runtime/provision-baseline/{DIGEST_HI}"),
            "hi\n",
        );
        let out = {
            let mut command = Command::new("bash");
            command
                .arg(&script)
                .args(["--project"])
                .arg(&f.project)
                .arg("--diagnose")
                .env("NIGHTSHIFT_SHIFT", "night");
            crate::recorded::shell(&mut command)
        };
        let theirs = String::from_utf8_lossy(&out.stdout).into_owned();
        let site = Site::open(&f.project, Some("night".to_owned())).expect("the site opens");
        let ours = diagnose(&site).map_or_default(|l| l + "\n");
        assert_eq!(ours, theirs, "{name}");
    }
}
