//! The punch-list module reads items, ids, the contract and both digests exactly as the shell
//! runtime does, on real punch lists and on hand-made edge cases.

use std::path::{Path, PathBuf};
use std::process::Command;

use nightshift_domain::punch::{
    assign_ids, contract_lines, digest, item_ids, items, items_normalised, items_without_id,
};

fn lib() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../plugins/nightshift/lib")
}

fn shell(call: &str, file: &Path) -> String {
    let out = Command::new("bash")
        .arg("-c")
        .arg(format!(
            ". '{}/lib.sh'; {call} '{}'",
            lib().display(),
            file.display()
        ))
        .output()
        .expect("bash runs");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn shell_assign(file: &Path, ids: &str) -> String {
    let lib = lib();
    let out = Command::new("awk")
        .args(["-v", &format!("ids={ids}"), "-f"])
        .arg(lib.join("state-item.awk"))
        .arg("-f")
        .arg(lib.join("state-punch-assign-ids-2.awk"))
        .arg(file)
        .output()
        .expect("awk runs");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn corpus() -> Vec<PathBuf> {
    let mut files = Vec::new();
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    // The repository's own fixtures, and on a maintainer's computer their real workspaces too.
    for root in [
        repo.join("app/fixtures"),
        repo.join("examples"),
        repo.join("tests"),
        home.join("Developer/oss/nightshift/.nightshift"),
        home.join("Developer/sample/.nightshift"),
        home.join("Developer/oss/adapttable/.nightshift"),
    ] {
        let mut stack = vec![root];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.filter_map(Result::ok) {
                let path = entry.path();
                if entry.file_type().is_ok_and(|t| t.is_dir()) {
                    let skip = ["worktrees", ".git", "node_modules"];
                    if !skip.iter().any(|name| path.ends_with(name)) {
                        stack.push(path);
                    }
                } else if path.file_name().is_some_and(|n| n == "punch-list.md")
                    || path.parent().is_some_and(|p| p.ends_with("plans"))
                {
                    files.push(path);
                }
            }
        }
    }
    files.sort();
    let dir = std::env::temp_dir().join(format!("ns-punch-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("the folder is created");
    let cases = [
        "# T\n\n## Contract\nx\n## Gates\nItem gate: none\n## Plan\ny\n## Items\n\n- [ ] **1. A.**\r\n- [x] 2 — B — note <!-- id: bb22 -->\n  - Stopped: budget\n- [-] P03 - C - later\n## Later\n- [ ] D\n",
        "no items heading\n- [ ] A\n",
        "##   Items  \n- [X] **4. Bold** and more <!--id:zz9-->\n",
    ];
    for (i, text) in cases.iter().enumerate() {
        let file = dir.join(format!("case-{i}.md"));
        std::fs::write(&file, text).expect("the case is written");
        files.push(file);
    }
    files
}

#[test]
fn the_punch_list_reads_as_the_shell_reads_it() {
    let files = corpus();
    assert!(files.len() > 3, "the corpus holds real punch lists");
    for file in &files {
        let text = std::fs::read_to_string(file).expect("the list reads");
        let states = items(&text).iter().fold(String::new(), |mut out, i| {
            out.push_str(&[i.state.as_str(), &i.label, &i.id].join("\t"));
            out.push('\n');
            out
        });
        assert_eq!(
            states,
            shell("ns_item_states", file),
            "item states of {}",
            file.display()
        );
        let ids = item_ids(&text)
            .iter()
            .fold(String::new(), |out, id| out + id + "\n");
        assert_eq!(
            ids,
            shell("ns_item_ids", file),
            "item ids of {}",
            file.display()
        );
        assert_eq!(
            format!("{}\n", digest(&contract_lines(&text))),
            shell("ns_punch_contract_digest", file),
            "contract digest of {}",
            file.display()
        );
        assert_eq!(
            format!("{}\n", digest(&items_normalised(&text))),
            shell("ns_punch_items_digest", file),
            "items digest of {}",
            file.display()
        );
        let pool: Vec<String> = (0..items_without_id(&text))
            .map(|n| format!("i{n:03}"))
            .collect();
        assert_eq!(
            assign_ids(&text, &pool),
            shell_assign(file, &pool.join(" ")),
            "ids assigned in {}",
            file.display()
        );
    }
}
