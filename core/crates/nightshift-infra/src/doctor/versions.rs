//! Whether the plugin, its core and the app's screens belong together, and which hosts have an
//! older copy. Nothing is asked over the network: what is published is the app's last answer.

use nightshift_domain::screens::{choose, Origin as Place, Pin, Screens};

use super::{command, Act, Origin, Report};
use crate::{core_release, hosts, plugin, screens_store, updates};

pub(super) fn versions(r: &mut Report, origin: &Origin) {
    if let Some(root) = plugin::root() {
        core(r, origin, &root);
    }
    screens(r, origin);
    copies(r);
}

fn core(r: &mut Report, origin: &Origin, root: &std::path::Path) {
    let version = plugin::version(root, None);
    // A copy that carries its own core, as a checkout does, runs that one whatever it names.
    let stored = core_release::store().and_then(|s| core_release::installed_in(root, &s));
    match core_release::read(root) {
        Ok(named) if named.version != origin.core && stored.is_some() => {
            r.warn(format!(
                "plugin {version} names core {} and core {} answered",
                named.version, origin.core
            ));
            r.act(
                Act::Confirm,
                format!(
                    "start a new session, so it runs through {}",
                    command("doctor")
                ),
            );
        }
        Ok(named) if named.version == origin.core => r.fine(format!(
            "Nightshift {version} runs the core it names, {}",
            origin.core
        )),
        Ok(_) => r.fine(format!(
            "Nightshift {version} runs the core built beside it, {}",
            origin.core
        )),
        Err(e) => r.warn(e),
    }
}

fn screens(r: &mut Report, origin: &Origin) {
    let store = screens_store::store();
    let mut sets = match store
        .as_deref()
        .map_or(Ok(Vec::new()), screens_store::stored)
    {
        Ok(sets) => sets,
        Err(e) => return r.warn(e),
    };
    sets.extend(plugin::root().as_deref().and_then(screens_store::shipped));
    let pinned = match store.as_deref().map_or(Ok(None), screens_store::pinned) {
        Ok(pinned) => pinned,
        Err(e) => return r.warn(e),
    };
    let candidates: Vec<Screens> = sets.iter().map(screens_store::Installed::screens).collect();
    let choice = choose(&candidates, &origin.contract, pinned.as_deref());
    match choice.served.map(|i| &candidates[i]) {
        Some(kept) if choice.fits => r.fine(format!(
            "the app's screens {} fit this core",
            kept.version
        )),
        Some(kept) if choice.pin == Pin::Served => {
            r.warn(format!(
                "the app's screens {} are pinned and were built for another core",
                kept.version
            ));
            r.act(
                Act::Confirm,
                format!(
                    "serve the newest that fit: {}",
                    command("install-ui --unpin")
                ),
            );
        }
        Some(kept) if kept.origin == Place::Shipped => r.fine(format!(
            "the app's screens {} were built for another core; ns ui fetches ones that fit when it starts",
            kept.version
        )),
        _ => r.fine("the app's screens are not installed; ns ui fetches them when it starts"),
    }
}

fn copies(r: &mut Report) {
    let published = match updates::kept() {
        Ok(kept) => kept.and_then(|k| k.plugin),
        Err(e) => {
            r.warn(e);
            None
        }
    };
    for copy in updates::behind(published.as_deref()) {
        let title = hosts::field(copy.host, "TITLE")
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| copy.host.to_owned());
        r.warn(format!(
            "{title} has Nightshift {}, and {} is out",
            copy.version, copy.newest
        ));
        if hosts::field(copy.host, "PLUGIN_UPDATE").is_some_and(|c| !c.is_empty()) {
            r.act(
                Act::Confirm,
                format!(
                    "update it with {} --host {}",
                    command("repair hooks"),
                    copy.host
                ),
            );
            r.fix(&["repair", "hooks", "--host", copy.host]);
        } else {
            r.act(
                Act::Confirm,
                hosts::field(copy.host, "PLUGIN_UPDATE_STEPS")
                    .filter(|steps| !steps.is_empty())
                    .unwrap_or_else(|| {
                        format!("update Nightshift in {title}'s own plugin settings")
                    }),
            );
        }
    }
}
