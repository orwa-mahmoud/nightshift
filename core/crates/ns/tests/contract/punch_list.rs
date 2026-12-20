//! `ns punch-list` prints the gates block and one item exactly as the shell runtime does.

use crate::support::{compare, Fixture};

const LIST: &str = "# Punch List — night\n\n## Contract\nx\n\n## Gates\r\n\nItem gate: `make test`\n- `npm run lint`\n\n## Items\n\n- [x] **1. Done.** <!-- id: aa11 -->\n- [ ] **2. Next one** — why <!-- id: bb22 -->\n  - Verify: it works\n\n  ```\n  code\n  ```\n\n- [ ] P03 - Third\n  - sub\nA note\n- [-] **4. Stopped.** <!-- id: dd44 -->\n";

#[test]
fn punch_list_matches_the_shell_runtime() {
    let site = Fixture::new("punch");
    site.file("state-version", "4\n");
    site.file("shifts/night/punch-list.md", LIST);
    let empty = Fixture::new("punch-empty");
    empty.file("state-version", "4\n");
    empty.file(
        "shifts/night/punch-list.md",
        "# Punch List\n\n## Items\n- [x] **1. Done.**\n",
    );
    let none = Fixture::new("punch-none");
    for fixture in [&site, &empty, &none] {
        for args in [
            vec!["next"],
            vec!["item", "2"],
            vec!["item", "bb22"],
            vec!["item", "P03"],
            vec!["item", "1. Done."],
            vec!["item", "4"],
            vec!["item", "9"],
            vec!["item"],
            vec![],
            vec!["--bogus"],
            vec!["--help"],
        ] {
            compare("punch-list", fixture, Some("night"), &args);
        }
    }
}
