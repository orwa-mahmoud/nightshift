//! `ns normalize-output` summarizes every fixture in `tests/fixtures/normalize/` as the shell does,
//! in Markdown and JSON, with the default and a small `--top`, plus the alias, the refusals and
//! the usage errors.

use std::path::{Path, PathBuf};

use crate::support::{compare, Fixture};

/// `JUnit` reports the recordings do not hold; each is compared with its expected files.
const LATER: [&str; 2] = ["quoted-lookalike", "spaced-attributes"];

fn corpus() -> Vec<(String, PathBuf)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/fixtures/normalize");
    let mut out = Vec::new();
    for dir in std::fs::read_dir(&root)
        .expect("the corpus is there")
        .filter_map(Result::ok)
    {
        let format = dir.file_name().to_string_lossy().into_owned();
        for f in std::fs::read_dir(dir.path())
            .expect("a format folder")
            .filter_map(Result::ok)
        {
            let name = f.file_name().to_string_lossy().into_owned();
            if !name.contains(".expected.") && !LATER.iter().any(|n| name == format!("{n}.xml")) {
                out.push((format.clone(), f.path()));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn normalize_output_summarizes_the_corpus_as_the_shell_does() {
    let f = Fixture::new("no-corpus");
    let cases = corpus();
    assert!(cases.len() > 40, "the corpus is read: {}", cases.len());
    for (format, input) in &cases {
        let input = input.display().to_string();
        for extra in [
            &[][..],
            &["--json"][..],
            &["--top", "1"][..],
            &["--top", "0", "--json"][..],
        ] {
            let mut args = vec!["--format", format.as_str(), "--input", input.as_str()];
            args.extend_from_slice(extra);
            compare("normalize-output", &f, None, &args);
        }
    }
    let junit = cases
        .iter()
        .find(|(fmt, _)| fmt == "junit")
        .map(|(_, p)| p.display().to_string())
        .expect("a junit fixture");
    for args in [
        vec!["--format", "pytest-junit", "--input", junit.as_str()],
        vec!["--format", "tsc", "--input", "/no/such/file"],
        vec!["--format", "nope", "--input", junit.as_str()],
        vec!["--format", "tsc", "--input", junit.as_str(), "--top", "x"],
        vec!["--format", "tsc"],
        vec!["--input", junit.as_str()],
        vec!["--bogus"],
        vec!["--help"],
        vec!["--top"],
    ] {
        compare("normalize-output", &f, None, &args);
    }
}

#[test]
fn junit_attributes_are_read_in_order_whatever_their_spacing() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    for name in LATER {
        let base = format!("tests/fixtures/normalize/junit/{name}");
        for (flag, extension) in [(None, "md"), (Some("--json"), "json")] {
            let out = std::process::Command::new(env!("CARGO_BIN_EXE_ns"))
                .args(["normalize-output", "--format", "junit", "--input"])
                .arg(format!("{base}.xml"))
                .args(flag)
                .current_dir(&root)
                .output()
                .expect("it runs");
            let expected =
                std::fs::read_to_string(root.join(format!("{base}.expected.{extension}")))
                    .expect("the expected summary");
            assert_eq!(
                String::from_utf8_lossy(&out.stdout).trim_end(),
                expected.trim_end(),
                "{name}.{extension}"
            );
        }
    }
}
