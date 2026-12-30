//! An index row's usage cells read from every kind of receipt the developer's laptop holds as the
//! shell reads them: current sections, older stacked blocks, sidecars and older wordings.

use std::path::{Path, PathBuf};
use std::process::Command;

use nightshift_application::receipt::receipt_ledger::usage_cells;

fn receipts() -> Vec<PathBuf> {
    crate::support::files_under(&crate::support::sample_states(), &|p| {
        p.extension().is_some_and(|e| e == "md")
            && p.parent()
                .is_some_and(|d| d.components().any(|c| c.as_os_str() == "receipts"))
    })
}

#[test]
fn usage_cells_match_the_shell() {
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift/lib/lib.sh");
    let all = receipts();
    let names: Vec<String> = all.iter().map(|p| p.display().to_string()).collect();
    // One shell for every receipt: a line of cells each, in order.
    let out = {
        let mut command = Command::new("bash");
        command
            .arg("-c")
            .arg(format!(
                ". '{}'; for f in \"$@\"; do ns_receipt_usage_cells \"$f\"; done",
                lib.display()
            ))
            .arg("bash")
            .args(&names);
        crate::recorded::shell(&mut command)
    };
    let theirs = String::from_utf8_lossy(&out.stdout).into_owned();
    let theirs: Vec<&str> = theirs.split_inclusive('\n').collect();
    assert_eq!(theirs.len(), all.len(), "one line per receipt");
    for ((receipt, name), expected) in all.iter().zip(&names).zip(theirs) {
        assert_eq!(usage_cells(receipt).line(), expected, "{name}");
    }
}
