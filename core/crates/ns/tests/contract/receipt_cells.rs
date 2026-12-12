//! An index row's usage cells read from every kind of receipt the developer's laptop holds as the
//! shell reads them: current sections, older stacked blocks, sidecars and older wordings.

use std::path::{Path, PathBuf};
use std::process::Command;

use nightshift_infra::receipt_ledger::usage_cells;

fn receipts() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let found = Command::new("find")
        .args([
            "Developer/oss/nightshift/.nightshift",
            "Developer/sample/.nightshift",
            "Developer/oss/adapttable/.nightshift",
        ])
        .args(["-path", "*receipts/*", "-name", "*.md", "-type", "f"])
        .current_dir(&home)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    let mut out: Vec<PathBuf> = found.lines().map(|l| home.join(l)).collect();
    out.sort();
    out
}

#[test]
fn usage_cells_match_the_shell() {
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift/lib/lib.sh");
    let all = receipts();
    let names: Vec<String> = all.iter().map(|p| p.display().to_string()).collect();
    // One shell for every receipt: a line of cells each, in order.
    let out = Command::new("bash")
        .arg("-c")
        .arg(format!(
            ". '{}'; for f in \"$@\"; do ns_receipt_usage_cells \"$f\"; done",
            lib.display()
        ))
        .arg("bash")
        .args(&names)
        .output()
        .expect("bash runs");
    let theirs = String::from_utf8_lossy(&out.stdout).into_owned();
    let theirs: Vec<&str> = theirs.split_inclusive('\n').collect();
    assert_eq!(theirs.len(), all.len(), "one line per receipt");
    for ((receipt, name), expected) in all.iter().zip(&names).zip(theirs) {
        assert_eq!(usage_cells(receipt).line(), expected, "{name}");
    }
}
