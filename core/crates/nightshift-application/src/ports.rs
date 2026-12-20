//! The ports the application operations reach storage and outside capabilities through. The
//! infrastructure crate is the adapter behind each; an operation names the port, never the file
//! or the process behind it.

use nightshift_domain::events::{Kind, Merged};
use nightshift_domain::lifecycle::FileClass;
use nightshift_domain::roster::KeyKind;
use nightshift_infra::attestation::{HeldKey, Vault};
use nightshift_infra::site::Site;
use serde_json::{Map, Value};

/// A shift's append-only event logs.
pub trait Events {
    /// Append an event of `kind` to `writer`'s own stream.
    fn record(&self, writer: &str, kind: Kind, worker: &str, item: &str, reason: &str);
    /// Every stream of the shift, merged: each event once, conflicting ids flagged.
    fn read(&self) -> Merged;
}

/// Ed25519 signatures: a person's or an agent's own keys, made, held and used where only they can
/// reach them, and anyone's signature checked against the public key the roster holds.
pub trait Signatures {
    /// Make a new key for `person` and keep its private half.
    ///
    /// # Errors
    /// The key cannot be made or kept.
    fn generate(
        &self,
        person: &str,
        kind: KeyKind,
        label: &str,
        session: Option<&str>,
    ) -> Result<HeldKey, String>;
    /// The keys whose private half is held.
    ///
    /// # Errors
    /// The index of held keys cannot be read.
    fn held(&self) -> Result<Vec<HeldKey>, String>;
    /// Sign `data` under `namespace` with `key`.
    ///
    /// # Errors
    /// The key cannot be read, or signing fails.
    fn sign(&self, key: &HeldKey, namespace: &str, data: &[u8]) -> Result<String, String>;
    /// Whether `signature` is `public_key`'s over exactly `data` under `namespace`.
    ///
    /// # Errors
    /// No signature can be checked at all.
    fn verify(
        &self,
        public_key: &str,
        namespace: &str,
        data: &[u8],
        signature: &str,
    ) -> Result<bool, String>;
}

/// Signatures through the system's own `ssh-keygen`, the keys in the person's vault.
pub struct SshKeygen<'a>(pub &'a Vault);

impl Signatures for SshKeygen<'_> {
    fn generate(
        &self,
        person: &str,
        kind: KeyKind,
        label: &str,
        session: Option<&str>,
    ) -> Result<HeldKey, String> {
        nightshift_infra::attestation::generate(self.0, person, kind, label, session)
    }

    fn held(&self) -> Result<Vec<HeldKey>, String> {
        nightshift_infra::attestation::held(self.0)
    }

    fn sign(&self, key: &HeldKey, namespace: &str, data: &[u8]) -> Result<String, String> {
        nightshift_infra::attestation::sign(self.0, key, namespace, data)
    }

    fn verify(
        &self,
        public_key: &str,
        namespace: &str,
        data: &[u8],
        signature: &str,
    ) -> Result<bool, String> {
        nightshift_infra::attestation::verify(public_key, namespace, data, signature)
    }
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

/// The shift's event logs on disk.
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
