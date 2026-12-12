//! The app's screens: the compiled UI's files, and its one page for every screen's address.

use std::path::{Path, PathBuf};

use crate::{Answer, Shared};
use nightshift_application::app::contract::{error, status};
use nightshift_application::app::plugin;

const INDEX: &str = "index.html";

/// The environment variable that names the screens' folder over every other place.
const UI_ROOT_ENV: &str = "NIGHTSHIFT_APP_UI_ROOT";

/// Where the compiled UI is: `NIGHTSHIFT_APP_UI_ROOT`, else the first place the plugin's
/// `runtime/ui-locations` names that holds the page.
#[must_use]
pub fn root() -> Option<PathBuf> {
    if let Some(r) = std::env::var_os(UI_ROOT_ENV).filter(|v| !v.is_empty()) {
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

/// The file the UI's build writes beside its page: the UI's version and the digest of the
/// contract it was built against.
const MANIFEST: &str = "manifest.json";

/// Whether the screens at `root` were built against this core's contract; a line that says what
/// to do when they were not, or when their manifest cannot be read.
#[must_use]
pub fn mismatch(root: &Path) -> Option<String> {
    let file = root.join(MANIFEST);
    let manifest: serde_json::Value = match std::fs::read_to_string(&file) {
        Ok(text) => match serde_json::from_str(&text) {
            Ok(v) => v,
            Err(e) => return Some(format!("The app's screens at {} carry a manifest that is not JSON ({e}); rebuild them.", root.display())),
        },
        Err(e) => return Some(format!("The app's screens at {} carry no readable {MANIFEST} ({e}); rebuild them with npm run build in app/.", root.display())),
    };
    let built = manifest
        .get("contract")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    let ours = nightshift_application::app::contract::digest();
    (built != ours).then(|| {
        format!(
            "The app's screens at {} (version {}) were built for another core: their contract is {built}, this core's is {ours}. Rebuild them with npm run build in app/, or install the matching release.",
            root.display(),
            manifest.get("version").and_then(serde_json::Value::as_str).unwrap_or("unknown")
        )
    })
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
    if method != "GET" && method != "HEAD" {
        return not_found();
    }
    let Some(root) = shared
        .ui_root
        .as_deref()
        .filter(|r| r.join(INDEX).is_file())
    else {
        let page = format!("<!DOCTYPE html><meta charset=\"utf-8\"><title>Nightshift</title><p>{MISSING_SCREENS}</p>\n");
        return Answer::bytes(
            status("notFound"),
            content_type(Path::new(INDEX)),
            page.into_bytes(),
        );
    };
    let file = file_under(root, path).unwrap_or_else(|| root.join(INDEX));
    match std::fs::read(&file) {
        Ok(bytes) => Answer::bytes(status("ok"), content_type(&file), bytes),
        Err(e) => {
            eprintln!("ns ui: {} could not be read: {e}", file.display());
            not_found()
        }
    }
}

/// What the start prints about where the app runs from: the core, each folder an environment
/// override names, the screens, missing or built for another contract, and whether an agent has
/// the plugin its unattended shifts need.
#[must_use]
pub fn start_lines(ui_root: Option<&Path>) -> Vec<String> {
    let mut lines = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        lines.push(format!(
            "Core {} at {}",
            nightshift_application::CORE_VERSION,
            exe.display()
        ));
    }
    for (name, what) in [
        ("NIGHTSHIFT_PLUGIN_ROOT", "plugin folder"),
        (UI_ROOT_ENV, "screens"),
    ] {
        if let Some(v) = std::env::var_os(name).filter(|v| !v.is_empty()) {
            lines.push(format!(
                "Using the {what} {name} names: {}",
                Path::new(&v).display()
            ));
        }
    }
    match ui_root.filter(|r| r.join(INDEX).is_file()) {
        Some(root) => lines.extend(mismatch(root)),
        None => lines.push(MISSING_SCREENS.to_owned()),
    }
    let install = nightshift_application::app::contract::text("PLUGIN_INSTALL_URL");
    if plugin::locate().is_none() {
        lines.push(format!("The Nightshift plugin is not installed yet. Install it in your agent, then reload the page: {install}"));
    } else if plugin::integrations().is_empty() {
        lines.push(format!("No agent has the Nightshift plugin installed. The app reads records, plans and chats without it; a shift that works unattended and recovers from a crash or a usage limit needs the plugin in the agent that works it: {install}"));
    }
    lines
}

/// What a person reads, at start and in the browser, when no screens are installed.
const MISSING_SCREENS: &str = "The app's screens are not installed beside this core, so the browser shows only this notice. Reinstall the app, or build the screens in a checkout with: npm run build --prefix app";

/// Open `url` in the person's browser; a browser that cannot be opened is only reported.
pub fn open_in_browser(url: &str) {
    if let Err(e) = nightshift_infra::process::open_url(url) {
        eprintln!("ns ui: the browser could not be opened: {e}; open the link yourself");
    }
}
