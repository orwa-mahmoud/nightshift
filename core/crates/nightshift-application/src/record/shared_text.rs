//! What this project's shared records say of the computer they were written on. A record Git shares
//! names the project's paths from the project's folder, the person's other paths from `~`, and each
//! conversation by its label, whose id stays in the project's runtime folder. A record that stays
//! on this computer keeps the text it was given.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use nightshift_domain::shared_text::{label_for, Labels, Writer};
use serde_json::Value;

use crate::filing::archive;
use crate::host::conversations;
use crate::host::hosts;
use crate::host::observed::{remembered, transcript_of};
use crate::project::paths;
use crate::project::site::Site;

/// Writes the text of one project's shared records.
pub struct Shared<'a> {
    site: &'a Site,
    writer: Writer,
    labels: Labels,
}

impl<'a> Shared<'a> {
    /// The writer of `site`'s shared records.
    #[must_use]
    pub fn of(site: &'a Site) -> Self {
        Self {
            site,
            writer: Writer::new(
                &paths::project_names(site.workspace()),
                &paths::home_names(),
                hosts::conversation_words(),
            ),
            labels: conversations::known(site),
        }
    }

    /// The writer for the record at `path`; `None` when Git shares no such record.
    #[must_use]
    pub fn at(site: &'a Site, path: &Path) -> Option<Self> {
        archive::shares(site, path).then(|| Self::of(site))
    }

    /// `text` with its paths as a shared record writes them, and its conversations as they are.
    #[must_use]
    pub fn paths(&self, text: &str) -> String {
        self.writer.paths(text)
    }

    /// `text` as a shared record holds it. A conversation it names for the first time is kept with
    /// the label it gets.
    pub fn text(&mut self, text: &str) -> String {
        let placed = self.writer.paths(text);
        for (id, host) in self.conversations(&placed) {
            if self.labels.contains_key(&id) {
                continue;
            }
            let host = if host.is_empty() {
                transcript_of(&id).map_or_default(|t| hosts::keeping(&t))
            } else {
                host
            };
            let label = conversations::remember(self.site, &host, &id).unwrap_or_else(|e| {
                eprintln!(
                    "ns: a conversation cannot be opened from its label, which was not kept: {e}"
                );
                let taken: Vec<&str> = self.labels.values().map(String::as_str).collect();
                label_for(&id, &taken)
            });
            self.labels.insert(id, label);
        }
        self.writer.named(&placed, &self.labels)
    }

    /// The conversations `placed` names by their ids, each with its host where the text says.
    fn conversations(&self, placed: &str) -> BTreeMap<String, String> {
        self.writer.conversations(placed, &self.labels, &remembered)
    }

    /// `value` with every text in it as a shared record holds it.
    pub fn value(&mut self, value: Value) -> Value {
        match value {
            Value::String(text) => Value::String(self.text(&text)),
            Value::Array(all) => all.into_iter().map(|v| self.value(v)).collect(),
            Value::Object(fields) => fields
                .into_iter()
                .map(|(name, v)| (name, self.value(v)))
                .collect(),
            other => other,
        }
    }

    /// Whether `text` holds a path of this computer, and how many conversations it names by id.
    #[must_use]
    pub fn holds(&self, text: &str) -> (bool, usize) {
        let placed = self.writer.paths(text);
        let named = self.conversations(&placed).len();
        (placed != text, named)
    }
}

/// `now` as the record at `path` keeps it in place of `was`: a line `was` holds already stays as it
/// is, and any other is written as [`kept`] writes it.
#[must_use]
pub fn revised(site: &Site, path: &Path, was: &str, now: &str) -> String {
    let Some(mut shared) = Shared::at(site, path) else {
        return now.to_owned();
    };
    let held: HashSet<&str> = was.lines().collect();
    now.split_inclusive('\n')
        .map(|line| {
            if held.contains(line.trim_end_matches(['\r', '\n'])) {
                line.to_owned()
            } else {
                shared.text(line)
            }
        })
        .collect()
}

/// `text` as the record at `path` keeps it: as given where the record stays on this computer.
#[must_use]
pub fn kept(site: &Site, path: &Path, text: &str) -> String {
    Shared::at(site, path).map_or_else(|| text.to_owned(), |mut shared| shared.text(text))
}
