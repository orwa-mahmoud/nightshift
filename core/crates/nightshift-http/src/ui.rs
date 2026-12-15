//! The app's screens: the compiled UI's files, and its one page for every screen's address.

use std::path::{Path, PathBuf};

use crate::{Answer, Shared};
use nightshift_application::app::contract::status;
use nightshift_application::app::plugin;
use nightshift_domain::screens::{choose, Origin, Pin, Screens};
use nightshift_infra::screens_store::{self, Installed, INDEX};

/// The environment variable that names the screens' folder over every other place.
const UI_ROOT_ENV: &str = "NIGHTSHIFT_APP_UI_ROOT";

/// The launcher's verb that installs, pins and removes screens in the per-user store.
const INSTALL_VERB: &str = nightshift_application::INSTALL_UI_VERB;

/// The screens the app serves, and what the start says about how they were chosen.
pub struct Found {
    pub root: Option<PathBuf>,
    pub lines: Vec<String>,
}

/// Every set of screens on disk, with what could not be read on the way.
struct Survey {
    /// How a message names the `ns` command.
    ns: String,
    store: Option<PathBuf>,
    /// The store's versions, usable or not, then the screens beside the core.
    sets: Vec<Installed>,
    pinned: Option<String>,
    /// What could not be read, each with its repair.
    problems: Vec<String>,
}

fn survey() -> Survey {
    let plugin = nightshift_infra::plugin::root();
    let ns = nightshift_infra::plugin::ns_command(plugin.as_deref());
    let store = screens_store::store();
    let (mut sets, mut pinned, mut problems) = (Vec::new(), None, Vec::new());
    if let Some(store) = &store {
        match screens_store::stored(store) {
            Ok(found) => sets = found,
            Err(e) => problems.push(format!("The store of installed screens could not be read, so only the screens beside the core are considered: {e}")),
        }
        match screens_store::pinned(store) {
            Ok(version) => pinned = version,
            Err(e) => problems.push(format!("The pinned screens are ignored: {e}. Pin again with: {ns} {INSTALL_VERB} --pin <version>")),
        }
    }
    sets.extend(plugin.as_deref().and_then(screens_store::shipped));
    Survey {
        ns,
        store,
        sets,
        pinned,
        problems,
    }
}

fn place(origin: Origin) -> &'static str {
    match origin {
        Origin::Store => "the per-user store",
        Origin::Shipped => "beside the core",
    }
}

/// The folder's name in the store, which is the version `install-ui --remove` takes.
fn folder_name(set: &Installed) -> String {
    set.root
        .file_name()
        .map_or_default(|n| n.to_string_lossy().into_owned())
}

/// The screens `NIGHTSHIFT_APP_UI_ROOT` names, which are served whatever else is installed.
fn named_by_environment(root: PathBuf, asked: Option<&str>) -> Found {
    let mut lines = Vec::new();
    if let Some(version) = asked {
        lines.push(format!(
            "--screens {version} is ignored: {UI_ROOT_ENV} names the screens."
        ));
    }
    if root.join(INDEX).is_file() {
        lines.extend(mismatch(&root));
    } else {
        lines.push(MISSING_SCREENS.to_owned());
    }
    Found {
        root: Some(root),
        lines,
    }
}

/// What the start says about screens passed over for their contract: `kept` is the set served in
/// their place when one fits.
fn skipped_line(
    set: &Installed,
    screens: &Screens,
    kept: Option<&Screens>,
    ours: &str,
    ns: &str,
) -> String {
    let instead = match kept {
        Some(kept) => format!(
            "Update the core to use them; until then it serves {}. To install the screens that fit this core: {ns} {INSTALL_VERB} --version <version>",
            kept.version
        ),
        None => format!(
            "Update the core, or install the screens that fit this core with: {ns} {INSTALL_VERB} --version <version>"
        ),
    };
    format!(
        "Screens {} at {} are skipped: they were built for another core (their contract is {}, this core's is {ours}). {instead}",
        screens.version,
        set.root.display(),
        screens.contract
    )
}

/// The screens `ns ui` serves: the folder `NIGHTSHIFT_APP_UI_ROOT` names, else the version
/// `asked` for or pinned in the store, else the newest version, in the store or beside the core,
/// built for this core's contract.
///
/// # Errors
/// `asked` names a version that is not installed.
pub fn find(asked: Option<&str>) -> Result<Found, String> {
    if let Some(root) = std::env::var_os(UI_ROOT_ENV).filter(|v| !v.is_empty()) {
        return Ok(named_by_environment(PathBuf::from(root), asked));
    }
    let Survey {
        ns,
        store,
        sets,
        pinned,
        problems: mut lines,
    } = survey();
    let mut usable = Vec::new();
    for set in sets {
        match &set.manifest {
            Err(why) if set.origin == Origin::Store => lines.push(format!(
                "Screens at {} are skipped: they carry {why}. Remove them with: {ns} {INSTALL_VERB} --remove {}",
                set.root.display(),
                folder_name(&set)
            )),
            _ => usable.push(set),
        }
    }
    let candidates: Vec<Screens> = usable.iter().map(Installed::screens).collect();
    let ours = nightshift_application::app::contract::digest();
    let choice = choose(&candidates, &ours, asked.or(pinned.as_deref()));
    let in_store = store.map_or_else(String::new, |s| format!(" in {}", s.display()));
    if choice.pin == Pin::Missing {
        match (asked, &pinned) {
            (Some(version), _) => {
                return Err(format!(
                    "--screens {version}: those screens are not installed{in_store}. Install them with: {ns} {INSTALL_VERB} --version {version}"
                ))
            }
            (None, Some(version)) => lines.push(format!(
                "Screens {version} are pinned but not installed{in_store}. Install them with: {ns} {INSTALL_VERB} --version {version}, or clear the pin with: {ns} {INSTALL_VERB} --unpin"
            )),
            (None, None) => {}
        }
    }
    let served = choice.served.map(|i| (&usable[i], &candidates[i]));
    let chosen_by = if asked.is_some() {
        "named by --screens"
    } else {
        "pinned"
    };
    match served {
        Some((set, screens)) if choice.fits => lines.push(format!(
            "Serving the app's screens {} from {} ({}{}).",
            screens.version,
            set.root.display(),
            place(set.origin),
            if choice.pin == Pin::Served {
                format!(", {chosen_by}")
            } else {
                String::new()
            }
        )),
        Some((set, screens)) => {
            if choice.pin == Pin::Served {
                lines.push(format!(
                    "Screens {} are {chosen_by}, so they are served as they are.",
                    screens.version
                ));
            }
            lines.extend(mismatch(&set.root));
        }
        None => lines.push(MISSING_SCREENS.to_owned()),
    }
    for &i in &choice.skipped {
        let kept = served.filter(|_| choice.fits).map(|(_, kept)| kept);
        lines.push(skipped_line(&usable[i], &candidates[i], kept, &ours, &ns));
    }
    Ok(Found {
        root: served.map(|(set, _)| set.root.clone()),
        lines,
    })
}

/// What `ns ui --list-screens` prints: every installed set of screens with whether it fits this
/// core, then the lines the start prints about the ones it serves.
///
/// # Errors
/// `asked` names a version that is not installed.
pub fn list(asked: Option<&str>) -> Result<Vec<String>, String> {
    let ours = nightshift_application::app::contract::digest();
    let found = survey();
    let mut lines = vec![format!(
        "Core {}, contract {ours}",
        nightshift_application::CORE_VERSION
    )];
    lines.extend(found.sets.iter().map(|set| {
        let (version, state) = match &set.manifest {
            Ok(m) if m.contract == ours => (m.version.clone(), "fits this core".to_owned()),
            Ok(m) => (m.version.clone(), "built for another core".to_owned()),
            Err(why) => (folder_name(set), format!("unusable: {why}")),
        };
        let pin = if found.pinned.as_deref() == Some(version.as_str()) {
            ", pinned"
        } else {
            ""
        };
        format!(
            "{version}\t{}{pin}\t{state}\t{}",
            place(set.origin),
            set.root.display()
        )
    }));
    if found.sets.is_empty() {
        lines.push(match &found.store {
            Some(store) => format!("No screens are installed in {} or beside the core.", store.display()),
            None => "No screens are installed beside the core, and no per-user folder is set for a store.".to_owned(),
        });
    }
    if let Some(root) = std::env::var_os(UI_ROOT_ENV).filter(|v| !v.is_empty()) {
        lines.push(format!(
            "{UI_ROOT_ENV} names the screens served: {}",
            Path::new(&root).display()
        ));
    }
    lines.extend(find(asked)?.lines);
    Ok(lines)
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

/// Whether the screens at `root` were built against this core's contract; a line that says what
/// to do when they were not, or when their manifest cannot be read.
#[must_use]
pub fn mismatch(root: &Path) -> Option<String> {
    let manifest = match screens_store::manifest(root) {
        Ok(manifest) => manifest,
        Err(why) => {
            return Some(format!(
                "The app's screens at {} carry {why}; rebuild them with npm run build in app/, or install a release of them with ns {INSTALL_VERB}.",
                root.display()
            ))
        }
    };
    let ours = nightshift_application::app::contract::digest();
    (manifest.contract != ours).then(|| {
        format!(
            "The app's screens at {} (version {}) were built for another core: their contract is {}, this core's is {ours}. Rebuild them with npm run build in app/, update the core, or install the release of the screens that fits this core with ns {INSTALL_VERB} --version <version>.",
            root.display(),
            manifest.version,
            manifest.contract
        )
    })
}

/// Where the build puts the files it names by their content.
const BUILT_FILES: &str = "/assets/";
/// Such a file never changes under its name, so a browser keeps it.
const KEPT: &str = "public, max-age=31536000, immutable";
/// The page names the files of the build it belongs to, so a browser asks for it each time.
const ASKED_AGAIN: &str = "no-cache";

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
    if method != "GET" && method != "HEAD" {
        return Answer::not_found();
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
    let built = path.starts_with(BUILT_FILES);
    let file = match file_under(root, path) {
        Some(file) => file,
        // A tab from before an update asks for files that are gone: the page is no answer for one.
        None if built => return Answer::not_found(),
        None => root.join(INDEX),
    };
    match std::fs::read(&file) {
        Ok(bytes) => Answer::bytes(status("ok"), content_type(&file), bytes)
            .with_header("cache-control", if built { KEPT } else { ASKED_AGAIN }),
        Err(e) => {
            eprintln!("ns ui: {} could not be read: {e}", file.display());
            Answer::not_found()
        }
    }
}

/// What the start prints about where the app runs from: the core, each folder an environment
/// override names, the screens it serves and the ones it skipped, and whether an agent has the
/// plugin its unattended shifts need.
#[must_use]
pub fn start_lines(screens: &[String]) -> Vec<String> {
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
    lines.extend(screens.iter().cloned());
    let install = nightshift_application::app::contract::text("PLUGIN_INSTALL_URL");
    if plugin::locate().is_none() {
        lines.push(format!("The Nightshift plugin is not installed yet. Install it in your agent, then reload the page: {install}"));
    } else if plugin::integrations().is_empty() {
        let old = plugin::unusable_integrations();
        if old.is_empty() {
            lines.push(format!("No agent has the Nightshift plugin installed. The app reads records, plans and chats without it; a shift that works unattended and recovers from a crash or a usage limit needs the plugin in the agent that works it: {install}"));
        } else {
            lines.push(format!("The Nightshift copy in {} cannot run a shift: update Nightshift in the agent that will work it. The app reads records, plans and chats meanwhile: {install}", old.join(", ")));
        }
    }
    lines
}

/// What a person reads, at start and in the browser, when no screens are installed.
const MISSING_SCREENS: &str = "The app's screens are not installed beside this core, so the browser shows only this notice. Install them with ns install-ui, reinstall the app, or build the screens in a checkout with: npm run build --prefix app";

/// Open `url` in the person's browser; a browser that cannot be opened is only reported.
pub fn open_in_browser(url: &str) {
    if let Err(e) = nightshift_infra::process::open_url(url) {
        eprintln!("ns ui: the browser could not be opened: {e}; open the link yourself");
    }
}
