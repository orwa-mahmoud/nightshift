//! How a browser signs in to the app. `ns ui` prints and opens a link with a code in it: proof that
//! the key made it, for this server alone, good for one browser, once. The page gives the code back
//! for a session of its own, two random words this server keeps until it stops:
//!
//! - the session, which the page sends in a header with each call;
//! - the pass, which stands in the address of what a browser loads by itself (an image, a record's
//!   file, the live stream) and opens nothing else.
//!
//! The browser keeps both in the storage of the page's own address, port included, and adds neither
//! to any request by itself, so a page another program serves on another port of this computer gets
//! nothing to take. A cookie would go to every port. Two apps have two storages, so signing in to
//! one leaves the other as it is.

use std::collections::BTreeSet;
use std::sync::{Mutex, MutexGuard, PoisonError};

use nightshift_application::app::contract::{path_match, value};
use nightshift_application::record::ids;
use nightshift_domain::{base64, keyed_digest};

use crate::guard::keys_match;

/// What the proof in a code is for, so it is worth nothing anywhere else.
const PURPOSE: &str = "nightshift-ui-sign-in";
/// The random bytes in a code, a session and a pass.
const BYTES: usize = 32;
/// What parts a code's random word from its proof; neither can hold it.
const BETWEEN: char = '.';
/// What a browser loads by itself, which a pass opens: a table of the contract and a key in it.
const BY_ITSELF: [(&str, &str); 5] = [
    ("API_PATHS", "events"),
    ("SHIFT_PATHS", "image"),
    ("SHIFT_PATHS", "recordFile"),
    ("CHAT_PATHS", "attachment"),
    ("SETTINGS_PATHS", "background"),
];

fn random() -> Result<String, String> {
    ids::secret(BYTES).map(|b| base64::encode_url(&b))
}

fn proof(key: &str, port: u16, word: &str) -> String {
    keyed_digest::hex(
        key.as_bytes(),
        format!("{PURPOSE}\n{port}\n{word}").as_bytes(),
    )
}

/// A code that signs one browser in to the server on `port` that holds `key`.
///
/// # Errors
/// The system gives no random bytes.
pub fn code(key: &str, port: u16) -> Result<String, String> {
    let word = random()?;
    let proof = proof(key, port, &word);
    Ok(format!("{word}{BETWEEN}{proof}"))
}

/// What a browser signed in with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub session: String,
    pub pass: String,
}

/// The browsers signed in to this server, and the codes they used.
#[derive(Default)]
pub struct SignIns {
    used: Mutex<BTreeSet<String>>,
    sessions: Mutex<Vec<Session>>,
}

fn held<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

impl SignIns {
    /// The session `code` is good for on the server on `port` that holds `key`; `None` for a code
    /// that key did not make for this server, or one a browser used before.
    ///
    /// # Errors
    /// The system gives no random bytes.
    pub fn redeem(&self, code: &str, key: &str, port: u16) -> Result<Option<Session>, String> {
        let Some((word, given)) = code.split_once(BETWEEN) else {
            return Ok(None);
        };
        if !keys_match(Some(given), &proof(key, port, word)) {
            return Ok(None);
        }
        let session = Session {
            session: random()?,
            pass: random()?,
        };
        if !held(&self.used).insert(word.to_owned()) {
            return Ok(None);
        }
        held(&self.sessions).push(session.clone());
        Ok(Some(session))
    }

    fn any(&self, given: &str, word: fn(&Session) -> &str) -> bool {
        held(&self.sessions)
            .iter()
            .fold(false, |found, s| found | keys_match(Some(given), word(s)))
    }

    /// Whether `given` is a signed-in browser's session.
    #[must_use]
    pub fn is_session(&self, given: &str) -> bool {
        self.any(given, |s| &s.session)
    }

    /// Whether `given` is a signed-in browser's pass.
    #[must_use]
    pub fn is_pass(&self, given: &str) -> bool {
        self.any(given, |s| &s.pass)
    }
}

/// Whether a browser loads the API path `path` by itself.
#[must_use]
pub fn is_loaded(path: &str) -> bool {
    BY_ITSELF
        .iter()
        .any(|(table, key)| path_match(value(table, key), path).is_some())
}

#[cfg(test)]
mod tests {
    use super::{code, is_loaded, SignIns};

    const KEY: &str = "k3y";

    #[test]
    fn a_code_signs_one_browser_in_once_on_the_server_it_was_made_for() {
        nightshift_application::connect(nightshift_infra::adapters());
        let here = SignIns::default();
        let made = code(KEY, 4100).expect("a code");
        assert!(!made.contains(KEY));
        for (key, port) in [("other", 4100), (KEY, 4101)] {
            assert_eq!(here.redeem(&made, key, port), Ok(None));
        }
        let first = here.redeem(&made, KEY, 4100).expect("random").expect("in");
        assert_eq!(here.redeem(&made, KEY, 4100), Ok(None), "used");
        let next = code(KEY, 4100).expect("a code");
        let second = here.redeem(&next, KEY, 4100).expect("random").expect("in");
        for s in [&first, &second] {
            assert!(here.is_session(&s.session) && here.is_pass(&s.pass));
            assert!(!here.is_session(&s.pass) && !here.is_pass(&s.session));
            assert!(!SignIns::default().is_session(&s.session), "another server");
        }
    }

    #[test]
    fn a_pass_is_for_what_a_browser_loads_by_itself() {
        assert!(is_loaded("/api/events"));
        assert!(is_loaded(
            "/api/projects/p1/shifts/s1/images/01-a/before.png"
        ));
        assert!(!is_loaded("/api/projects"));
        assert!(!is_loaded("/api/projects/p1/shifts/s1"));
    }
}
