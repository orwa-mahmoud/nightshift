//! The lease that fences the process owning a shift's conversation: six lines, the original
//! session, the host, a generation, a revival nonce, the process id and its start time.

use std::fs;

use crate::hosts;
use crate::site::Site;
use crate::state_dir::is_plain_file;

/// A lease that read and checked out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Lease {
    pub session: String,
    pub host: String,
    pub generation: u64,
    pub nonce: String,
    pub pid: String,
    pub start: String,
}

/// The lease of the site's run, when it holds exactly six lines of the expected shape.
#[must_use]
pub fn load(site: &Site) -> Option<Lease> {
    let file = site.path("lease")?;
    if !is_plain_file(&file) {
        return None;
    }
    let text = fs::read_to_string(&file).ok()?;
    let body = text.strip_suffix('\n').unwrap_or(&text);
    let lines: Vec<&str> = body
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();
    let [session, host, generation, nonce, pid, start] = lines.as_slice() else {
        return None;
    };
    if lines.iter().any(|l| l.contains('\r')) || !hosts::known(host) {
        return None;
    }
    let generation: u64 = generation
        .parse()
        .ok()
        .filter(|g| *g > 0 && generation.bytes().all(|b| b.is_ascii_digit()))?;
    let nonce_ok = nonce
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
    let pid_ok = pid.bytes().all(|b| b.is_ascii_digit());
    if !nonce_ok
        || !pid_ok
        || (pid.is_empty() && !start.is_empty())
        || (session.is_empty() && nonce.is_empty())
    {
        return None;
    }
    Some(Lease {
        session: (*session).to_owned(),
        host: (*host).to_owned(),
        generation,
        nonce: (*nonce).to_owned(),
        pid: (*pid).to_owned(),
        start: (*start).to_owned(),
    })
}
