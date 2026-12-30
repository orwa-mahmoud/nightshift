//! The settings folders of a host's accounts. A host that takes its settings folder from a variable
//! can be signed in more than once, each time in a folder of its own: the person's usual one, and one
//! for each account they added. The host signs in there by itself, and nothing here reads the sign-in.

use std::io;
use std::path::{Path, PathBuf};

use nightshift_domain::agent_identity::Config;

use crate::crew::agents_config;
use crate::crew::worker;
use crate::host::hosts;
use crate::project::paths;
use crate::project::site::Site;
use crate::system::{env, process};

/// The folder of the person's Nightshift folder that holds the settings folders of the accounts.
const FOLDER: &str = "accounts";

/// Which settings folder of a host is looked at.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settings {
    /// The person's own folder.
    pub home: PathBuf,
    /// The settings folder of the account asked about; `None` for the one this process uses.
    pub account: Option<PathBuf>,
}

impl Settings {
    /// The settings of the account in `account`, else those this process uses; `None` when the
    /// person's folder is not known.
    #[must_use]
    pub fn of(account: Option<&Path>) -> Option<Self> {
        Some(Self {
            home: paths::home()?,
            account: account.map(Path::to_path_buf),
        })
    }

    /// Where `host` keeps its settings.
    #[must_use]
    pub fn folder(&self, host: &str) -> PathBuf {
        self.account
            .clone()
            .or_else(|| carried(host))
            .unwrap_or_else(|| self.home.join(usual_name(host)))
    }
}

/// Where `host` keeps the settings this process uses.
#[must_use]
pub fn settings_folder(host: &str) -> PathBuf {
    Settings::of(None).unwrap_or_default().folder(host)
}

/// The variable `host` takes its settings folder from; `None` for a host with one sign-in for the
/// whole computer.
#[must_use]
pub fn variable(host: &str) -> Option<String> {
    hosts::field(host, "ACCOUNT_ENV").filter(|name| !name.is_empty())
}

/// The settings folder this process was given for `host`.
#[must_use]
pub fn carried(host: &str) -> Option<PathBuf> {
    env::var_os(variable(host)?)
        .filter(|folder| !folder.is_empty())
        .map(PathBuf::from)
}

fn all_folders() -> Option<PathBuf> {
    paths::user_folder().map(|own| own.join(FOLDER))
}

/// The settings folder of the account `id` of `host`; `None` for a host that has one sign-in.
#[must_use]
pub fn folder(host: &str, id: &str) -> Option<PathBuf> {
    variable(host)?;
    all_folders().map(|all| all.join(host).join(id))
}

/// The settings folder of the connection `id` of `host`, when the person added it as an account.
#[must_use]
pub fn of(host: &str, id: &str) -> Option<PathBuf> {
    in_config(host, id, &agents_config::read_or_empty())
}

/// [`of`], as `config` says it.
#[must_use]
pub fn in_config(host: &str, id: &str, config: &Config) -> Option<PathBuf> {
    config
        .host(host)
        .filter(|note| note.is_account(id))
        .and_then(|_| folder(host, id))
}

/// What the environment of `host` gains to run on the connection `id`, as `config` says it, when it
/// is an account: its settings folder, and any key this process carries emptied, since the host
/// would use that before the account's own sign-in.
#[must_use]
pub fn environment(host: &str, id: &str, config: &Config) -> Vec<(String, String)> {
    let Some((name, folder)) = variable(host).zip(in_config(host, id, config)) else {
        return Vec::new();
    };
    let mut env = vec![(name, folder.display().to_string())];
    env.extend(hosts::emptied(host, "KEY_ENV"));
    env
}

/// The settings folder of the account the shift of `site` runs on, when it runs on one of `host`.
#[must_use]
pub fn of_shift(site: &Site, host: &str) -> Option<PathBuf> {
    of(host, &worker::connection(site, host)?)
}

/// How a record names the connection the shift of `site` runs on as `host`: the one its worker was
/// started on, else the account this process works in; `None` for the host's default one.
#[must_use]
pub fn told_of_shift(site: &Site, host: &str) -> Option<String> {
    worker::connection(site, host)
        .or_else(|| carried_account(host))
        .and_then(|id| agents_config::told(host, &id))
}

/// The account of `host` whose settings folder this process was given.
fn carried_account(host: &str) -> Option<String> {
    let (given, all) = carried(host).zip(all_folders())?;
    let id = given.strip_prefix(all.join(host)).ok()?;
    id.to_str().filter(|id| !id.is_empty()).map(str::to_owned)
}

/// The host one of whose accounts keeps the file or folder `at`, which is written out in full.
#[must_use]
pub fn holder(at: &Path) -> Option<&'static str> {
    let all = crate::system::fs::resolved_or_same(&all_folders()?);
    hosts::names()
        .into_iter()
        .find(|host| at.starts_with(all.join(host)))
}

/// Make the settings folder of the account `id` of `host`; a host may refuse to start on one that is
/// not there.
///
/// # Errors
/// The folder cannot be made.
pub fn make(host: &str, id: &str) -> io::Result<()> {
    folder(host, id).map_or(Ok(()), crate::system::fs::create_dir_all)
}

/// What stands before a command of `host` in a terminal for it to run as the account `id`; nothing
/// for a connection that is no account.
#[must_use]
pub fn terminal_prefix(host: &str, id: Option<&str>) -> String {
    let own = id.and_then(|id| of(host, id));
    let Some((name, folder)) = variable(host).zip(own) else {
        return String::new();
    };
    if cfg!(windows) {
        let folder = process::powershell_literal(&folder.to_string_lossy());
        format!("$env:{name} = {folder}; ")
    } else {
        format!("{name}={} ", paths::as_argument(&folder))
    }
}

/// What a person runs in a terminal to sign `host` in as its account `id`, or as itself for a
/// connection that is no account; `None` for a host with no CLI.
#[must_use]
pub fn sign_in_command(host: &str, id: Option<&str>) -> Option<String> {
    let command = hosts::sign_in_command(host)?;
    Some(terminal_prefix(host, id) + &command)
}

/// What a person calls `host`, and the account `id` of it by the name they gave it.
#[must_use]
pub fn title(host: &str, id: Option<&str>) -> String {
    let agent = crate::host_registry::title(host);
    id.map_or_else(
        || agent.clone(),
        |id| {
            let config = agents_config::read_or_empty();
            let label = config
                .host(host)
                .and_then(|note| note.connection(id)?.label.clone());
            format!("{agent} ({})", label.as_deref().unwrap_or(id))
        },
    )
}

/// The accounts the person added to `host`, by id, each with its settings folder.
#[must_use]
pub fn added(host: &str) -> Vec<(String, PathBuf)> {
    let config = agents_config::read_or_empty();
    let Some(note) = config.host(host) else {
        return Vec::new();
    };
    note.connections
        .iter()
        .filter_map(|(id, _)| Some((id.clone(), in_config(host, id, &config)?)))
        .collect()
}

/// The settings `host` works with: those this process uses, the person's usual ones, then each
/// account's.
#[must_use]
pub fn settings_of_all(host: &str) -> Vec<Settings> {
    let usual = is_an_accounts(host).then(|| paths::home().map(|home| home.join(usual_name(host))));
    let accounts = added(host).into_iter().map(|(_, folder)| folder);
    std::iter::once(None)
        .chain(usual.flatten().into_iter().chain(accounts).map(Some))
        .filter_map(|account| Settings::of(account.as_deref()))
        .collect()
}

/// The name of the settings folder `host` keeps under the person's own.
fn usual_name(host: &str) -> String {
    hosts::field(host, "SETTINGS_DIR").unwrap_or_default()
}

/// The settings folders `host` works in: the one this process uses, then each account's.
#[must_use]
pub fn settings_folders(host: &str) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = Vec::new();
    for folder in settings_of_all(host).iter().map(|at| at.folder(host)) {
        if !all.contains(&folder) {
            all.push(folder);
        }
    }
    all
}

/// Work on `host` as the connection `id` from now on, here and in what this process starts: an
/// account in its own settings folder, any other connection in the person's usual one.
pub fn take_on(host: &str, id: &str) {
    let account = of(host, id);
    if account.is_some() || is_an_accounts(host) {
        go_back(host, account);
    }
}

/// Work on `host` in the settings folder `given` again, as [`carried`] named it.
pub fn go_back(host: &str, given: Option<PathBuf>) {
    let Some(name) = variable(host) else {
        return;
    };
    match given {
        Some(folder) => env::set_var(name, folder),
        None => env::remove_var(name),
    }
}

/// Whether the settings folder this process was given for `host` is one of an account's.
fn is_an_accounts(host: &str) -> bool {
    carried(host)
        .zip(all_folders())
        .is_some_and(|(given, all)| given.starts_with(all))
}

/// Work in the person's usual settings folders, whichever account this process was started from.
pub fn leave() {
    for host in hosts::names() {
        if is_an_accounts(host) {
            go_back(host, None);
        }
    }
}
