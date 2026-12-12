//! `ns check-report`: check a cited research report against its source manifest. Exit 0 the
//! contract held, 1 usage, 2 a contract failure.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::check_report::{check, secret_line};

const USAGE: &str = include_str!("../../usage/check-report.txt");

fn usage_error(message: &str) -> u8 {
    eprintln!("check-report: {message}");
    1
}

fn fail(message: &str) -> u8 {
    eprintln!("check-report: {message}");
    2
}

/// A file the check needs: there, a plain file, and not empty.
fn require(host: &Path, raw: &str) -> Result<PathBuf, String> {
    let abs = if raw.starts_with('/') {
        PathBuf::from(raw)
    } else {
        host.join(raw)
    };
    let link = fs::symlink_metadata(&abs).is_ok_and(|m| m.file_type().is_symlink());
    if link || !abs.is_file() {
        return Err(format!("missing output: {raw}"));
    }
    if fs::metadata(&abs).is_ok_and(|m| m.len() == 0) {
        return Err(format!("empty output: {raw}"));
    }
    Ok(abs)
}

/// `ns check-report --project DIR --report PATH --manifest PATH [--output PATH...]`.
pub fn run(args: &[String]) -> u8 {
    let mut project = super::default_project();
    let (mut report, mut manifest, mut outputs) = (String::new(), String::new(), Vec::new());
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            a @ ("--project" | "--report" | "--manifest" | "--output") => {
                let Some(v) = args.get(i + 1) else {
                    return usage_error(&format!("{a} needs a value"));
                };
                match a {
                    "--project" => project = v.into(),
                    "--report" => v.clone_into(&mut report),
                    "--manifest" => v.clone_into(&mut manifest),
                    _ => outputs.push(v.clone()),
                }
                i += 2;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return 1;
            }
            other => return usage_error(&format!("unknown argument: {other}")),
        }
    }
    let Ok(host) = fs::canonicalize(&project) else {
        return usage_error(&format!("cannot cd to {}", project.display()));
    };
    if report.is_empty() {
        return usage_error("--report is required");
    }
    if manifest.is_empty() {
        return usage_error("--manifest is required");
    }
    let files = require(&host, &report).and_then(|r| Ok((r, require(&host, &manifest)?)));
    let (report_file, manifest_file) = match files {
        Ok(f) => f,
        Err(e) => return fail(&e),
    };
    if outputs.is_empty() {
        outputs.push(report);
    }
    if let Some(e) = outputs.iter().find_map(|o| require(&host, o).err()) {
        return fail(&e);
    }
    let read = |p: &Path| fs::read_to_string(p).unwrap_or_default();
    let (report_text, manifest_text) = (read(&report_file), read(&manifest_file));
    for (file, text) in [
        (&report_file, &report_text),
        (&manifest_file, &manifest_text),
    ] {
        if text.split('\n').any(secret_line) {
            let shown =
                file.display()
                    .to_string()
                    .replacen(&host.display().to_string(), "$PROJECT", 1);
            return fail(&format!("secret line in {shown}"));
        }
    }
    match check(&report_text, &manifest_text) {
        Ok(()) => 0,
        Err(e) => fail(&e),
    }
}
