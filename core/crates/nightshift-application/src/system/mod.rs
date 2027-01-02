//! What lies outside the program, as the operations use it: each module here words one or more of the
//! domain's ports the way the operations ask for them. Nothing else in the crate touches the disk, a
//! process, the clock or the network.

use std::sync::OnceLock;

use nightshift_domain::ports::Ports;

pub mod agent_records;
pub mod agent_sessions;
pub mod app_store;
pub mod clock;
pub mod disk_use;
pub mod download;
pub mod env;
pub mod fs;
pub mod keychain;
pub mod load;
pub mod lock;
pub mod memory;
pub mod network;
pub mod open_files;
pub mod process;
pub mod random;
pub mod record_index;
pub mod record_watch;
pub mod stdin;
pub mod trash;
pub mod write;
pub mod zones;

static PORTS: OnceLock<Ports> = OnceLock::new();

/// Give the operations the adapters they work through. The first call counts; a later one changes
/// nothing.
pub fn connect(adapters: Ports) {
    PORTS.get_or_init(|| adapters);
}

/// The adapters the program was connected to.
pub(crate) fn ports() -> &'static Ports {
    #[cfg(test)]
    connect(nightshift_infra::adapters());
    PORTS
        .get()
        .expect("the program connects its adapters before it does anything else")
}
