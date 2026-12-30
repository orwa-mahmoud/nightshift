//! Whether the plugin, its core and the app's screens belong together, and which hosts have an
//! older copy. Nothing is asked over the network: what is published is the app's last answer.

use crate::record::said::said;
use nightshift_domain::agent_identity::Seat;
use nightshift_domain::screens::{choose, Origin as Place, Pin, Screens};

use super::{command, Act, Origin, Report};
use crate::host::accounts;
use crate::host::hosts;
use crate::installed::core_release;
use crate::installed::plugin;
use crate::installed::screens_store;
use crate::installed::updates;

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
            r.warn(said!(
                "coreMismatch",
                "plugin {version} names core {named} and core {core} answered",
                version = version,
                named = named.version,
                core = origin.core
            ));
            r.act(
                Act::Confirm,
                said!(
                    "coreMismatch",
                    "start a new session, so it runs through {command}",
                    command = command("doctor")
                ),
            );
        }
        Ok(named) if named.version == origin.core => r.fine(said!(
            "coreNamed",
            "Nightshift {version} runs the core it names, {core}",
            version = version,
            core = origin.core
        )),
        Ok(_) => r.fine(said!(
            "coreBeside",
            "Nightshift {version} runs the core built beside it, {core}",
            version = version,
            core = origin.core
        )),
        Err(e) => r.warn(said!("coreUnreadable", "{why}", why = e)),
    }
}

fn screens(r: &mut Report, origin: &Origin) {
    let store = screens_store::store();
    let mut sets = match store
        .as_deref()
        .map_or(Ok(Vec::new()), screens_store::stored)
    {
        Ok(sets) => sets,
        Err(e) => return r.warn(said!("screensUnreadable", "{why}", why = e)),
    };
    sets.extend(plugin::root().as_deref().and_then(screens_store::shipped));
    let pinned = match store.as_deref().map_or(Ok(None), screens_store::pinned) {
        Ok(pinned) => pinned,
        Err(e) => return r.warn(said!("screensPinUnreadable", "{why}", why = e)),
    };
    let candidates: Vec<Screens> = sets.iter().map(screens_store::Installed::screens).collect();
    let choice = choose(&candidates, &origin.contract, pinned.as_deref());
    match choice.served.map(|i| &candidates[i]) {
        Some(kept) if choice.fits => r.fine(said!(
            "screensFit",
            "the app's screens {version} fit this core",
            version = kept.version
        )),
        Some(kept) if choice.pin == Pin::Served => {
            r.warn(said!(
                "screensPinned",
                "the app's screens {version} are pinned and were built for another core",
                version = kept.version
            ));
            r.act(
                Act::Confirm,
                said!(
                    "screensPinned",
                    "serve the newest that fit: {command}",
                    command = command("install-ui --unpin")
                ),
            );
        }
        Some(kept) if kept.origin == Place::Shipped => r.fine(said!(
            "screensForOtherCore",
            "the app's screens {version} were built for another core; ns ui fetches ones that fit when it starts",
            version = kept.version
        )),
        _ => r.fine(said!(
            "screensMissing",
            "the app's screens are not installed; ns ui fetches them when it starts"
        )),
    }
}

fn copies(r: &mut Report) {
    let published = match updates::kept() {
        Ok(kept) => kept.and_then(|k| k.plugin),
        Err(e) => {
            r.warn(said!("updatesUnreadable", "{why}", why = e));
            None
        }
    };
    for copy in updates::behind(published.as_deref()) {
        let title = accounts::title(copy.host, copy.connection.as_deref());
        let place = Seat {
            connection: copy.connection.clone(),
            ..Seat::legacy(copy.host, None, None)
        }
        .place();
        r.warn(said!(
            "pluginBehind",
            "{agent} has Nightshift {version}, and {newest} is out",
            agent = title,
            version = copy.version,
            newest = copy.newest
        ));
        if hosts::field(copy.host, "PLUGIN_UPDATE").is_some_and(|c| !c.is_empty()) {
            r.act(
                Act::Confirm,
                said!(
                    "pluginBehind",
                    "update it with {command} --host {host}",
                    command = command("repair hooks"),
                    host = place
                ),
            );
            r.fix(&["repair", "hooks", "--host", &place]);
        } else {
            r.act(
                Act::Confirm,
                hosts::field(copy.host, "PLUGIN_UPDATE_STEPS")
                    .filter(|steps| !steps.is_empty())
                    .map_or_else(
                        || {
                            said!(
                                "updateByHand",
                                "update Nightshift in {agent}'s own plugin settings",
                                agent = title
                            )
                        },
                        |steps| super::host_said("updateSteps", copy.host, steps),
                    ),
            );
        }
    }
}
