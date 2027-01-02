//! Nightshift's adapters: one for each port the domain names, with what differs between macOS, Linux
//! and Windows inside it.

mod agent_records;
mod agent_sessions;
mod app_store;
mod clock;
mod computer;
mod disk_use;
mod environment;
mod file_identity;
mod files;
mod keychain;
mod load;
mod lock;
mod network;
mod open_files;
#[cfg(unix)]
mod proc_files;
mod process;
mod random;
mod record_index;
mod record_watch;
mod sqlite;
mod trash;
mod write;
mod zones;

use nightshift_domain::ports::Ports;

pub use process::keep_own_handles;

/// The adapter for every port.
#[must_use]
pub fn adapters() -> Ports {
    Ports {
        agent_records: Box::new(agent_records::Records),
        agent_sessions: agent_sessions::all(),
        app_stores: Box::new(app_store::SqliteStores),
        clock: Box::new(clock::SystemClock),
        disk: Box::new(disk_use::Blocks),
        environment: Box::new(environment::ProcessEnvironment),
        files: Box::new(files::Disk),
        folder_watch: Box::new(record_watch::Notifications),
        load: Box::new(load::SystemLoad),
        locks: Box::new(lock::FolderLocks),
        memory: Box::new(computer::SystemMemory),
        network: Box::new(network::Curl),
        open_files: Box::new(open_files::SystemOpenFiles),
        processes: Box::new(process::SystemProcesses),
        programs: Box::new(process::SystemPrograms),
        random: Box::new(random::SystemRandom),
        record_indexes: Box::new(record_index::SqliteIndexes),
        secrets: Box::new(keychain::Keychain),
        trash: Box::new(trash::SystemTrash),
    }
}
