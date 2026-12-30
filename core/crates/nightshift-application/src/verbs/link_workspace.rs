//! `ns link-workspace`: connect a task root to an existing Nightshift workspace explicitly.

use crate::system::fs::OnDisk as _;
use std::path::PathBuf;

use crate::project::setup::record_workspace_link;
use crate::project::workspace::{records_folder, records_name, workspace_root};

fn fail(message: &str, code: u8) -> u8 {
    eprintln!("link-workspace: {message}");
    code
}

pub fn run(args: &[String]) -> u8 {
    let mut host = super::default_project();
    let mut workspace: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            flag @ ("--host-root" | "--workspace") => {
                let Some(value) = args.get(i + 1) else {
                    return fail(&format!("{flag} needs a value"), 2);
                };
                if flag == "--host-root" {
                    host = value.into();
                } else {
                    workspace = Some(value.into());
                }
                i += 2;
            }
            other => return fail(&format!("unknown argument: {other}"), 2),
        }
    }
    let Some(workspace) = workspace.filter(|w| !w.as_os_str().is_empty()) else {
        return fail("--workspace is required", 2);
    };
    if !workspace.is_absolute() || !records_folder(&workspace).holds_folder() {
        return fail(
            &format!(
                "target must be an absolute existing workspace containing {}/",
                records_name(&workspace)
            ),
            1,
        );
    }
    if let Err(e) = record_workspace_link(&host, &workspace) {
        return fail(&e.to_string(), 1);
    }
    let task_root = crate::system::fs::resolved(&host).unwrap_or(host.clone());
    let linked = workspace_root(&host).map_or_default(|w| w.display().to_string());
    println!(
        "Nightshift task root: {}\nNightshift workspace: {linked}",
        task_root.display()
    );
    0
}
