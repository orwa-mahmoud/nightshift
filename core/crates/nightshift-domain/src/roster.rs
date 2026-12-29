//! The workspace's key roster: every person's public keys, appended and never rewritten, each
//! entry signed by the key that vouches for it. A key is trusted through the person's own trust
//! store: a fingerprint they compared by hand, the first key the computer saw for that person
//! unless the project trusts only keys confirmed by hand, or a chain of entries signed by keys
//! trusted that way at the time each was written. An incoming roster, a Git author or a claimed
//! name alone never establishes trust. A revoked key, a later key under a known name, and two
//! keys of one name first seen together are not trusted by themselves.

use std::collections::BTreeMap;

use serde_json::{json, Map, Value};
use sha2::{Digest as _, Sha256};

use crate::calendar::utc_epoch;
use crate::json::{optional_text_field, text_field};

/// The signature namespace of a roster entry, apart from an action's so neither stands for the other.
pub const NAMESPACE: &str = "nightshift-roster";
/// The version of an entry's canonical form.
pub const VERSION: i64 = 1;

/// What an entry does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    /// Names the workspace every action binds to.
    Workspace,
    /// Adds a key.
    Register,
    /// A trusted key of the same person vouches for a key already registered.
    Endorse,
    /// Ends a key from the entry's time on.
    Revoke,
}

impl Op {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Workspace => "workspace",
            Self::Register => "register",
            Self::Endorse => "endorse",
            Self::Revoke => "revoke",
        }
    }

    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        [Self::Workspace, Self::Register, Self::Endorse, Self::Revoke]
            .into_iter()
            .find(|o| o.word() == word)
    }
}

/// Whose key it is: a person's device, or an agent's scoped grant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyKind {
    Device,
    Agent,
}

impl KeyKind {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Device => "device",
            Self::Agent => "agent",
        }
    }

    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        [Self::Device, Self::Agent]
            .into_iter()
            .find(|k| k.word() == word)
    }
}

/// What an agent's key may sign, for which session, and until when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grant {
    /// The action keys it may sign; none is nothing.
    pub actions: Vec<String>,
    /// A UTC moment; `None` lasts until revoked.
    pub until: Option<String>,
    /// The agent session the key belongs to.
    pub session: String,
    /// The person's delegation it carries out, when one.
    pub delegation: Option<String>,
}

impl Grant {
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({ "actions": self.actions, "until": self.until, "session": self.session, "delegation": self.delegation })
    }

    fn from_json(v: &Value) -> Result<Self, String> {
        let actions = v["actions"]
            .as_array()
            .and_then(|all| {
                all.iter()
                    .map(|a| a.as_str().map(str::to_owned))
                    .collect::<Option<Vec<_>>>()
            })
            .ok_or("a grant's actions must be a list of action keys")?;
        Ok(Self {
            actions,
            until: optional_text_field(v, "until")?,
            session: text_field(v, "session")?,
            delegation: optional_text_field(v, "delegation")?,
        })
    }
}

/// One roster entry, without its signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    /// A UTC moment.
    pub at: String,
    pub op: Op,
    /// The workspace's id, on a workspace entry; empty otherwise.
    pub workspace: String,
    /// The key the entry is about; empty on a workspace entry.
    pub key_id: String,
    pub person: String,
    /// The key itself, as an OpenSSH public key line, on a registration.
    pub public_key: String,
    pub kind: KeyKind,
    pub label: String,
    pub grant: Option<Grant>,
    /// The out-of-band confirmation a recovery registration names.
    pub recovery: Option<String>,
    /// On a revocation: from when control of the key is in doubt.
    pub uncertain_since: Option<String>,
    /// On a revocation: the key that takes its place.
    pub replaced_by: Option<String>,
    /// The key whose signature the entry carries; empty on a workspace entry.
    pub signed_by: String,
}

impl Entry {
    /// The entry as the object its signature covers.
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "v": VERSION, "id": self.id, "at": self.at, "op": self.op.word(),
            "workspace": self.workspace, "keyId": self.key_id, "person": self.person,
            "publicKey": self.public_key, "kind": self.kind.word(), "label": self.label,
            "grant": self.grant.as_ref().map(Grant::to_json), "recovery": self.recovery,
            "uncertainSince": self.uncertain_since, "replacedBy": self.replaced_by,
            "signedBy": self.signed_by,
        })
    }

    /// The bytes a signature covers.
    #[must_use]
    pub fn canonical(&self) -> String {
        crate::json::canonical(&self.to_json())
    }

    /// An entry read back.
    ///
    /// # Errors
    /// A field missing or of the wrong shape, or a version this core does not read.
    pub fn from_json(v: &Value) -> Result<Self, String> {
        if v.get("v").and_then(Value::as_i64) != Some(VERSION) {
            return Err(format!("an entry of a version other than {VERSION}"));
        }
        let op = Op::parse(&text_field(v, "op")?).ok_or("an entry with an unknown op")?;
        let kind =
            KeyKind::parse(&text_field(v, "kind")?).ok_or("an entry with an unknown kind")?;
        let grant = match v.get("grant") {
            None | Some(Value::Null) => None,
            Some(g) => Some(Grant::from_json(g)?),
        };
        Ok(Self {
            id: text_field(v, "id")?,
            at: text_field(v, "at")?,
            op,
            workspace: text_field(v, "workspace")?,
            key_id: text_field(v, "keyId")?,
            person: text_field(v, "person")?,
            public_key: text_field(v, "publicKey")?,
            kind,
            label: text_field(v, "label")?,
            grant,
            recovery: optional_text_field(v, "recovery")?,
            uncertain_since: optional_text_field(v, "uncertainSince")?,
            replaced_by: optional_text_field(v, "replacedBy")?,
            signed_by: text_field(v, "signedBy")?,
        })
    }
}

/// One line of the roster: an entry and the signature over its canonical form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub entry: Entry,
    pub signature: Option<String>,
}

impl Line {
    /// The line as written, without its newline.
    #[must_use]
    pub fn text(&self) -> String {
        let mut m = Map::new();
        m.insert("entry".into(), self.entry.to_json());
        m.insert(
            "signature".into(),
            self.signature.clone().map_or(Value::Null, Value::String),
        );
        crate::json::canonical(&Value::Object(m))
    }

    /// A line read back.
    ///
    /// # Errors
    /// The line is not JSON, or its entry is not one.
    pub fn parse(text: &str) -> Result<Self, String> {
        let v: Value = serde_json::from_str(text).map_err(|e| format!("not JSON: {e}"))?;
        Ok(Self {
            entry: Entry::from_json(&v["entry"])?,
            signature: optional_text_field(&v, "signature")?,
        })
    }
}

/// The SHA-256 of an OpenSSH public key's blob, the second field of its line.
fn blob_digest(public_key: &str) -> Option<[u8; 32]> {
    let blob = public_key.split_whitespace().nth(1)?;
    let bytes = crate::base64::decode(blob)?;
    Some(Sha256::digest(&bytes).into())
}

/// The key's fingerprint as OpenSSH prints it, `SHA256:` and unpadded base64.
#[must_use]
pub fn fingerprint(public_key: &str) -> Option<String> {
    let digest = blob_digest(public_key)?;
    Some(format!(
        "SHA256:{}",
        crate::base64::encode(&digest).trim_end_matches('=')
    ))
}

/// The key's id: `k` and the first sixteen hex digits of its blob's SHA-256.
#[must_use]
pub fn key_id(public_key: &str) -> Option<String> {
    let digest = blob_digest(public_key)?;
    Some(format!(
        "k{}",
        digest[..8].iter().fold(String::new(), |mut out, b| {
            use std::fmt::Write as _;
            put!(out, "{b:02x}");
            out
        })
    ))
}

/// Who vouched for a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Authorization {
    /// An entry signed by this key, trusted when it was written.
    By(String),
    /// A recovery registration, trusted only through a fingerprint compared by hand.
    Recovery,
}

/// One key as the roster and the person's trust store establish it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    pub key_id: String,
    pub person: String,
    pub public_key: String,
    pub fingerprint: String,
    pub kind: KeyKind,
    pub label: String,
    pub added_at: String,
    pub added: i64,
    pub grant: Option<Grant>,
    pub revoked_at: Option<String>,
    pub revoked: Option<i64>,
    pub uncertain_since: Option<i64>,
    pub replaced_by: Option<String>,
    pub authorized_by: Option<Authorization>,
    /// The person compared this key's fingerprint out of band.
    pub trusted_by_me: bool,
    /// The computer that reads the roster first saw this key, and no other, for the person.
    pub first_seen: bool,
    /// From when the person's trust reaches it, by hand, as first seen, or through a chain;
    /// `None` when it does not.
    pub trusted_from: Option<i64>,
}

impl Key {
    /// Whether the key was revoked at or before `at`.
    #[must_use]
    pub fn revoked_by(&self, at: i64) -> bool {
        self.revoked.is_some_and(|r| r <= at)
    }

    /// Whether the person's trust reached the key by `at` and it stood then.
    #[must_use]
    pub fn trusted_at(&self, at: i64) -> bool {
        self.trusted_from.is_some_and(|t| t <= at) && !self.revoked_by(at)
    }
}

/// A fingerprint the person compared by hand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandTrust {
    pub key_id: String,
    pub fingerprint: String,
}

/// The first key a computer saw for a person, remembered beside the hand trust.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirstSeen {
    pub person: String,
    pub key_id: String,
    pub fingerprint: String,
}

/// The roster as read: its keys, the workspace it names and what in it does not hold.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Roster {
    pub workspace: Option<String>,
    pub keys: Vec<Key>,
    /// Entries that do not hold, each with why.
    pub problems: Vec<String>,
}

impl Roster {
    #[must_use]
    pub fn key(&self, key_id: &str) -> Option<&Key> {
        self.keys.iter().find(|k| k.key_id == key_id)
    }
}

/// The public key of every registration, by key id: what a signature on an entry is checked against.
#[must_use]
pub fn public_keys(lines: &[Line]) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for l in lines {
        let e = &l.entry;
        if e.op == Op::Register && key_id(&e.public_key).as_deref() == Some(e.key_id.as_str()) {
            out.entry(e.key_id.clone())
                .or_insert_with(|| e.public_key.clone());
        }
    }
    out
}

/// A revocation or authorization, kept until the trust it depends on is known.
struct Pending<'a> {
    entry: &'a Entry,
    at: i64,
}

/// Whether `signer` may vouch for or revoke `subject` at `at`: the person's own trusted device
/// key, standing then.
fn may_act_for(keys: &BTreeMap<String, Key>, signer: &str, subject: &Key, at: i64) -> bool {
    keys.get(signer).is_some_and(|s| {
        s.kind == KeyKind::Device && s.person == subject.person && s.trusted_at(at)
    })
}

fn registration(
    e: &Entry,
    at: i64,
    mine: &[HandTrust],
    seen: &[FirstSeen],
    confirmed_only: bool,
) -> Result<Key, String> {
    let fingerprint = fingerprint(&e.public_key).ok_or("its public key cannot be read")?;
    if key_id(&e.public_key).as_deref() != Some(e.key_id.as_str()) {
        return Err(format!("its key id is not {fingerprint}'s"));
    }
    if e.kind == KeyKind::Agent && e.grant.as_ref().is_none_or(|g| g.actions.is_empty()) {
        return Err("it registers an agent's key with no scoped grant".into());
    }
    let trusted_by_me = mine
        .iter()
        .any(|h| h.key_id == e.key_id && h.fingerprint == fingerprint);
    let first_seen = e.kind == KeyKind::Device
        && e.recovery.is_none()
        && seen
            .iter()
            .any(|s| s.person == e.person && s.key_id == e.key_id && s.fingerprint == fingerprint);
    let trusted = trusted_by_me || (first_seen && !confirmed_only);
    Ok(Key {
        key_id: e.key_id.clone(),
        person: e.person.clone(),
        public_key: e.public_key.clone(),
        fingerprint,
        kind: e.kind,
        label: e.label.clone(),
        added_at: e.at.clone(),
        added: at,
        grant: e.grant.clone(),
        revoked_at: None,
        revoked: None,
        uncertain_since: None,
        replaced_by: None,
        authorized_by: if e.recovery.is_some() {
            Some(Authorization::Recovery)
        } else {
            None
        },
        trusted_by_me,
        first_seen,
        trusted_from: trusted.then_some(at),
    })
}

/// The roster `lines` with whether each line's signature holds, as the person's hand-compared
/// fingerprints `mine` and the keys the computer first saw `seen` see it. Entries apply oldest
/// first; trust spreads only from a key trusted when the entry it signed was written.
/// `confirmed_only` trusts a first-seen key only after the person compared it.
#[must_use]
pub fn evaluate(
    lines: &[Line],
    signed: &[bool],
    mine: &[HandTrust],
    seen: &[FirstSeen],
    confirmed_only: bool,
) -> Roster {
    let mut out = Roster::default();
    let order = chronological(lines, &mut out.problems);
    let mut keys: BTreeMap<String, Key> = BTreeMap::new();
    let mut pending: Vec<Pending<'_>> = Vec::new();
    for &(at, i) in &order {
        let e = &lines[i].entry;
        if e.op == Op::Workspace {
            note_workspace(&mut out, e);
            continue;
        }
        if !signed.get(i).copied().unwrap_or(false) {
            out.problems.push(format!(
                "roster entry {} ({} {}) carries no signature that holds",
                e.id,
                e.op.word(),
                e.key_id
            ));
            continue;
        }
        if e.op == Op::Register {
            if keys.contains_key(&e.key_id) {
                continue;
            }
            register(
                &mut keys,
                e,
                at,
                mine,
                seen,
                confirmed_only,
                &mut out.problems,
            );
        }
        if e.op != Op::Register || e.signed_by != e.key_id {
            pending.push(Pending { entry: e, at });
        }
    }
    settle(&mut keys, &pending, &mut out.problems);
    out.keys = order
        .iter()
        .filter_map(|&(_, i)| {
            let e = &lines[i].entry;
            (e.op == Op::Register)
                .then(|| keys.remove(&e.key_id))
                .flatten()
        })
        .collect();
    out
}

/// The entries that carry a readable time, as `(time, index)`, oldest first and by id within
/// one time; an entry without one is a problem.
fn chronological(lines: &[Line], problems: &mut Vec<String>) -> Vec<(i64, usize)> {
    let mut order: Vec<(i64, usize)> = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        match utc_epoch(&l.entry.at) {
            Some(at) => order.push((at, i)),
            None => problems.push(format!("roster entry {} has no readable time", l.entry.id)),
        }
    }
    order.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| lines[a.1].entry.id.cmp(&lines[b.1].entry.id))
    });
    order
}

/// Apply authorizations and revocations until nothing more changes: each depends on the trust
/// of its signer at its own time, which earlier ones may have just established or ended.
fn settle(keys: &mut BTreeMap<String, Key>, pending: &[Pending<'_>], problems: &mut Vec<String>) {
    let mut applied = vec![false; pending.len()];
    loop {
        let mut changed = false;
        for (n, p) in pending.iter().enumerate() {
            if !applied[n] && apply(keys, p) {
                applied[n] = true;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    for (n, p) in pending.iter().enumerate() {
        if !applied[n] {
            problems.push(format!(
                "roster entry {} ({} {} by {}) is not signed by a key trusted then, so it does not apply",
                p.entry.id,
                p.entry.op.word(),
                p.entry.key_id,
                p.entry.signed_by
            ));
        }
    }
}

/// The roster's workspace from a workspace entry; a second, different one is a problem.
fn note_workspace(out: &mut Roster, e: &Entry) {
    match &out.workspace {
        None => out.workspace = Some(e.workspace.clone()),
        Some(w) if *w != e.workspace => out.problems.push(format!(
            "roster entry {} names a second workspace, {}; {w} is kept",
            e.id, e.workspace
        )),
        Some(_) => {}
    }
}

/// Adds the key a register entry names, or the reason it does not register.
fn register(
    keys: &mut BTreeMap<String, Key>,
    e: &Entry,
    at: i64,
    mine: &[HandTrust],
    seen: &[FirstSeen],
    confirmed_only: bool,
    problems: &mut Vec<String>,
) {
    match registration(e, at, mine, seen, confirmed_only) {
        Ok(k) => {
            keys.insert(k.key_id.clone(), k);
        }
        Err(why) => problems.push(format!("roster entry {} does not register: {why}", e.id)),
    }
}

/// Applies one authorization or revocation when its signer may act for its subject at its time;
/// whether it applied.
fn apply(keys: &mut BTreeMap<String, Key>, p: &Pending<'_>) -> bool {
    let e = p.entry;
    let Some(subject) = keys.get(&e.key_id).cloned() else {
        return false;
    };
    let own = e.signed_by == e.key_id;
    match e.op {
        Op::Register | Op::Endorse => {
            if !may_act_for(keys, &e.signed_by, &subject, p.at) {
                return false;
            }
            let k = keys.get_mut(&e.key_id).expect("the subject is a key");
            let from = p.at.max(k.added);
            if k.trusted_from.is_none_or(|t| t > from) {
                k.trusted_from = Some(from);
            }
            if k.authorized_by.is_none() {
                k.authorized_by = Some(Authorization::By(e.signed_by.clone()));
            }
        }
        Op::Revoke => {
            if !own && !may_act_for(keys, &e.signed_by, &subject, p.at) {
                return false;
            }
            let k = keys.get_mut(&e.key_id).expect("the subject is a key");
            if k.revoked.is_none_or(|r| r > p.at) {
                k.revoked = Some(p.at);
                k.revoked_at = Some(e.at.clone());
                k.uncertain_since = e.uncertain_since.as_deref().and_then(utc_epoch);
                k.replaced_by.clone_from(&e.replaced_by);
            }
        }
        Op::Workspace => {}
    }
    true
}

#[cfg(test)]
mod tests {
    use super::{evaluate, fingerprint, key_id, Entry, FirstSeen, HandTrust, KeyKind, Line, Op};

    const ALICE_ONE: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIHemTMypTycjYdg4b0nasfYA0irrqGgLOHbXvv7btod3 one";
    const ALICE_TWO: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAICVkcXZwkhlA2V0HSFHIlLyivY0XEYgHOtczcCZ1v+04 two";

    fn entry(op: Op, at: &str, key: &str, signed_by: &str) -> Entry {
        Entry {
            id: format!("{}-{at}", op.word()),
            at: at.into(),
            op,
            workspace: String::new(),
            key_id: key_id(key).expect("a key"),
            person: "alice".into(),
            public_key: if op == Op::Register {
                key.into()
            } else {
                String::new()
            },
            kind: KeyKind::Device,
            label: "laptop".into(),
            grant: None,
            recovery: None,
            uncertain_since: None,
            replaced_by: None,
            signed_by: signed_by.into(),
        }
    }

    fn line(e: Entry) -> Line {
        Line {
            entry: e,
            signature: Some("sig".into()),
        }
    }

    #[test]
    fn a_fingerprint_is_the_one_openssh_prints() {
        assert_eq!(
            fingerprint(ALICE_ONE).as_deref(),
            Some("SHA256:dLM1pVwAm6G6iJAm29WjEfagSi1OeI9n6a+wuZYliCM")
        );
        assert_eq!(fingerprint("ssh-ed25519 !!"), None);
    }

    #[test]
    fn a_line_reads_back_as_written() {
        let l = line(entry(Op::Register, "2026-12-01T08:00:00Z", ALICE_ONE, "x"));
        assert_eq!(Line::parse(&l.text()), Ok(l));
    }

    #[test]
    fn trust_reaches_a_second_device_only_through_a_trusted_first() {
        let (one, two) = (key_id(ALICE_ONE).unwrap(), key_id(ALICE_TWO).unwrap());
        let lines = vec![
            line(entry(Op::Register, "2026-12-01T08:00:00Z", ALICE_ONE, &one)),
            line(entry(Op::Register, "2026-12-02T08:00:00Z", ALICE_TWO, &one)),
            line(entry(Op::Revoke, "2026-12-03T08:00:00Z", ALICE_ONE, &two)),
        ];
        let mine = [HandTrust {
            key_id: one.clone(),
            fingerprint: fingerprint(ALICE_ONE).unwrap(),
        }];
        let roster = evaluate(&lines, &[true, true, true], &mine, &[], false);
        let (first, second) = (roster.key(&one).unwrap(), roster.key(&two).unwrap());
        assert!(first.trusted_by_me && !second.trusted_by_me);
        assert_eq!(second.trusted_from, Some(1_796_198_400));
        assert_eq!(first.revoked_at.as_deref(), Some("2026-12-03T08:00:00Z"));
        // Without the hand-compared first key, nothing is trusted and the revocation does not apply.
        let stranger = evaluate(&lines, &[true, true, true], &[], &[], false);
        assert!(stranger.keys.iter().all(|k| k.trusted_from.is_none()));
        assert_eq!(stranger.key(&one).unwrap().revoked, None);
        assert_eq!(stranger.problems.len(), 2);
    }

    #[test]
    fn a_first_seen_key_is_trusted_and_a_later_one_under_the_same_name_is_not() {
        let (one, two) = (key_id(ALICE_ONE).unwrap(), key_id(ALICE_TWO).unwrap());
        let first = line(entry(Op::Register, "2026-12-01T08:00:00Z", ALICE_ONE, &one));
        let seen = [FirstSeen {
            person: "alice".into(),
            key_id: one.clone(),
            fingerprint: fingerprint(ALICE_ONE).unwrap(),
        }];
        let roster = evaluate(std::slice::from_ref(&first), &[true], &[], &seen, false);
        assert!(roster.key(&one).unwrap().first_seen);
        assert!(roster.key(&one).unwrap().trusted_from.is_some());
        assert!(!roster.key(&one).unwrap().trusted_by_me);

        let later = line(entry(Op::Register, "2026-12-02T08:00:00Z", ALICE_TWO, &two));
        let both = evaluate(
            &[first.clone(), later.clone()],
            &[true, true],
            &[],
            &seen,
            false,
        );
        assert!(both.key(&one).unwrap().trusted_from.is_some());
        assert!(both.key(&two).unwrap().trusted_from.is_none());
        assert!(!both.key(&two).unwrap().first_seen);

        let vouched = line(entry(Op::Register, "2026-12-02T08:00:00Z", ALICE_TWO, &one));
        let chained = evaluate(&[first.clone(), vouched], &[true, true], &[], &seen, false);
        assert!(chained.key(&two).unwrap().trusted_from.is_some());
        assert!(!chained.key(&two).unwrap().first_seen);

        let confirmed_only = evaluate(&[first], &[true], &[], &seen, true);
        assert!(confirmed_only.key(&one).unwrap().first_seen);
        assert!(confirmed_only.key(&one).unwrap().trusted_from.is_none());
    }

    #[test]
    fn a_revoked_first_seen_key_is_not_trusted() {
        let one = key_id(ALICE_ONE).unwrap();
        let lines = vec![
            line(entry(Op::Register, "2026-12-01T08:00:00Z", ALICE_ONE, &one)),
            line(entry(Op::Revoke, "2026-12-02T08:00:00Z", ALICE_ONE, &one)),
        ];
        let seen = [FirstSeen {
            person: "alice".into(),
            key_id: one.clone(),
            fingerprint: fingerprint(ALICE_ONE).unwrap(),
        }];
        let roster = evaluate(&lines, &[true, true], &[], &seen, false);
        let key = roster.key(&one).unwrap();
        assert!(key.first_seen);
        let revoked = key.revoked.expect("the key is revoked");
        assert!(key.trusted_at(key.added));
        assert!(!key.trusted_at(revoked));
    }

    #[test]
    fn two_keys_of_one_name_with_none_first_seen_are_not_trusted() {
        let (one, two) = (key_id(ALICE_ONE).unwrap(), key_id(ALICE_TWO).unwrap());
        let lines = vec![
            line(entry(Op::Register, "2026-12-01T08:00:00Z", ALICE_ONE, &one)),
            line(entry(Op::Register, "2026-12-01T08:00:00Z", ALICE_TWO, &two)),
        ];
        let roster = evaluate(&lines, &[true, true], &[], &[], false);
        assert!(roster
            .keys
            .iter()
            .all(|k| k.trusted_from.is_none() && !k.first_seen));
    }

    #[test]
    fn a_recovery_key_is_not_trusted_as_first_seen() {
        let one = key_id(ALICE_ONE).unwrap();
        let mut registered = entry(Op::Register, "2026-12-01T08:00:00Z", ALICE_ONE, &one);
        registered.recovery = Some("read the fingerprint by phone".into());
        let seen = [FirstSeen {
            person: "alice".into(),
            key_id: one.clone(),
            fingerprint: fingerprint(ALICE_ONE).unwrap(),
        }];
        let roster = evaluate(&[line(registered)], &[true], &[], &seen, false);
        let key = roster.key(&one).unwrap();
        assert!(!key.first_seen);
        assert!(key.trusted_from.is_none());
    }

    #[test]
    fn comparing_a_later_key_trusts_it() {
        let (one, two) = (key_id(ALICE_ONE).unwrap(), key_id(ALICE_TWO).unwrap());
        let lines = vec![
            line(entry(Op::Register, "2026-12-01T08:00:00Z", ALICE_ONE, &one)),
            line(entry(Op::Register, "2026-12-02T08:00:00Z", ALICE_TWO, &two)),
        ];
        let seen = [FirstSeen {
            person: "alice".into(),
            key_id: one.clone(),
            fingerprint: fingerprint(ALICE_ONE).unwrap(),
        }];
        let mine = [HandTrust {
            key_id: two.clone(),
            fingerprint: fingerprint(ALICE_TWO).unwrap(),
        }];
        let roster = evaluate(&lines, &[true, true], &mine, &seen, false);
        assert!(roster.key(&two).unwrap().trusted_by_me);
        assert!(roster.key(&two).unwrap().trusted_from.is_some());
        assert!(!roster.key(&two).unwrap().first_seen);
    }

    #[test]
    fn an_entry_whose_signature_fails_registers_nothing() {
        let one = key_id(ALICE_ONE).unwrap();
        let lines = vec![line(entry(
            Op::Register,
            "2026-12-01T08:00:00Z",
            ALICE_ONE,
            &one,
        ))];
        let roster = evaluate(&lines, &[false], &[], &[], false);
        assert_eq!(roster.keys, []);
        assert_eq!(roster.problems.len(), 1);
    }
}
