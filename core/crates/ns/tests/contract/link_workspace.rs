//! `ns link-workspace` answers and writes as `runtime/link-workspace.sh` does.

use crate::support::{compare_writes, Fixture};

fn host(f: &Fixture) {
    f.file("state-version", "3\n");
    std::fs::create_dir_all(f.project.join("task")).expect("the task root");
}

#[test]
fn task_roots_are_linked_as_the_shell_links_them() {
    let p = |p: &std::path::Path| p.display().to_string();
    compare_writes("link-workspace", "link-ok", host, |r| {
        vec![
            "--host-root".into(),
            format!("{}/task", p(r)),
            "--workspace".into(),
            p(r),
        ]
    });
    compare_writes("link-workspace", "link-missing", host, |r| {
        vec![
            "--host-root".into(),
            format!("{}/task", p(r)),
            "--workspace".into(),
            format!("{}/nowhere", p(r)),
        ]
    });
    compare_writes("link-workspace", "link-relative", host, |r| {
        vec![
            "--host-root".into(),
            format!("{}/task", p(r)),
            "--workspace".into(),
            "rel".into(),
        ]
    });
    compare_writes("link-workspace", "link-none", host, |_| {
        vec!["--workspace".into()]
    });
    compare_writes("link-workspace", "link-bogus", host, |_| {
        vec!["--what".into()]
    });
    compare_writes("link-workspace", "link-required", host, |_| vec![]);
}
