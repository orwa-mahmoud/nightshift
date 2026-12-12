//! The app's screens: the compiled UI's files, and its one page for every screen's address.

use std::path::{Path, PathBuf};

use crate::{Answer, Shared};
use nightshift_application::app::contract::{error, status};

const INDEX: &str = "index.html";

/// Where the compiled UI is: `NIGHTSHIFT_APP_UI_ROOT`, else the first place the plugin's
/// `runtime/ui-locations` names that holds the page.
#[must_use]
pub fn root() -> Option<PathBuf> {
    if let Some(r) = std::env::var_os("NIGHTSHIFT_APP_UI_ROOT").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(r));
    }
    let plugin = nightshift_infra::plugin::root()?;
    let list = std::fs::read_to_string(plugin.join("runtime/ui-locations")).ok()?;
    list.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| plugin.join(l))
        .find(|p| p.join(INDEX).is_file())
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ico" => "image/x-icon",
        _ => "application/octet-stream",
    }
}

/// A file inside the UI's root; nothing above it, however the path is spelled.
fn file_under(root: &Path, path: &str) -> Option<PathBuf> {
    let rel = path.trim_start_matches('/');
    if rel.is_empty() || rel.split('/').any(|s| s == ".." || s.contains('\\')) {
        return None;
    }
    let file = std::fs::canonicalize(root.join(rel)).ok()?;
    let root = std::fs::canonicalize(root).ok()?;
    (file.starts_with(&root) && file.is_file()).then_some(file)
}

/// The UI's file at `path`, else its page, so the router in the browser picks the screen; a
/// request that is not a page read gets the contract's not-found answer.
#[must_use]
pub fn page(shared: &Shared, method: &str, path: &str) -> Answer {
    let not_found = || Answer::error(status("notFound"), error("notFound"), None);
    let Some(root) = shared
        .ui_root
        .as_deref()
        .filter(|r| r.join(INDEX).is_file())
    else {
        return not_found();
    };
    if method != "GET" && method != "HEAD" {
        return not_found();
    }
    let file = file_under(root, path).unwrap_or_else(|| root.join(INDEX));
    match std::fs::read(&file) {
        Ok(bytes) => Answer::bytes(status("ok"), content_type(&file), bytes),
        Err(e) => {
            eprintln!("ns ui: {} could not be read: {e}", file.display());
            not_found()
        }
    }
}

/// Open `url` in the person's browser; a browser that cannot be opened is only reported.
pub fn open_in_browser(url: &str) {
    if let Err(e) = nightshift_infra::process::open_url(url) {
        eprintln!("ns ui: the browser could not be opened: {e}; open the link yourself");
    }
}
