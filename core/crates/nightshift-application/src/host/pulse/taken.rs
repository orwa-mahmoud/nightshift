//! What the Coordinator is told when the owner moved or removed the item it works on.

use crate::system::fs;

use crate::project::site::Site;
use crate::project::state_dir::is_plain_file;

/// The file, in the shift's usage folder, that holds the item the owner took off while the
/// Coordinator worked it, until the Coordinator is told.
const TOLD: &str = "item-taken";

/// Record that the owner moved or removed `item`, which the Coordinator works on.
pub fn keep(site: &Site, item: &str, removed: bool) {
    let Some(dir) = site.path("usage") else {
        return;
    };
    let file = dir.join(TOLD);
    let how = if removed { "removed" } else { "moved" };
    let kept = fs::create_dir_all(&dir)
        .and_then(|()| crate::system::write::replace(&file, &format!("{how}\t{item}\n")));
    if let Err(e) = kept {
        eprintln!(
            "nightshift: the item the owner took off was not kept at {}: {e}",
            file.display()
        );
    }
}

/// The notice that the owner moved or removed the item the Coordinator works on. Empty when there
/// is nothing it was not told of already.
pub(super) fn notice(site: &Site) -> String {
    let Some(file) = site.path("usage").map(|dir| dir.join(TOLD)) else {
        return String::new();
    };
    if !is_plain_file(&file) {
        return String::new();
    }
    let text = fs::read_to_string(&file).unwrap_or_default();
    if let Err(e) = fs::remove_file(&file) {
        eprintln!("nightshift: {} was not removed: {e}", file.display());
    }
    let mut parts = text.trim().split('\t');
    let how = parts.next().unwrap_or("moved");
    let item = parts.next().unwrap_or("").trim();
    if item.is_empty() {
        return String::new();
    }
    let did = if how == "removed" { "removed" } else { "moved" };
    format!("The owner {did} item {item}, which you work on. Go on with the list as it is now.")
}
