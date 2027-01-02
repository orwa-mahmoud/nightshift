//! What the program needs from outside itself, each need a trait: the ports. The operations work
//! through them, infrastructure holds one adapter for each, and `ns` connects the two at start.

pub mod agent_records;
pub mod agent_sessions;
pub mod app_store;
pub mod clock;
pub mod disk;
pub mod environment;
pub mod files;
pub mod folder_watch;
pub mod load;
pub mod locks;
pub mod memory;
pub mod network;
pub mod open_files;
pub mod processes;
pub mod programs;
pub mod random;
pub mod record_index;
pub mod secrets;
pub mod trash;

/// One adapter for every port.
pub struct Ports {
    pub agent_records: Box<dyn agent_records::AgentRecords>,
    /// One for each agent.
    pub agent_sessions: Vec<Box<dyn agent_sessions::AgentSessions>>,
    pub app_stores: Box<dyn app_store::AppStores>,
    pub clock: Box<dyn clock::Clock>,
    pub disk: Box<dyn disk::DiskUse>,
    pub environment: Box<dyn environment::Environment>,
    pub files: Box<dyn files::Files>,
    pub folder_watch: Box<dyn folder_watch::FolderWatch>,
    pub load: Box<dyn load::Load>,
    pub locks: Box<dyn locks::Locks>,
    pub memory: Box<dyn memory::Memory>,
    pub network: Box<dyn network::Network>,
    pub open_files: Box<dyn open_files::OpenFiles>,
    pub processes: Box<dyn processes::Processes>,
    pub programs: Box<dyn programs::Programs>,
    pub random: Box<dyn random::Random>,
    pub record_indexes: Box<dyn record_index::RecordIndexes>,
    pub secrets: Box<dyn secrets::Secrets>,
    pub trash: Box<dyn trash::Trash>,
}
