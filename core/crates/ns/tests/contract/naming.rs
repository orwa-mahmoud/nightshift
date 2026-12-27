//! Written numbers, titles, and the slugs and receipt base names earlier releases gave, match the
//! shell runtime for every item label in the real punch lists and plans, and for edge cases. An
//! English label has the same name in every release.

use std::path::Path;
use std::process::Command;

use nightshift_domain::naming::{ascii_slug, number, receipt_basenames, slug, title};
use nightshift_domain::punch::items;

fn shell_all(function: &str, inputs: &[String]) -> Vec<String> {
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift/lib/lib.sh");
    let script = format!(
        ". '{}'; while IFS= read -r -d '' x; do {function} \"$x\"; printf '\\0'; done",
        lib.display()
    );
    let mut input = Vec::new();
    for item in inputs {
        input.extend_from_slice(item.as_bytes());
        input.push(0);
    }
    let mut command = Command::new("bash");
    command.arg("-c").arg(script);
    let text = crate::recorded::shell(&mut command).stdout_text();
    let mut parts: Vec<String> = text
        .split('\0')
        .map(|s| s.trim_end_matches('\n').to_owned())
        .collect();
    parts.pop();
    parts
}

/// A naming helper under test.
type Namer = fn(&str) -> String;

#[test]
fn naming_matches_the_shell_runtime() {
    let mut labels: Vec<String> = vec![
        "1. Fix it.".into(),
        "P03 Trim".into(),
        "12 — Ship é now".into(),
        "3 - x".into(),
        "- [x] **4. Done.**".into(),
        "Ünïcödé only".into(),
        String::new(),
        "7".into(),
        "a".repeat(80),
        "Fix: the (big) thing".into(),
        "2) Two".into(),
    ];
    // The shifts' punch lists, live and filed, which the recording was made from; a waiting
    // plan's document has the same name and is left out.
    let lists = crate::support::record_files(&crate::support::sample_states(), &|p| {
        p.ends_with(nightshift_domain::list_files::CONTRACT_FILE)
            && !p
                .components()
                .any(|c| c.as_os_str() == nightshift_domain::layout::PLANS_FOLDER)
    });
    for list in lists {
        let text = crate::support::read_record(&list).unwrap_or_default();
        labels.extend(items(&text).into_iter().map(|i| i.label));
    }
    labels.sort();
    labels.dedup();
    let pairs: [(&str, Namer); 4] = [
        ("ns_receipt_slug", ascii_slug),
        ("ns_receipt_nn", number),
        ("ns_receipt_title", title),
        ("ns_receipt_basename", |label| {
            receipt_basenames(label)[1].clone()
        }),
    ];
    for (function, native) in pairs {
        let expected = shell_all(function, &labels);
        let actual: Vec<String> = labels.iter().map(|l| native(l)).collect();
        for (label, (a, e)) in labels.iter().zip(actual.iter().zip(expected.iter())) {
            assert_eq!(a, e, "{function} of {label:?}");
        }
        assert_eq!(actual.len(), expected.len());
    }
    for label in labels.iter().filter(|l| l.is_ascii()) {
        assert_eq!(slug(label), ascii_slug(label), "{label:?}");
    }
}
