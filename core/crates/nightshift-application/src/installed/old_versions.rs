//! The per-user store keeps every core and every set of screens it was ever given. Those nothing
//! uses any more are cleared, so updates do not pile up on disk.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use nightshift_domain::screens::Version;

use crate::host::accounts;
use crate::host::hosts;
use crate::installed::core_release;
use crate::installed::installs;
use crate::installed::screens_store;
use crate::system::process;

/// The newest versions stay whatever uses them, so the one before an update is there to go back to.
const NEWEST_KEPT: usize = 2;

/// Clears the cores and the screens nothing uses, and returns the folders removed. A folder that
/// cannot be removed is told and left.
#[must_use]
pub fn clear() -> Vec<PathBuf> {
    // Without the running programs nobody can tell which version is in use.
    let Some(running) = process::commands() else {
        return Vec::new();
    };
    let mut old = core_release::store().map_or_default(|store| {
        let held = versions_in(&store);
        let mut needed = named_by_copies();
        needed.extend(held.iter().filter(|v| runs(&running, &store, v)).cloned());
        folders(&store, unused(held, &needed))
    });
    if let Some(store) = screens_store::store() {
        match needed_screens(&store) {
            Ok(needed) => old.extend(folders(&store, unused(versions_in(&store), &needed))),
            Err(why) => eprintln!("ns ui: old screens stay: {why}"),
        }
    }
    old.retain(|folder| match crate::system::fs::remove_dir_all(folder) {
        Ok(()) => true,
        Err(e) => {
            eprintln!("ns ui: the old version at {} stays: {e}", folder.display());
            false
        }
    });
    old
}

/// Of the versions `held`, those that are neither `needed` nor among the newest.
fn unused(mut held: Vec<String>, needed: &BTreeSet<String>) -> Vec<String> {
    held.sort_by_key(|v| Version::parse(v));
    held.truncate(held.len().saturating_sub(NEWEST_KEPT));
    held.retain(|v| !needed.contains(v));
    held
}

fn folders(store: &Path, versions: Vec<String>) -> Vec<PathBuf> {
    versions.into_iter().map(|v| store.join(v)).collect()
}

/// The folders of `store` named as a version.
fn versions_in(store: &Path) -> Vec<String> {
    crate::system::fs::read_dir(store)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|e| {
            e.file_type()
                .is_ok_and(nightshift_domain::ports::files::Kind::is_dir)
        })
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|name| Version::parse(name).is_some())
        .collect()
}

/// The core each plugin copy on this computer runs, for every agent's copies and this one's own. An
/// agent keeps the versions before an update beside the one it installed, and a conversation that
/// was open then goes on with its own.
fn named_by_copies() -> BTreeSet<String> {
    hosts::names()
        .into_iter()
        .filter_map(|host| Some((hosts::adapter(host)?, accounts::settings_of_all(host))))
        .flat_map(|(adapter, all)| all.into_iter().map(move |at| adapter.install_places(&at)))
        .flat_map(|places| places.candidates)
        .chain(crate::installed::plugin::root())
        .flat_map(|root| cores_beside(&root))
        .collect()
}

/// The cores the copy at `root` and the ones beside it run.
fn cores_beside(root: &Path) -> Vec<String> {
    let mut copies = root.parent().map_or_default(installs::children);
    copies.push(root.to_path_buf());
    copies
        .iter()
        .filter_map(|copy| core_release::read(copy).ok())
        .map(|release| release.version)
        .collect()
}

/// Whether one of the `running` programs is the core `version` of `store`.
fn runs(running: &[(u32, String)], store: &Path, version: &str) -> bool {
    let folder = store.join(version);
    let folder = format!("{}{}", folder.display(), std::path::MAIN_SEPARATOR);
    running.iter().any(|(_, command)| command.contains(&folder))
}

/// The screens some core can still choose: the pinned ones, and the newest for each contract.
fn needed_screens(store: &Path) -> Result<BTreeSet<String>, String> {
    let newest: BTreeMap<String, String> = screens_store::stored(store)?
        .into_iter()
        .filter_map(|set| set.manifest.ok())
        .map(|manifest| (manifest.contract, manifest.version))
        .collect();
    Ok(newest
        .into_values()
        .chain(screens_store::pinned(store)?)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(versions: &[&str]) -> BTreeSet<String> {
        versions.iter().map(|v| (*v).to_owned()).collect()
    }

    #[test]
    fn versions_in_use_and_the_newest_two_stay() {
        let held = ["0.10.0", "0.9.0", "0.8.0", "0.7.0", "0.11.0"].map(str::to_owned);
        assert_eq!(
            unused(held.to_vec(), &set(&["0.8.0"])),
            ["0.7.0", "0.9.0"],
            "0.10.0 is newer than 0.9.0, and a copy names 0.8.0"
        );
        assert_eq!(unused(vec!["1.0.0".to_owned()], &BTreeSet::new()).len(), 0);
    }

    #[test]
    fn the_core_of_a_copy_kept_beside_the_installed_one_is_needed() {
        let cache = std::env::temp_dir().join(format!("ns-old-copies-{}", std::process::id()));
        for (copy, core) in [("0.62.1", "0.3.0"), ("0.64.0", "0.5.0")] {
            let file = cache.join(copy).join(core_release::RELEASE_FILE);
            std::fs::create_dir_all(file.parent().expect("a folder")).expect("made");
            std::fs::write(
                file,
                format!("version\t{core}\nsource\thttps://x/{{version}}\n"),
            )
            .expect("a manifest");
        }
        let needed: BTreeSet<String> = cores_beside(&cache.join("0.64.0")).into_iter().collect();
        assert_eq!(needed, set(&["0.3.0", "0.5.0"]));
        std::fs::remove_dir_all(&cache).expect("removed");
    }

    #[test]
    fn a_running_core_is_found_by_its_folder() {
        let store = Path::new("data").join("core");
        let of = |v: &str| {
            store
                .join(v)
                .join("linux-x64")
                .join("ns")
                .display()
                .to_string()
        };
        let running = [(7, format!("{} ui --port 4100", of("0.5.10")))];
        assert!(runs(&running, &store, "0.5.10"));
        assert!(!runs(&running, &store, "0.5.1"));
    }

    #[test]
    fn the_newest_screens_of_each_contract_and_the_pinned_ones_stay() {
        let store = std::env::temp_dir().join(format!("ns-old-screens-{}", std::process::id()));
        for (version, contract) in [
            ("0.1.0", "a"),
            ("0.2.0", "a"),
            ("0.3.0", "b"),
            ("0.4.0", "b"),
        ] {
            let root = store.join(version);
            std::fs::create_dir_all(&root).expect("a folder");
            std::fs::write(root.join(screens_store::INDEX), "page").expect("a page");
            let manifest = format!(r#"{{"version":"{version}","contract":"{contract}"}}"#);
            std::fs::write(root.join(screens_store::MANIFEST), manifest).expect("a manifest");
        }
        std::fs::write(screens_store::pin_file(&store), "0.1.0\n").expect("a pin");
        assert_eq!(
            needed_screens(&store),
            Ok(set(&["0.1.0", "0.2.0", "0.4.0"]))
        );
        std::fs::remove_dir_all(&store).expect("removed");
    }
}
