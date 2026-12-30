//! The conversations of a project behind the short labels its shared records name them by: one
//! private file in the project's runtime folder, a line for each, `label<TAB>host<TAB>id`. A later
//! line for the same id says which host it is of, where the one before it could not.

use crate::system::fs;
use std::io;

use nightshift_domain::shared_text::{label_for, labels, stands_out, Labels};

use crate::host::hosts;
use crate::host::observed::transcript_named;
use crate::project::site::Site;

/// One conversation the project's records name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conversation {
    pub label: String,
    /// The host it is of; empty when no record said.
    pub host: String,
    pub id: String,
}

/// Every conversation `site` has a label for, in the order they were first seen.
#[must_use]
pub fn all(site: &Site) -> Vec<Conversation> {
    let text = site
        .path("conversations")
        .and_then(|file| fs::read_to_string(file).ok())
        .unwrap_or_default();
    let mut out: Vec<Conversation> = Vec::new();
    for line in text.lines() {
        let mut fields = line.split('\t').map(str::to_owned);
        let (Some(label), Some(host), Some(id)) = (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        match out.iter_mut().find(|c| c.id == id) {
            Some(known) if known.host.is_empty() => known.host = host,
            Some(_) => {}
            None => out.push(Conversation { label, host, id }),
        }
    }
    out
}

/// Each conversation's label, by its id.
#[must_use]
pub fn known(site: &Site) -> Labels {
    all(site).into_iter().map(|c| (c.id, c.label)).collect()
}

/// The conversations `named` stands for: the one with that label or id, or, for a label another
/// record cut longer or shorter, each one it could be. One the project never kept is looked for among
/// the transcripts this computer remembers.
#[must_use]
pub fn named(site: &Site, named: &str) -> Vec<Conversation> {
    let all = all(site);
    let exact = all.iter().find(|c| c.label == named || c.id == named);
    if let Some(one) = exact {
        return vec![one.clone()];
    }
    let alike: Vec<Conversation> = all.into_iter().filter(|c| labels(named, &c.id)).collect();
    if !alike.is_empty() {
        return alike;
    }
    transcript_named(named)
        .into_iter()
        .map(|(id, transcript)| Conversation {
            label: named.to_owned(),
            host: hosts::keeping(&transcript),
            id,
        })
        .collect()
}

/// Keep the conversation `id` of `host`, and answer its label. One the project knows keeps the
/// label it has; an id too short to be anybody's stays its own label.
///
/// # Errors
/// The record cannot be written.
pub fn remember(site: &Site, host: &str, id: &str) -> io::Result<String> {
    if !stands_out(id) || id.contains(['\t', '\n', '\r']) {
        return Ok(id.to_owned());
    }
    let all = all(site);
    let known = all.iter().find(|c| c.id == id);
    let label = match known {
        Some(c) if host.is_empty() || !c.host.is_empty() => return Ok(c.label.clone()),
        Some(c) => c.label.clone(),
        None => {
            let taken: Vec<&str> = all.iter().map(|c| c.label.as_str()).collect();
            label_for(id, &taken)
        }
    };
    if let Some(file) = site.path("conversations") {
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir)?;
        }
        crate::system::write::append(&file, &format!("{label}\t{host}\t{id}\n"))?;
    }
    Ok(label)
}
