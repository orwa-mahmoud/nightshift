//! The project's roster of devices: whose key stands, and adding, vouching for, replacing and revoking one.

use std::collections::BTreeMap;

use crate::project::person;
use crate::record::attestation::{self as keys, HeldKey, SeenKey, TrustStore};
use crate::system::lock::{PidLock, SHORT_WAIT};
use nightshift_domain::calendar::utc_epoch;
use nightshift_domain::fits::{titled, SIGNING_KEY};
use nightshift_domain::roster;
use nightshift_domain::roster::{
    Authorization, Entry, FirstSeen, HandTrust, Key, KeyKind, Line, Op, Roster,
};
use serde_json::{json, Value};

use super::{
    acting, failed, held, new_id, now, own_name, own_names, setting, unnamed, workspace,
    AttestError, Context, Done, Presence,
};

/// The roster as it stands, every entry's signature checked.
pub(super) struct Read {
    pub(super) roster: Roster,
    pub(super) unreadable: Vec<String>,
}

fn entry_holds(keys: &BTreeMap<String, String>, l: &Line) -> Done<bool> {
    let (Some(signature), Some(public)) = (&l.signature, keys.get(&l.entry.signed_by)) else {
        return Ok(false);
    };
    keys::verify(
        public,
        roster::NAMESPACE,
        l.entry.canonical().as_bytes(),
        signature,
    )
    .map_err(failed)
}

fn seen_for(store: &TrustStore) -> Vec<FirstSeen> {
    store
        .seen
        .iter()
        .filter(|s| !s.key_id.is_empty())
        .map(|s| FirstSeen {
            person: s.person.clone(),
            key_id: s.key_id.clone(),
            fingerprint: s.fingerprint.clone(),
        })
        .collect()
}

fn evaluate_roster(
    ctx: &Context<'_>,
    lines: &[Line],
    signed: &[bool],
    store: &TrustStore,
) -> Done<Roster> {
    let confirmed_only = keys::signing_rules(ctx.site)
        .map_err(failed)?
        .confirmed_only;
    Ok(roster::evaluate(
        lines,
        signed,
        &store.keys,
        &seen_for(store),
        confirmed_only,
    ))
}

/// The lock of the person's trust store, in their vault folder.
const TRUST_LOCK: &str = ".lock";

/// Hold the person's trust store for one read, change and write.
fn hold_trust(ctx: &Context<'_>) -> Done<PidLock> {
    let folder = ctx.vault.folder();
    crate::system::fs::create_dir_all(folder)
        .map_err(|e| failed(format!("{} cannot be made: {e}", folder.display())))?;
    PidLock::acquire(&folder.join(TRUST_LOCK), SHORT_WAIT)
        .ok_or_else(|| failed("the trust store is busy; retry".into()))
}

/// Device registrations that hold and are not recovery, by person, first of each key.
fn device_registers(lines: &[Line], signed: &[bool]) -> BTreeMap<String, Vec<(String, String)>> {
    let mut people: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    for (i, line) in lines.iter().enumerate() {
        if !signed.get(i).copied().unwrap_or(false) {
            continue;
        }
        let e = &line.entry;
        if e.op != Op::Register || e.kind != KeyKind::Device || e.recovery.is_some() {
            continue;
        }
        let Some(fingerprint) = roster::fingerprint(&e.public_key) else {
            continue;
        };
        if roster::key_id(&e.public_key).as_deref() != Some(e.key_id.as_str()) {
            continue;
        }
        let of_person = people.entry(e.person.clone()).or_default();
        if of_person.iter().any(|(id, _)| id == &e.key_id) {
            continue;
        }
        of_person.push((e.key_id.clone(), fingerprint));
    }
    people
}

/// Whether another of `devices` vouches for `subject` through a holding Register or Endorse.
fn vouched_by_another(
    lines: &[Line],
    signed: &[bool],
    subject: &str,
    devices: &[(String, String)],
) -> bool {
    devices.iter().any(|(voucher, _)| {
        voucher != subject
            && lines.iter().enumerate().any(|(i, line)| {
                signed.get(i).copied().unwrap_or(false)
                    && matches!(line.entry.op, Op::Register | Op::Endorse)
                    && line.entry.key_id == subject
                    && line.entry.signed_by == *voucher
            })
    })
}

/// Remember the first key the computer sees for each person, beside the hand trust.
fn remember_first(
    ctx: &Context<'_>,
    lines: &[Line],
    signed: &[bool],
    store: &mut TrustStore,
) -> Done<bool> {
    let at = now(ctx)?.0;
    let mut changed = false;
    for (person, devices) in device_registers(lines, signed) {
        if store.seen.iter().any(|s| s.person == person) {
            continue;
        }
        let roots: Vec<&(String, String)> = devices
            .iter()
            .filter(|(id, _)| !vouched_by_another(lines, signed, id, &devices))
            .collect();
        let (key_id, fingerprint) = if roots.len() == 1 {
            roots[0].clone()
        } else {
            (String::new(), String::new())
        };
        store.seen.push(SeenKey {
            person,
            key_id,
            fingerprint,
            seen_at: at.clone(),
            brought_by: String::new(),
        });
        changed = true;
    }
    Ok(changed)
}

/// Fill who brought each first-seen key in through Git.
fn fill_brought_by(ctx: &Context<'_>) -> Done<()> {
    let store = trust(ctx)?;
    let pending: Vec<String> = store
        .seen
        .iter()
        .filter(|s| !s.key_id.is_empty() && s.brought_by.is_empty())
        .map(|s| s.key_id.clone())
        .collect();
    if pending.is_empty() {
        return Ok(());
    }
    let found: Vec<(String, String)> = pending
        .into_iter()
        .filter_map(|id| keys::brought_by(ctx.site, &id).map(|who| (id, who)))
        .collect();
    if found.is_empty() {
        return Ok(());
    }
    let _held = hold_trust(ctx)?;
    let mut store = trust(ctx)?;
    let mut changed = false;
    for seen in &mut store.seen {
        if seen.key_id.is_empty() || !seen.brought_by.is_empty() {
            continue;
        }
        if let Some((_, who)) = found.iter().find(|(id, _)| id == &seen.key_id) {
            seen.brought_by.clone_from(who);
            changed = true;
        }
    }
    if changed {
        keys::save_trust(ctx.vault, &store).map_err(failed)?;
    }
    Ok(())
}

pub(super) fn read_roster(ctx: &Context<'_>) -> Done<Read> {
    let (lines, unreadable) = keys::roster(ctx.site).map_err(failed)?;
    let public = roster::public_keys(&lines);
    let signed = lines
        .iter()
        .map(|l| entry_holds(&public, l))
        .collect::<Done<Vec<bool>>>()?;
    let roster = {
        let _held = hold_trust(ctx)?;
        let mut store = trust(ctx)?;
        let roster = evaluate_roster(ctx, &lines, &signed, &store)?;
        if remember_first(ctx, &lines, &signed, &mut store)? {
            keys::save_trust(ctx.vault, &store).map_err(failed)?;
            evaluate_roster(ctx, &lines, &signed, &store)?
        } else {
            roster
        }
    };
    fill_brought_by(ctx)?;
    Ok(Read { roster, unreadable })
}

pub(super) fn trust(ctx: &Context<'_>) -> Done<TrustStore> {
    keys::trust_store(ctx.vault).map_err(failed)
}

/// The device keys held here that are trusted and stand now, oldest first.
fn standing_devices(ctx: &Context<'_>, read: &Read) -> Done<Vec<HeldKey>> {
    let at = now(ctx)?.1;
    let stands = |k: &HeldKey| {
        k.kind == KeyKind::Device
            && read
                .roster
                .key(&k.key_id)
                .is_some_and(|listed| listed.trusted_at(at))
    };
    Ok(held(ctx)?.into_iter().filter(stands).collect())
}

/// One of `person`'s standing device keys, other than `besides`: what may vouch for another key of
/// theirs or revoke it.
fn device_of(ctx: &Context<'_>, read: &Read, person: &str, besides: &str) -> Done<Option<HeldKey>> {
    Ok(standing_devices(ctx, read)?
        .into_iter()
        .find(|k| k.person == person && k.key_id != besides))
}

/// The key the person already holds, or one made now: used only when they turn signing on.
/// A key already held is put on this project's roster when it is not there yet. Nothing else
/// makes a key.
///
/// # Errors
/// The person has no name, or the key cannot be made or kept.
pub fn ensure_signing_device(ctx: &Context<'_>, presence: Presence) -> Done<(HeldKey, bool)> {
    let read = read_roster(ctx)?;
    if let Ok(key) = signing_device(ctx, &read) {
        return Ok((key, false));
    }
    if let Some(held) = held(ctx)?.into_iter().find(|k| k.kind == KeyKind::Device) {
        if read.roster.key(&held.key_id).is_none() {
            let entry = key_entry(ctx, Op::Register, &held)?;
            append_entry(ctx, entry, &held)?;
            trust_own(ctx, &held)?;
        }
        if let Ok(key) = signing_device(ctx, &read_roster(ctx)?) {
            return Ok((key, false));
        }
    }
    let key = register(ctx, presence, None, "device", None)?;
    Ok((key, true))
}

/// Put the person's held device key on this project's roster when it is not there yet.
pub(super) fn ensure_on_roster(ctx: &Context<'_>) -> Done<()> {
    let read = read_roster(ctx)?;
    if signing_device(ctx, &read).is_ok() {
        return Ok(());
    }
    let Some(held) = held(ctx)?.into_iter().find(|k| k.kind == KeyKind::Device) else {
        return Ok(());
    };
    if read.roster.key(&held.key_id).is_none() {
        let entry = key_entry(ctx, Op::Register, &held)?;
        append_entry(ctx, entry, &held)?;
        trust_own(ctx, &held)?;
    }
    Ok(())
}

/// The device key the person signs with now: one registered under the name they go by, else the
/// latest under an earlier one, since a key keeps the name it was registered under.
pub(super) fn signing_device(ctx: &Context<'_>, read: &Read) -> Done<HeldKey> {
    let mut devices = standing_devices(ctx, read)?;
    let name = own_name(ctx)?;
    let place = devices
        .iter()
        .position(|k| Some(&k.person) == name.as_ref())
        .or_else(|| devices.len().checked_sub(1));
    if let Some(i) = place {
        return Ok(devices.swap_remove(i));
    }
    let any = held(ctx)?.iter().any(|k| k.kind == KeyKind::Device);
    Err(AttestError::Refused(if any {
        "no device key held in this user folder is trusted and unrevoked: register a new one on the app's Signatures page, or with ns keys register"
            .into()
    } else {
        "this user folder has no key yet: register one on the app's Signatures page, or with ns keys register".into()
    }))
}

/// Sign `entry` with `key` and append it to the roster.
pub(super) fn append_entry(ctx: &Context<'_>, mut entry: Entry, key: &HeldKey) -> Done<Entry> {
    entry.signed_by.clone_from(&key.key_id);
    let signature = keys::sign(
        ctx.vault,
        key,
        roster::NAMESPACE,
        entry.canonical().as_bytes(),
    )
    .map_err(failed)?;
    keys::append_roster(
        ctx.site,
        &ctx.writer,
        &Line {
            entry: entry.clone(),
            signature: Some(signature),
        },
    )
    .map_err(failed)?;
    Ok(entry)
}

pub(super) fn key_entry(ctx: &Context<'_>, op: Op, key: &HeldKey) -> Done<Entry> {
    Ok(Entry {
        id: new_id()?,
        at: now(ctx)?.0,
        op,
        workspace: String::new(),
        key_id: key.key_id.clone(),
        person: key.person.clone(),
        public_key: if op == Op::Register {
            key.public_key.clone()
        } else {
            String::new()
        },
        kind: key.kind,
        label: key.label.clone(),
        grant: None,
        recovery: None,
        uncertain_since: None,
        replaced_by: None,
        signed_by: String::new(),
    })
}

fn trust_own(ctx: &Context<'_>, key: &HeldKey) -> Done<()> {
    let fingerprint = roster::fingerprint(&key.public_key)
        .ok_or_else(|| failed(format!("the new key {} cannot be read", key.key_id)))?;
    let _held = hold_trust(ctx)?;
    let mut store = trust(ctx)?;
    store.keys.push(HandTrust {
        key_id: key.key_id.clone(),
        fingerprint,
    });
    keys::save_trust(ctx.vault, &store).map_err(failed)
}

/// Register a new device key for the person, under the name they go by: signed by another of
/// their trusted devices of that name held here when there is one, by itself otherwise, and as a
/// recovery when `recovery` names the out-of-band confirmation. The person's own trust store
/// trusts it, since they made it. A name given before one is set becomes the person's name.
///
/// # Errors
/// A name other than the one the person set, or the key cannot be made or kept.
pub fn register(
    ctx: &Context<'_>,
    _presence: Presence,
    named: Option<&str>,
    label: &str,
    recovery: Option<&str>,
) -> Done<HeldKey> {
    let named = named.map(str::trim).filter(|name| !name.is_empty());
    let name = acting(ctx, named.unwrap_or_default())?.person;
    let is_set = !setting(ctx)?.name.is_empty();
    if is_set {
        let own = acting(ctx, "")?.person;
        if name != own {
            return Err(AttestError::Invalid(format!(
                "your name is set to {own}, not {name}; change it first, in the app's settings or with ns person --name"
            )));
        }
    }
    let read = read_roster(ctx)?;
    workspace(ctx, &read)?;
    let voucher = if recovery.is_some() {
        None
    } else {
        device_of(ctx, &read, &name, "")?
    };
    let key = keys::generate(ctx.vault, &name, KeyKind::Device, label, None).map_err(failed)?;
    let mut entry = key_entry(ctx, Op::Register, &key)?;
    entry.recovery = recovery.map(str::to_owned);
    append_entry(ctx, entry, voucher.as_ref().unwrap_or(&key))?;
    if named.is_some() && !is_set {
        person::change(ctx.vault.folder(), Some(&name), None).map_err(unnamed)?;
    }
    trust_own(ctx, &key)?;
    Ok(key)
}

fn roster_key<'a>(read: &'a Read, key_id: &str) -> Done<&'a Key> {
    read.roster.key(key_id).ok_or_else(|| {
        let keys = read.roster.keys.iter();
        let named = keys.map(|k| titled(&k.key_id, &format!("{}, {}", k.person, k.label)));
        AttestError::Unknown(SIGNING_KEY.refusal(key_id, named))
    })
}

fn own_key<'a>(ctx: &Context<'_>, read: &'a Read, key_id: &str) -> Done<&'a Key> {
    let key = roster_key(read, key_id)?;
    if !own_names(ctx)?.contains(&key.person) {
        return Err(AttestError::Invalid(format!(
            "{key_id} is {}'s key, not yours",
            key.person
        )));
    }
    Ok(key)
}

/// Vouch, with one of the person's trusted devices held here, for another key of theirs: how a
/// new device or a recovery comes to be trusted by everyone who trusts the first.
///
/// # Errors
/// The key is not the person's, or no trusted device of theirs is held here.
pub fn endorse(ctx: &Context<'_>, _presence: Presence, key_id: &str) -> Done<Entry> {
    let read = read_roster(ctx)?;
    let subject = own_key(ctx, &read, key_id)?.clone();
    let voucher = device_of(ctx, &read, &subject.person, key_id)?.ok_or_else(|| {
        AttestError::Refused(format!(
            "no other trusted device registered for {} is held in this user folder to vouch for {key_id}",
            subject.person
        ))
    })?;
    let mut entry = key_entry(ctx, Op::Endorse, &voucher)?;
    entry.key_id = subject.key_id;
    entry.kind = subject.kind;
    entry.label = subject.label;
    append_entry(ctx, entry, &voucher)
}

/// Revoke one of the person's keys from now on: signed by the key itself when it is held here,
/// else by another of their trusted devices, so a lost device is revoked from another one.
/// `uncertain_since` marks from when control of the key is in doubt.
///
/// # Errors
/// The key is not the person's, or nothing held here may revoke it.
pub fn revoke(
    ctx: &Context<'_>,
    _presence: Presence,
    key_id: &str,
    uncertain_since: Option<&str>,
    replaced_by: Option<&str>,
) -> Done<Entry> {
    if let Some(since) = uncertain_since {
        match utc_epoch(since) {
            Some(start) if start <= now(ctx)?.1 => {}
            Some(_) => {
                return Err(AttestError::Invalid(format!(
                    "the key would be uncertain since {since}, which has not come yet"
                )))
            }
            None => {
                return Err(AttestError::Invalid(format!(
                    "{since} is not a UTC moment such as 2026-12-01T08:00:00Z"
                )))
            }
        }
    }
    let read = read_roster(ctx)?;
    let subject = own_key(ctx, &read, key_id)?.clone();
    let signer = match held(ctx)?.into_iter().find(|h| h.key_id == key_id) {
        Some(own) => own,
        None => device_of(ctx, &read, &subject.person, key_id)?.ok_or_else(|| {
            AttestError::Refused(format!(
                "neither {key_id} nor another trusted device registered for {} is held in this user folder",
                subject.person
            ))
        })?,
    };
    let mut entry = key_entry(ctx, Op::Revoke, &signer)?;
    entry.key_id = subject.key_id;
    entry.kind = subject.kind;
    entry.label = subject.label;
    entry.uncertain_since = uncertain_since.map(str::to_owned);
    entry.replaced_by = replaced_by.map(str::to_owned);
    append_entry(ctx, entry, &signer)
}

/// Replace one of the person's held keys: a new key registered under the old one's signature and
/// for the same name, and the old one revoked in its favour.
///
/// # Errors
/// The key is not held here, or a step fails.
pub fn rotate(ctx: &Context<'_>, presence: Presence, key_id: &str) -> Done<HeldKey> {
    let read = read_roster(ctx)?;
    let old_key = own_key(ctx, &read, key_id)?;
    if old_key.revoked.is_some() {
        return Err(AttestError::Refused(format!("{key_id} is already revoked")));
    }
    let old = held(ctx)?
        .into_iter()
        .find(|h| h.key_id == key_id)
        .ok_or_else(|| {
            AttestError::Refused(format!(
                "{key_id} is not held in this user folder; revoke it from another device and register a new key"
            ))
        })?;
    let new = keys::generate(ctx.vault, &old.person, KeyKind::Device, &old.label, None)
        .map_err(failed)?;
    append_entry(ctx, key_entry(ctx, Op::Register, &new)?, &old)?;
    trust_own(ctx, &new)?;
    revoke(ctx, presence, key_id, None, Some(&new.key_id))?;
    Ok(new)
}

/// Record in the person's own trust store that they compared `fingerprint` with the key's holder
/// out of band; refused when it is not the fingerprint the roster holds.
///
/// # Errors
/// No such key, the fingerprint differs, or the trust store is busy.
pub fn trust_key(
    ctx: &Context<'_>,
    _presence: Presence,
    key_id: &str,
    fingerprint: &str,
) -> Done<()> {
    let read = read_roster(ctx)?;
    let key = roster_key(&read, key_id)?;
    if key.fingerprint != fingerprint {
        return Err(AttestError::Invalid(format!(
            "the roster holds {} for {key_id}, not the fingerprint you compared; do not trust it",
            key.fingerprint
        )));
    }
    let _held = hold_trust(ctx)?;
    let mut store = trust(ctx)?;
    if !store.keys.iter().any(|h| h.key_id == key_id) {
        store.keys.push(HandTrust {
            key_id: key_id.to_owned(),
            fingerprint: fingerprint.to_owned(),
        });
    }
    keys::save_trust(ctx.vault, &store).map_err(failed)
}

/// The roster's keys as the person sees them, and the name a new one of theirs would carry.
///
/// # Errors
/// The roster, the trust store or the person's setting cannot be read, or the trust store is busy.
pub fn keys(ctx: &Context<'_>) -> Done<Value> {
    let read = read_roster(ctx)?;
    let store = trust(ctx)?;
    let mine = own_names(ctx)?;
    let held = held(ctx)?;
    let is_here = |k: &Key| held.iter().any(|h| h.key_id == k.key_id);
    let seen_of = |k: &Key| {
        store
            .seen
            .iter()
            .find(|s| s.key_id == k.key_id && s.fingerprint == k.fingerprint)
    };
    let keys: Vec<Value> = read
        .roster
        .keys
        .iter()
        .map(|k| {
            let seen = seen_of(k);
            json!({
                "keyId": k.key_id, "person": k.person, "fingerprint": k.fingerprint,
                "kind": k.kind.word(), "addedAt": k.added_at, "revokedAt": k.revoked_at,
                "replacedBy": k.replaced_by,
                "authorizedBy": match &k.authorized_by {
                    Some(Authorization::By(id)) => json!(id),
                    Some(Authorization::Recovery) => json!("recovery"),
                    None => Value::Null,
                },
                "trustedByMe": k.trusted_by_me,
                "trusted": k.trusted_from.is_some(),
                "firstSeen": k.first_seen,
                "knownSince": seen.map(|s| s.seen_at.clone()),
                "broughtBy": seen.and_then(|s| {
                    (!s.brought_by.is_empty()).then(|| s.brought_by.clone())
                }),
                "mine": mine.contains(&k.person),
                "label": k.label,
                "here": is_here(k),
                "grant": k.grant.as_ref().map(|g| json!({ "actions": g.actions, "until": g.until })),
            })
        })
        .collect();
    Ok(json!({ "person": own_name(ctx)?, "keys": keys }))
}
