//! The ports the application operations reach storage and outside capabilities through. The
//! infrastructure crate is the adapter behind each; an operation names the port, never the file
//! or the process behind it.

use nightshift_domain::events::{Kind, Merged};
use nightshift_domain::lifecycle::FileClass;
use nightshift_infra::site::Site;
use serde_json::{Map, Value};

/// A run's append-only event logs.
pub trait Events {
    /// Append an event of `kind` to `writer`'s own stream.
    fn record(&self, writer: &str, kind: Kind, worker: &str, item: &str, reason: &str);
    /// Every stream of the run, merged: each event once, conflicting ids flagged.
    fn read(&self) -> Merged;
}

/// The lifecycle of the files the layout names.
pub trait Lifecycle {
    /// Every key's lifecycle.
    ///
    /// # Errors
    /// The shipped tables cannot be read or disagree.
    fn classes(&self) -> Result<Vec<FileClass>, String>;
}

/// A tool, connector or MCP server the core offers every model under every host adapter. The seam
/// is here so each one plugs in once, the same for every host; none is built in yet.
pub trait Tool {
    /// The name a model calls it by.
    fn name(&self) -> &str;
    /// Run it with `input`, a JSON object, and answer a JSON object.
    ///
    /// # Errors
    /// The tool refused the input or failed, in words a model can act on.
    fn call(&self, input: &Map<String, Value>) -> Result<Map<String, Value>, String>;
}

/// Every tool the core offers: none yet.
#[must_use]
pub fn tools() -> Vec<Box<dyn Tool>> {
    Vec::new()
}

/// The run's event logs on disk.
pub struct EventFiles<'a>(pub &'a Site);

impl Events for EventFiles<'_> {
    fn record(&self, writer: &str, kind: Kind, worker: &str, item: &str, reason: &str) {
        nightshift_infra::events::record(
            self.0,
            writer,
            nightshift_infra::events::note(kind, worker, item, reason),
        );
    }

    fn read(&self) -> Merged {
        nightshift_infra::events::read(self.0)
    }
}

/// The lifecycle table the plugin ships.
pub struct ShippedLifecycle;

impl Lifecycle for ShippedLifecycle {
    fn classes(&self) -> Result<Vec<FileClass>, String> {
        nightshift_infra::lifecycle_table()
            .map(|t| t.into_values().collect())
            .map_err(|e| e.to_string())
    }
}
