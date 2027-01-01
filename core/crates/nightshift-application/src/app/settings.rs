//! The person's own settings for the app and their own background image. They live in the app's
//! folder inside the person's Nightshift folder, never in a project. Every choice a setting may
//! take is the app contract's.

use crate::system::app_store::{self, AppStore};
use crate::system::fs::OnDisk as _;
use std::path::PathBuf;

use serde_json::{json, Map, Value};

use nightshift_domain::delegation::AskBefore;
use nightshift_domain::plan_warnings::{self, Wanted};

use super::alerts::rules as alerts;
use super::contract::{list, number, number_in, pattern, value, values};

/// The app's own folder inside the person's Nightshift folder.
const APP_FOLDER: &str = "app";
const BACKGROUND_BASENAME: &str = "background";
/// The attachment settings' field.
const ATTACHMENTS: &str = "attachments";
/// How characters show.
const CHARACTERS: &str = "characters";
/// How the app's conversations use the machine and an agent's context.
const CHAT: &str = "chat";
/// Where each of the chat panels stands.
const CHAT_PANELS: &str = "chatPanels";
/// How full a conversation is when its ring turns amber, then red.
const CONTEXT_THRESHOLDS: &str = "contextThresholds";
/// The voice settings' field, and the parts of it kept entry by entry.
const VOICE: &str = "voice";
const MODELS: &str = "models";
/// Which of an agent's changes the person is asked about first.
const ASK_BEFORE: &str = "askBefore";
/// Which warnings about a plan the person wants, where the project leaves it to them.
const PLAN_WARNINGS: &str = plan_warnings::BLOCK;
const ALERTS: &str = alerts::BLOCK;
/// The parts of the model choices whose entries are keyed one level further down.
const MODELS_BY: [&str; 2] = ["roles", "projects"];
const VOICE_KEYED: [&str; 2] = ["voices", "consent"];
/// A language code as its folder is named: letters, digits and hyphens, such as `en` or `zh-TW`.
const LANGUAGE_CODE: &str = r"^[A-Za-z]{2,3}(-[A-Za-z0-9]{2,8})*$";

/// A settings field that cannot take the value it was given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invalid {
    /// The field's name, `dock.side` for a nested one.
    pub field: String,
}

fn invalid(field: impl Into<String>) -> Invalid {
    Invalid {
        field: field.into(),
    }
}

/// The settings the app starts with.
#[must_use]
pub fn defaults() -> Value {
    json!({
        "theme": value("THEME_MODES", "system"),
        "language": null,
        "dock": { "side": value("DOCK_SIDES", "left"), "visibility": value("DOCK_VISIBILITY", "shown") },
        "background": value("BACKGROUND_CHOICES", "shipped"),
        "assistantPlace": {
            "inline": value("DEFAULT_ASSISTANT_PLACE", "inline"),
            "inlineOffset": number_in("DEFAULT_ASSISTANT_PLACE", "inlineOffset"),
            "block": value("DEFAULT_ASSISTANT_PLACE", "block"),
            "blockOffset": number_in("DEFAULT_ASSISTANT_PLACE", "blockOffset"),
        },
        CHAT_PANELS: {},
        "colors": { "primary": value("DEFAULT_COLORS", "primary"), "secondary": value("DEFAULT_COLORS", "secondary") },
        "textScale": number_in("TEXT_SCALE", "default"),
        "corners": value("CORNERS", "standard"),
        "density": value("DENSITIES", "comfortable"),
        "contrast": value("CONTRASTS", "standard"),
        "motion": value("MOTIONS", "system"),
        "showToolCalls": true,
        "commentKind": value("DEFAULT_COMMENT_KINDS", "note"),
        "tourSeen": false,
        "updateChecks": true,
        ASK_BEFORE: value("APPROVAL_POLICIES", "writes"),
        CONTEXT_THRESHOLDS: {
            "amber": number_in("CONTEXT_THRESHOLDS", "amber"),
            "red": number_in("CONTEXT_THRESHOLDS", "red"),
        },
        MODELS: { "connections": {}, "roles": {}, "projects": {} },
        ATTACHMENTS: { "maxBytes": null },
        CHARACTERS: { "plain": false },
        PLAN_WARNINGS: { plan_warnings::NO_GATES: false, plan_warnings::NO_EVIDENCE: false },
        ALERTS: alerts::defaults(),
        CHAT: {
            "idleStopMinutes": number_in("DEFAULT_CHAT", "idleStopMinutes"),
            "handoffChars": number_in("DEFAULT_CHAT", "handoffChars"),
        },
        "voice": {
            "engine": value("DEFAULT_VOICE", "engine"),
            "mode": value("DEFAULT_VOICE", "mode"),
            "language": null,
            "autoRead": false,
            "voices": {},
            "consent": {},
        },
    })
}

fn one_of(table: &str, v: &Value) -> bool {
    v.as_str().is_some_and(|s| values(table).contains(&s))
}

/// A whole number from `min` to `max`, however the JSON spelled it: `105` and `105.0` alike.
fn whole(v: &Value, min: u64, max: u64) -> Option<u64> {
    let n = v.as_u64().or_else(|| {
        v.as_f64()
            .filter(|f| f.fract() == 0.0 && *f >= 0.0)
            .and_then(|f| f.to_string().parse().ok())
    })?;
    (min..=max).contains(&n).then_some(n)
}

fn accent(v: &Value) -> bool {
    v.as_str().is_some_and(|s| {
        list("NAMED_COLORS").iter().any(|c| c == s) || pattern("HEX_COLOR").is_match(s)
    })
}

/// The fields of a nested object, each checked by `ok`; anything else is refused by its name.
fn nested(name: &str, v: &Value, ok: impl Fn(&str, &Value) -> bool) -> Result<Value, Invalid> {
    let fields = v.as_object().ok_or_else(|| invalid(name))?;
    for (key, field) in fields {
        if !ok(key, field) {
            return Err(invalid(format!("{name}.{key}")));
        }
    }
    Ok(v.clone())
}

fn place(v: &Value) -> Option<Value> {
    let p = v.as_object()?;
    let max = number("ASSISTANT_OFFSET_MAX");
    let inline_offset = whole(p.get("inlineOffset")?, 0, max)?;
    let block_offset = whole(p.get("blockOffset")?, 0, max)?;
    (p.len() == 4 && one_of("INLINE_EDGES", p.get("inline")?) && one_of("BLOCK_EDGES", p.get("block")?)).then(|| {
        json!({ "inline": p["inline"], "inlineOffset": inline_offset, "block": p["block"], "blockOffset": block_offset })
    })
}

/// Where a chat panel stands and how large it is.
fn panel_place(v: &Value) -> Option<Value> {
    let mut spot = v.as_object()?.clone();
    let size = |side: &str, least: &str| {
        let max = number("ASSISTANT_OFFSET_MAX");
        whole(v.get(side)?, number_in("CHAT_PANEL_SIZE", least), max)
    };
    let (width, height) = (size("width", "minWidth")?, size("height", "minHeight")?);
    spot.remove("width");
    spot.remove("height");
    let mut kept = place(&Value::Object(spot))?;
    kept["width"] = json!(width);
    kept["height"] = json!(height);
    Some(kept)
}

/// The places of the chat panels, by the panel's number from 1.
fn panel_places(v: &Value) -> Option<Value> {
    v.as_object()?
        .iter()
        .map(|(panel, v)| {
            let number_of: u64 = panel.parse().ok()?;
            ((1..=number("CHAT_PANELS_MAX")).contains(&number_of)
                && number_of.to_string() == *panel)
                .then_some(())?;
            Some((panel.clone(), panel_place(v)?))
        })
        .collect::<Option<Map<String, Value>>>()
        .map(Value::Object)
}

fn speech_language(v: &Value) -> bool {
    v.as_str()
        .is_some_and(|s| pattern("SPEECH_LANGUAGE").is_match(s))
}

/// Every entry of a keyed part of the voice settings: its key and its value fit, or the value is
/// null, which forgets the entry.
fn keyed(v: &Value, key_ok: impl Fn(&str) -> bool, value_ok: impl Fn(&Value) -> bool) -> bool {
    v.as_object().is_some_and(|entries| {
        entries
            .iter()
            .all(|(k, entry)| key_ok(k) && (entry.is_null() || value_ok(entry)))
    })
}

fn voice_name(v: &Value) -> bool {
    let max = usize::try_from(number("VOICE_ID_MAX")).unwrap_or(usize::MAX);
    v.as_str()
        .is_some_and(|s| !s.is_empty() && s.chars().count() <= max)
}

fn voice(v: &Value) -> Result<Value, Invalid> {
    nested(VOICE, v, |k, f| match k {
        "engine" => one_of("VOICE_ENGINES", f),
        "mode" => one_of("VOICE_MODES", f),
        "language" => f.is_null() || speech_language(f),
        "autoRead" => f.is_boolean(),
        "voices" => keyed(f, |k| pattern("SPEECH_LANGUAGE").is_match(k), voice_name),
        "consent" => keyed(
            f,
            |k| values("VOICE_ENGINES").contains(&k),
            |c| one_of("VOICE_CONSENTS", c),
        ),
        _ => false,
    })
}

/// A list of model ids: each a line of text within the id's length, none named twice.
fn model_ids(v: &Value) -> bool {
    let max = usize::try_from(number("MODEL_ID_MAX")).unwrap_or(usize::MAX);
    v.as_array().is_some_and(|ids| {
        let mut seen = std::collections::BTreeSet::new();
        ids.iter().all(|id| {
            id.as_str().is_some_and(|s| {
                !s.is_empty()
                    && s.chars().count() <= max
                    && !s.contains(['\n', '\r'])
                    && seen.insert(s)
            })
        })
    })
}

/// The person's choices about models: by connection, and another order by role or by project.
fn models(v: &Value) -> Result<Value, Invalid> {
    let connection = |k: &str| pattern("MODEL_CONNECTION_KEY").is_match(k);
    let orders = |by: &Value| keyed(by, connection, model_ids);
    nested(MODELS, v, |k, f| match k {
        "connections" => keyed(f, connection, |choices| {
            choices.as_object().is_some_and(|parts| {
                parts.iter().all(|(name, ids)| {
                    matches!(name.as_str(), "order" | "hidden" | "disabled") && model_ids(ids)
                })
            })
        }),
        "roles" => keyed(f, |role| values("MODEL_ROLES").contains(&role), orders),
        "projects" => keyed(
            f,
            |project| pattern("MODEL_PROJECT_KEY").is_match(project),
            orders,
        ),
        _ => false,
    })
}

/// `kept` with each entry of `change` set, and each null entry forgotten.
fn merge_entries(kept: &mut Map<String, Value>, change: &Value) {
    for (k, entry) in change.as_object().into_iter().flatten() {
        if entry.is_null() {
            kept.remove(k);
        } else {
            kept.insert(k.clone(), entry.clone());
        }
    }
}

/// One field of a change, checked; the value as it is kept.
fn field(key: &str, v: &Value) -> Result<Value, Invalid> {
    let fail = || invalid(key);
    match key {
        "theme" => one_of("THEME_MODES", v).then(|| v.clone()).ok_or_else(fail),
        "background" => one_of("BACKGROUND_CHOICES", v)
            .then(|| v.clone())
            .ok_or_else(fail),
        "corners" => one_of("CORNERS", v).then(|| v.clone()).ok_or_else(fail),
        "density" => one_of("DENSITIES", v).then(|| v.clone()).ok_or_else(fail),
        "contrast" => one_of("CONTRASTS", v).then(|| v.clone()).ok_or_else(fail),
        "motion" => one_of("MOTIONS", v).then(|| v.clone()).ok_or_else(fail),
        ASK_BEFORE => one_of("APPROVAL_POLICIES", v)
            .then(|| v.clone())
            .ok_or_else(fail),
        "commentKind" => one_of("DEFAULT_COMMENT_KINDS", v)
            .then(|| v.clone())
            .ok_or_else(fail),
        "showToolCalls" | "tourSeen" | "updateChecks" => {
            v.is_boolean().then(|| v.clone()).ok_or_else(fail)
        }
        CONTEXT_THRESHOLDS => nested(CONTEXT_THRESHOLDS, v, |k, f| {
            matches!(k, "amber" | "red") && ring_mark(f).is_some()
        }),
        "language" => {
            let code = regex::Regex::new(LANGUAGE_CODE).expect("compiles");
            (v.is_null() || v.as_str().is_some_and(|s| code.is_match(s)))
                .then(|| v.clone())
                .ok_or_else(fail)
        }
        "dock" => nested("dock", v, |k, f| match k {
            "side" => one_of("DOCK_SIDES", f),
            "visibility" => one_of("DOCK_VISIBILITY", f),
            _ => false,
        }),
        "colors" => nested("colors", v, |k, f| {
            matches!(k, "primary" | "secondary") && accent(f)
        }),
        "assistantPlace" => place(v).ok_or_else(fail),
        CHAT_PANELS => panel_places(v).ok_or_else(fail),
        VOICE => voice(v),
        ATTACHMENTS => nested(ATTACHMENTS, v, |k, f| {
            k == "maxBytes" && (f.is_null() || whole(f, 1, u64::MAX).is_some())
        }),
        CHARACTERS => nested(CHARACTERS, v, |k, f| k == "plain" && f.is_boolean()),
        PLAN_WARNINGS => nested(PLAN_WARNINGS, v, |k, f| {
            matches!(k, plan_warnings::NO_GATES | plan_warnings::NO_EVIDENCE) && f.is_boolean()
        }),
        CHAT => nested(CHAT, v, |k, f| {
            matches!(k, "idleStopMinutes" | "handoffChars") && whole(f, 0, u64::MAX).is_some()
        }),
        MODELS => models(v),
        ALERTS => nested(ALERTS, v, alerts::is_part),
        "textScale" => {
            let n = whole(
                v,
                number_in("TEXT_SCALE", "min"),
                number_in("TEXT_SCALE", "max"),
            )
            .ok_or_else(fail)?;
            (n % number_in("TEXT_SCALE", "step") == 0)
                .then(|| json!(n))
                .ok_or_else(fail)
        }
        _ => Err(fail()),
    }
}

/// A percent the ring may turn amber or red at.
fn ring_mark(v: &Value) -> Option<u64> {
    whole(
        v,
        number_in("CONTEXT_THRESHOLDS", "min"),
        number_in("CONTEXT_THRESHOLDS", "max"),
    )
}

/// Tells why a part of the settings cannot stand, and what to enter instead.
type Check = fn(&Value) -> Option<String>;

/// The settings whose parts can each stand alone and not together, with what tells it.
const CONFLICTS: [(&str, Check); 2] = [
    (CONTEXT_THRESHOLDS, ring_conflict),
    (ALERTS, alerts::conflict),
];

/// Why `settings` cannot stand together, though each could alone, and what to enter instead. `None`
/// when they can.
fn conflict(settings: &Value) -> Option<String> {
    CONFLICTS.iter().find_map(|(_, check)| check(settings))
}

/// The ring would turn red before it turns amber.
fn ring_conflict(settings: &Value) -> Option<String> {
    let mark = |name: &str| ring_mark(&settings[CONTEXT_THRESHOLDS][name]);
    let (amber, red) = (mark("amber")?, mark("red")?);
    (amber > red).then(|| {
        format!(
            "Red cannot be lower than amber, and the ring would turn amber at {amber}% and red at {red}%. Enter a whole number from {} to {red} for amber, or from {amber} to {} for red.",
            number_in("CONTEXT_THRESHOLDS", "min"),
            number_in("CONTEXT_THRESHOLDS", "max"),
        )
    })
}

/// Which of an agent's changes a new conversation asks the person about first.
#[must_use]
pub fn ask_before(settings: &Value) -> AskBefore {
    settings[ASK_BEFORE]
        .as_str()
        .and_then(AskBefore::from_key)
        .unwrap_or_default()
}

/// A change, checked field by field; anything unknown or out of range is refused by its name.
///
/// # Errors
/// The first field that cannot take its value.
pub fn parse_patch(body: &Value) -> Result<Map<String, Value>, Invalid> {
    let fields = body.as_object().ok_or_else(|| invalid("body"))?;
    fields
        .iter()
        .map(|(k, v)| field(k, v).map(|checked| (k.clone(), checked)))
        .collect()
}

/// `current` with `patch` applied: a setting made of parts changes only the parts the patch names,
/// and the voice settings' keyed parts only the entries it names.
#[must_use]
pub fn apply(current: &Value, patch: &Map<String, Value>) -> Value {
    let mut next = current.clone();
    for (key, v) in patch {
        match (key.as_str(), next.get_mut(key.as_str())) {
            (VOICE, Some(Value::Object(kept))) => apply_voice(kept, v),
            (MODELS, Some(Value::Object(kept))) => apply_models(kept, v),
            (ALERTS, Some(Value::Object(kept))) => alerts::apply(kept, v),
            (
                "dock" | "colors" | CHAT_PANELS | CONTEXT_THRESHOLDS | ATTACHMENTS | CHARACTERS
                | CHAT | PLAN_WARNINGS,
                Some(Value::Object(kept)),
            ) => {
                for (k, part) in v.as_object().into_iter().flatten() {
                    kept.insert(k.clone(), part.clone());
                }
            }
            (_, Some(slot)) => *slot = v.clone(),
            (_, None) => {}
        }
    }
    next
}

/// The voice settings with `patch` applied: a keyed part changes only the entries it names, any
/// other part is replaced.
fn apply_voice(kept: &mut Map<String, Value>, patch: &Value) {
    for (k, part) in patch.as_object().into_iter().flatten() {
        match kept.get_mut(k) {
            Some(Value::Object(entries)) if VOICE_KEYED.contains(&k.as_str()) => {
                merge_entries(entries, part);
            }
            _ => {
                kept.insert(k.clone(), part.clone());
            }
        }
    }
}

/// The model settings with `patch` applied, part by part; a part the settings do not hold is
/// left out.
fn apply_models(kept: &mut Map<String, Value>, patch: &Value) {
    for (part, change) in patch.as_object().into_iter().flatten() {
        let Some(Value::Object(entries)) = kept.get_mut(part) else {
            continue;
        };
        if MODELS_BY.contains(&part.as_str()) {
            apply_model_orders(entries, change);
        } else {
            apply_connection_choices(entries, change);
        }
    }
}

/// A connection's choices with `change` applied: the parts the change names are set, the rest
/// stay; a null removes the connection's choices.
fn apply_connection_choices(entries: &mut Map<String, Value>, change: &Value) {
    for (key, choices) in change.as_object().into_iter().flatten() {
        match (choices, entries.get_mut(key)) {
            (Value::Null, _) => {
                entries.remove(key);
            }
            (Value::Object(parts), Some(Value::Object(held))) => {
                held.extend(parts.clone());
            }
            _ => {
                let mut whole = json!({ "order": [], "hidden": [], "disabled": [] });
                if let (Some(to), Some(parts)) = (whole.as_object_mut(), choices.as_object()) {
                    to.extend(parts.clone());
                }
                entries.insert(key.clone(), whole);
            }
        }
    }
}

/// A role's or a project's orders with `change` applied: one more level of keys before the
/// lists; a null, or orders left empty, removes the entry.
fn apply_model_orders(entries: &mut Map<String, Value>, change: &Value) {
    for (who, by) in change.as_object().into_iter().flatten() {
        if by.is_null() {
            entries.remove(who);
            continue;
        }
        let held = entries.entry(who.clone()).or_insert_with(|| json!({}));
        if let Value::Object(held) = held {
            merge_entries(held, by);
            if held.is_empty() {
                entries.remove(who);
            }
        }
    }
}

/// What an app before the shift's roles had their present names kept a Builder's model order under.
const EARLIER_BUILDER_ROLE: &str = "helper";

/// A stored field under the names it has now: a Builder's model order keeps the person's choice.
fn as_kept_now(key: &str, stored: &Value) -> Value {
    let mut now = stored.clone();
    if key == MODELS {
        if let Some(Value::Object(roles)) = now.get_mut("roles") {
            if let Some(orders) = roles.remove(EARLIER_BUILDER_ROLE) {
                roles
                    .entry(value("MODEL_ROLES", "builder"))
                    .or_insert(orders);
            }
        }
    }
    now
}

/// Stored settings with every valid field kept; a field no longer valid falls back to its default
/// and is named among the dropped ones.
#[must_use]
pub fn from_stored(stored: Option<&Value>) -> (Value, Vec<String>) {
    let Some(stored) = stored else {
        return (defaults(), Vec::new());
    };
    let Some(fields) = stored.as_object() else {
        return (defaults(), vec!["body".into()]);
    };
    let (mut settings, mut dropped) = (defaults(), Vec::new());
    for (key, v) in fields {
        let mut one = Map::new();
        one.insert(key.clone(), as_kept_now(key, v));
        match parse_patch(&Value::Object(one)) {
            Ok(patch) => settings = apply(&settings, &patch),
            Err(e) => dropped.push(e.field),
        }
    }
    for (key, check) in CONFLICTS {
        if check(&settings).is_some() {
            settings[key] = defaults()[key].take();
            dropped.push(key.into());
        }
    }
    (settings, dropped)
}

/// A whole-number chat setting the person may set to 0 for no limit; `None` when it is 0.
fn chat_limit(settings: &Value, key: &str) -> Option<u64> {
    settings
        .pointer(&format!("/{CHAT}/{key}"))
        .and_then(Value::as_u64)
        .filter(|n| *n > 0)
}

/// How long an idle agent keeps its process; `None` keeps it running.
#[must_use]
pub fn idle_stop(settings: &Value) -> Option<std::time::Duration> {
    chat_limit(settings, "idleStopMinutes").map(|m| std::time::Duration::from_secs(m * 60))
}

/// How much of an earlier conversation a joining agent is handed, in characters; `None` hands it all.
#[must_use]
pub fn handoff_chars(settings: &Value) -> Option<usize> {
    chat_limit(settings, "handoffChars").and_then(|n| usize::try_from(n).ok())
}

/// The largest attachment the person allows, in bytes; `None` when they set no limit.
#[must_use]
pub fn attachment_limit(settings: &Value) -> Option<u64> {
    settings
        .pointer("/attachments/maxBytes")
        .and_then(Value::as_u64)
}

/// The app's folder.
///
/// # Errors
/// The person has no Nightshift folder.
pub fn folder() -> Result<PathBuf, String> {
    crate::project::paths::user_folder()
        .map(|f| f.join(APP_FOLDER))
        .ok_or_else(|| "no per-user folder for the app's settings: set HOME".to_owned())
}

/// What the screens read: the settings and whether the person has their own background.
#[derive(Debug, Clone, PartialEq)]
pub struct Current {
    pub settings: Value,
    pub has_own_background: bool,
}

/// An image the person set as their background.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub bytes: Vec<u8>,
    pub content_type: String,
}

fn extension(content_type: &str) -> Option<&'static str> {
    match content_type {
        "image/webp" => Some("webp"),
        "image/png" => Some("png"),
        "image/jpeg" => Some("jpg"),
        _ => None,
    }
}

fn background_path(folder: &std::path::Path, content_type: &str) -> Option<PathBuf> {
    extension(content_type).map(|e| folder.join(format!("{BACKGROUND_BASENAME}.{e}")))
}

/// Whether the app takes `content_type` as a background.
#[must_use]
pub fn is_image_type(content_type: &str) -> bool {
    list("BACKGROUND_IMAGE_TYPES")
        .iter()
        .any(|t| t == content_type)
        && extension(content_type).is_some()
}

/// The warnings about a plan the person turned on. A person who has not opened the app has no
/// settings yet and wants none; asking makes no file.
///
/// # Errors
/// The settings are there but cannot be read.
pub fn plan_warnings() -> Result<Wanted, String> {
    if !folder()?.join(app_store::FILE).holds_file() {
        return Ok(Wanted::default());
    }
    let settings = read()?.settings;
    let on = |name: &str| settings[PLAN_WARNINGS][name] == json!(true);
    Ok(Wanted {
        no_gates: on(plan_warnings::NO_GATES),
        no_evidence: on(plan_warnings::NO_EVIDENCE),
    })
}

/// The person's own background, if they set one.
///
/// # Errors
/// The image is there but cannot be read.
pub fn background() -> Result<Option<Image>, String> {
    let dir = folder()?;
    for t in list("BACKGROUND_IMAGE_TYPES") {
        let Some(path) = background_path(&dir, t) else {
            continue;
        };
        match crate::system::fs::read(&path) {
            Ok(bytes) => {
                return Ok(Some(Image {
                    bytes,
                    content_type: t.clone(),
                }))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                return Err(format!(
                    "reading the background at {} failed: {e}",
                    path.display()
                ))
            }
        }
    }
    Ok(None)
}

/// The settings as stored, each invalid field reported to the log and replaced by its default.
///
/// # Errors
/// The app's store cannot be read, or what it holds is not JSON.
pub fn read() -> Result<Current, String> {
    let dir = folder()?;
    let stored = AppStore::open(&dir)?
        .preference(app_store::SETTINGS)?
        .map(|text| {
            serde_json::from_str::<Value>(&text).map_err(|e| {
                format!(
                    "the settings in {} are not JSON: {e}",
                    dir.join(app_store::FILE).display()
                )
            })
        })
        .transpose()?;
    let (settings, dropped) = from_stored(stored.as_ref());
    if !dropped.is_empty() {
        eprintln!(
            "ns ui: stored settings had fields that are no longer valid; their defaults apply: {}",
            dropped.join(", ")
        );
    }
    Ok(Current {
        settings,
        has_own_background: background()?.is_some(),
    })
}

fn write(settings: &Value) -> Result<(), String> {
    let text = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    AppStore::open(&folder()?)?.set_preference(app_store::SETTINGS, &text)
}

/// Why a change of the settings was not kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChangeError {
    /// The settings cannot stand together after it; the words say why and what to enter.
    Conflict(String),
    /// The settings cannot be read or written.
    Failed(String),
}

fn keep(settings: Value, has_own_background: bool) -> Result<Current, String> {
    write(&settings)?;
    Ok(Current {
        settings,
        has_own_background,
    })
}

/// Apply a checked change and keep it.
///
/// # Errors
/// The settings cannot stand together after the change, or cannot be read or written.
pub fn update(patch: &Map<String, Value>) -> Result<Current, ChangeError> {
    let current = read().map_err(ChangeError::Failed)?;
    let settings = apply(&current.settings, patch);
    if let Some(why) = conflict(&settings) {
        return Err(ChangeError::Conflict(why));
    }
    keep(settings, current.has_own_background).map_err(ChangeError::Failed)
}

fn choose_background(choice: &str) -> Result<Current, String> {
    let mut current = read()?;
    current.settings["background"] = json!(value("BACKGROUND_CHOICES", choice));
    keep(current.settings, current.has_own_background)
}

/// Keep `image` as the person's background, in place of any earlier one, and choose it.
///
/// # Errors
/// The type is not an image the app takes, or the image or settings cannot be written.
pub fn set_background(image: &Image) -> Result<Current, String> {
    let dir = folder()?;
    let path = background_path(&dir, &image.content_type)
        .ok_or_else(|| format!("{} is not an image type the app takes", image.content_type))?;
    crate::system::fs::create_dir_all(&dir)
        .map_err(|e| format!("creating {} failed: {e}", dir.display()))?;
    crate::system::write::replace_bytes(&path, &image.bytes)
        .map_err(|e| format!("writing the background to {} failed: {e}", path.display()))?;
    remove_backgrounds_except(&dir, Some(&image.content_type))?;
    choose_background("own")
}

fn remove_backgrounds_except(dir: &std::path::Path, keep: Option<&str>) -> Result<(), String> {
    for t in list("BACKGROUND_IMAGE_TYPES")
        .iter()
        .filter(|t| Some(t.as_str()) != keep)
    {
        let Some(path) = background_path(dir, t) else {
            continue;
        };
        match crate::system::fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("removing {} failed: {e}", path.display())),
        }
    }
    Ok(())
}

/// Remove the person's own background; a screen that showed it goes back to the shipped one.
///
/// # Errors
/// The image cannot be removed, or the settings cannot be read or written.
pub fn remove_background() -> Result<Current, String> {
    remove_backgrounds_except(&folder()?, None)?;
    let current = read()?;
    if current.settings["background"] == json!(value("BACKGROUND_CHOICES", "own")) {
        return choose_background("shipped");
    }
    Ok(current)
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Value};

    use super::{
        apply, attachment_limit, conflict, defaults, from_stored, handoff_chars, idle_stop,
        parse_patch,
    };

    #[test]
    fn model_choices_are_kept_by_connection_and_by_role_and_project() {
        let change = |v| parse_patch(&json!({ "models": v })).expect("the change is one");
        let first = apply(
            &defaults(),
            &change(json!({
                "connections": { "claude/sign-in": { "order": ["opus", "sonnet"], "hidden": ["haiku"] } },
                "roles": { "reviewer": { "claude/sign-in": ["sonnet", "opus"] } },
                "projects": { "p1": { "codex/work": ["gpt-a"] } },
            })),
        );
        assert_eq!(
            first["models"],
            json!({
                "connections": { "claude/sign-in": { "order": ["opus", "sonnet"], "hidden": ["haiku"], "disabled": [] } },
                "roles": { "reviewer": { "claude/sign-in": ["sonnet", "opus"] } },
                "projects": { "p1": { "codex/work": ["gpt-a"] } },
            })
        );
        // A change names only what it changes: the order stays when a model is turned off, and
        // another connection's same-named model is untouched.
        let second = apply(
            &first,
            &change(json!({
                "connections": { "claude/sign-in": { "disabled": ["opus"] }, "claude/work": { "hidden": ["opus"] } },
                "roles": { "reviewer": { "claude/sign-in": null } },
                "projects": { "p1": null },
            })),
        );
        assert_eq!(
            second["models"],
            json!({
                "connections": {
                    "claude/sign-in": { "order": ["opus", "sonnet"], "hidden": ["haiku"], "disabled": ["opus"] },
                    "claude/work": { "order": [], "hidden": ["opus"], "disabled": [] },
                },
                "roles": {},
                "projects": {},
            })
        );
        // What is kept reads back as it was written.
        assert_eq!(from_stored(Some(&second)), (second.clone(), Vec::new()));
        let forgotten = apply(
            &second,
            &change(json!({ "connections": { "claude/work": null } })),
        );
        assert_eq!(
            forgotten["models"]["connections"]
                .as_object()
                .map(serde_json::Map::len),
            Some(1)
        );
    }

    #[test]
    fn model_choices_that_are_not_ones_are_refused() {
        for bad in [
            json!({ "connections": { "no-slash": { "order": [] } } }),
            json!({ "connections": { "claude/sign-in": { "order": ["a", "a"] } } }),
            json!({ "connections": { "claude/sign-in": { "order": [""] } } }),
            json!({ "connections": { "claude/sign-in": { "sorted": ["a"] } } }),
            json!({ "roles": { "owner": { "claude/sign-in": ["a"] } } }),
            json!({ "projects": { "../p": { "claude/sign-in": ["a"] } } }),
            json!({ "everything": {} }),
        ] {
            let refused = parse_patch(&json!({ "models": bad }));
            assert!(
                refused
                    .as_ref()
                    .is_err_and(|e| e.field.starts_with("models")),
                "{bad}: {refused:?}"
            );
        }
    }

    #[test]
    fn a_change_is_checked_against_the_contract() {
        assert!(parse_patch(&json!({ "theme": "dark", "dock": { "side": "right" } })).is_ok());
        assert_eq!(
            parse_patch(&json!({ "theme": "purple" }))
                .unwrap_err()
                .field,
            "theme"
        );
        assert_eq!(
            parse_patch(&json!({ "dock": { "side": "middle" } }))
                .unwrap_err()
                .field,
            "dock.side"
        );
        assert_eq!(
            parse_patch(&json!({ "textScale": 103 })).unwrap_err().field,
            "textScale"
        );
        assert!(parse_patch(&json!({ "textScale": 105.0 })).is_ok());
        assert!(parse_patch(&json!({ "colors": { "primary": "#12ab34" } })).is_ok());
        assert!(parse_patch(&json!({ "colors": { "primary": "#12AB34" } })).is_err());
        assert!(parse_patch(&json!({ "language": "zh-TW" })).is_ok());
        assert!(parse_patch(&json!({ "language": "../x" })).is_err());
        assert!(parse_patch(&json!({ "assistantPlace": { "inline": "start", "inlineOffset": 4001, "block": "top", "blockOffset": 0 } })).is_err());
        let panels = |panel: &str, width: u64| {
            parse_patch(
                &json!({ "chatPanels": { panel: { "inline": "end", "inlineOffset": 20, "block": "top", "blockOffset": 8, "width": width, "height": 500 } } }),
            )
        };
        assert!(panels("2", 420).is_ok());
        for (panel, width) in [("0", 420), ("13", 420), ("02", 420), ("2", 100)] {
            assert!(panels(panel, width).is_err(), "{panel} {width}");
        }
        assert_eq!(
            parse_patch(&json!({ "wallpaper": 1 })).unwrap_err().field,
            "wallpaper"
        );
    }

    #[test]
    fn a_nested_change_keeps_the_parts_it_does_not_name() {
        let next = apply(
            &defaults(),
            &parse_patch(&json!({ "dock": { "side": "right" } })).unwrap(),
        );
        assert_eq!(
            next["dock"],
            json!({ "side": "right", "visibility": "shown" })
        );
        let place = |inset: u64| json!({ "inline": "end", "inlineOffset": inset, "block": "top", "blockOffset": 8, "width": 420, "height": 500 });
        let placed = ["1", "2"].iter().fold(defaults(), |now, panel| {
            apply(
                &now,
                &parse_patch(&json!({ "chatPanels": { *panel: place(20) } })).unwrap(),
            )
        });
        assert_eq!(
            placed["chatPanels"],
            json!({ "1": place(20), "2": place(20) })
        );
        let next = apply(
            &defaults(),
            &parse_patch(
                &json!({ "chat": { "handoffChars": 9000 }, "contextThresholds": { "amber": 50 } }),
            )
            .unwrap(),
        );
        assert_eq!(
            idle_stop(&next),
            idle_stop(&defaults()),
            "how much a joining agent reads leaves the idle stop as it was"
        );
        assert_eq!(handoff_chars(&next), Some(9000));
        assert_eq!(
            next["contextThresholds"],
            json!({ "amber": 50, "red": defaults()["contextThresholds"]["red"] })
        );
    }

    #[test]
    fn red_is_never_lower_than_amber_whichever_mark_a_change_moves() {
        let marks = json!({ "contextThresholds": { "amber": 60, "red": 80 } });
        let (start, _) = from_stored(Some(&marks));
        let after = |change| {
            let marks = json!({ "contextThresholds": change });
            let patch = parse_patch(&marks).expect("the change is one");
            conflict(&apply(&start, &patch))
        };
        for (change, amber, red) in [
            (json!({ "amber": 90 }), "from 1 to 80", "from 90 to 100"),
            (json!({ "red": 50 }), "from 1 to 50", "from 60 to 100"),
        ] {
            let why = after(change).expect("red is lower than amber");
            assert!(why.contains(amber) && why.contains(red), "{why}");
        }
        assert_eq!(after(json!({ "amber": 80 })), None, "both at one mark");
        assert_eq!(after(json!({ "amber": 85, "red": 95 })), None);
        let kept = json!({ "theme": "dark", "contextThresholds": { "amber": 90, "red": 70 } });
        let (read, dropped) = from_stored(Some(&kept));
        assert_eq!(read["contextThresholds"], defaults()["contextThresholds"]);
        assert_eq!(read["theme"], "dark");
        assert_eq!(dropped, ["contextThresholds"]);
    }

    #[test]
    fn a_kept_setting_with_a_part_missing_reads_with_that_part_as_it_starts() {
        let (read, dropped) = from_stored(Some(&json!({ "chat": { "handoffChars": 9000 } })));
        assert_eq!(dropped, Vec::<String>::new());
        assert_eq!(idle_stop(&read), idle_stop(&defaults()));
        assert_eq!(handoff_chars(&read), Some(9000));
    }

    #[test]
    fn the_attachment_limit_is_none_until_set_and_clears_back_to_none() {
        let patch = |body| parse_patch(&body).unwrap();
        assert_eq!(attachment_limit(&defaults()), None);
        let set = apply(
            &defaults(),
            &patch(json!({ "attachments": { "maxBytes": 5_000_000 } })),
        );
        assert_eq!(attachment_limit(&set), Some(5_000_000));
        let cleared = apply(&set, &patch(json!({ "attachments": { "maxBytes": null } })));
        assert_eq!(attachment_limit(&cleared), None);
        for refused in [
            json!({ "attachments": { "maxBytes": 0 } }),
            json!({ "attachments": { "maxBytes": -1 } }),
            json!({ "attachments": { "maxBytes": "5MB" } }),
            json!({ "attachments": { "maxFiles": 3 } }),
        ] {
            assert!(parse_patch(&refused).is_err(), "{refused} was taken");
        }
    }

    #[test]
    fn the_idle_stop_and_handoff_are_defaults_the_person_changes_or_turns_off() {
        let patch = |body| parse_patch(&body).expect("the change is one");
        assert_eq!(
            idle_stop(&defaults()),
            Some(std::time::Duration::from_mins(10))
        );
        assert_eq!(handoff_chars(&defaults()), Some(60_000));
        let set = apply(
            &defaults(),
            &patch(json!({ "chat": { "idleStopMinutes": 45, "handoffChars": 200_000 } })),
        );
        assert_eq!(idle_stop(&set), Some(std::time::Duration::from_mins(45)));
        assert_eq!(handoff_chars(&set), Some(200_000));
        let off = apply(
            &set,
            &patch(json!({ "chat": { "idleStopMinutes": 0, "handoffChars": 0 } })),
        );
        assert_eq!(idle_stop(&off), None, "0 keeps every agent running");
        assert_eq!(handoff_chars(&off), None, "0 hands the whole conversation");
        for refused in [
            json!({ "chat": { "idleStopMinutes": -1 } }),
            json!({ "chat": { "handoffChars": "lots" } }),
            json!({ "chat": { "maxAgents": 3 } }),
        ] {
            assert!(parse_patch(&refused).is_err(), "{refused} was taken");
        }
    }

    #[test]
    fn the_plain_view_is_off_until_set_and_takes_only_true_or_false() {
        let patch = |body| parse_patch(&body).expect("the change is one");
        let start = defaults();
        assert_eq!(start["characters"], json!({ "plain": false }));
        let plain = apply(&start, &patch(json!({ "characters": { "plain": true } })));
        assert_eq!(plain["characters"], json!({ "plain": true }));
        let again = apply(&plain, &patch(json!({ "characters": {} })));
        assert_eq!(
            again["characters"],
            json!({ "plain": true }),
            "an empty change keeps it"
        );
        for bad in [
            json!({ "characters": { "plain": "yes" } }),
            json!({ "characters": { "plain": null } }),
            json!({ "characters": { "names": false } }),
            json!({ "characters": true }),
        ] {
            assert!(parse_patch(&bad).is_err(), "{bad} was taken");
        }
    }

    #[test]
    fn a_voice_change_is_checked_and_keeps_what_it_does_not_name() {
        let patch = |body| parse_patch(&body).unwrap();
        let chosen = apply(
            &defaults(),
            &patch(json!({ "voice": {
                "mode": "hands-free",
                "language": "ar-SA",
                "voices": { "ar-SA": "Majed", "en": "Samantha" },
                "consent": { "browser": "refused" },
            } })),
        );
        let next = apply(
            &chosen,
            &patch(json!({ "voice": {
                "autoRead": true,
                "voices": { "en": null },
                "consent": { "browser": "granted" },
            } })),
        );
        assert_eq!(
            next["voice"],
            json!({
                "engine": "browser",
                "mode": "hands-free",
                "language": "ar-SA",
                "autoRead": true,
                "voices": { "ar-SA": "Majed" },
                "consent": { "browser": "granted" },
            })
        );
        for refused in [
            json!({ "voice": { "engine": "cloud" } }),
            json!({ "voice": { "mode": "always" } }),
            json!({ "voice": { "language": "../x" } }),
            json!({ "voice": { "autoRead": "yes" } }),
            json!({ "voice": { "voices": { "en": "" } } }),
            json!({ "voice": { "consent": { "cloud": "granted" } } }),
            json!({ "voice": { "consent": { "browser": "maybe" } } }),
        ] {
            assert!(parse_patch(&refused).is_err(), "{refused} was taken");
        }
        let (kept, dropped) = from_stored(Some(&next));
        assert_eq!(kept["voice"], next["voice"]);
        assert_eq!(dropped, Vec::<String>::new());
    }

    #[test]
    fn a_stored_field_no_longer_valid_falls_back_alone() {
        let (settings, dropped) =
            from_stored(Some(&json!({ "theme": "dark", "corners": "jagged" })));
        assert_eq!(settings["theme"], "dark");
        assert_eq!(settings["corners"], "standard");
        assert_eq!(dropped, ["corners"]);
    }

    #[test]
    fn a_builders_model_order_kept_by_an_earlier_app_stays_with_every_other_choice() {
        let orders = json!({ "claude/sign-in": ["opus"] });
        let (settings, dropped) = from_stored(Some(&json!({ "models": {
            "connections": { "claude/sign-in": { "hidden": ["haiku"] } },
            "roles": { "helper": orders, "reviewer": orders },
        } })));
        assert!(dropped.is_empty(), "{dropped:?}");
        let models = &settings["models"];
        assert_eq!(
            models["roles"],
            json!({ "builder": orders, "reviewer": orders })
        );
        assert_eq!(
            models["connections"]["claude/sign-in"]["hidden"],
            json!(["haiku"])
        );
    }

    #[test]
    fn a_change_of_one_alert_leaves_the_others_and_a_warning_stays_past_its_notice() {
        let changed = |settings: &Value, change: Value| {
            let patch = parse_patch(&json!({ "alerts": change })).expect("valid");
            apply(settings, &patch)
        };
        let own = json!({ "codex": { "notice": 5, "warning": 9 } });
        let change =
            json!({ "kinds": { "largeConversation": { "shows": "notice", "agents": own } } });
        let set = changed(&defaults(), change);
        let large = &set["alerts"]["kinds"]["largeConversation"];
        assert_eq!(large["shows"], "notice");
        assert_eq!(large["notice"], 500_000_000, "what is not named stays");
        assert_eq!(large["agents"], own);
        assert_eq!(conflict(&set), None);
        let none = json!({ "kinds": { "largeConversation": { "agents": { "codex": null } } } });
        let without = changed(&set, none);
        assert_eq!(
            without["alerts"]["kinds"]["largeConversation"]["agents"],
            json!({})
        );

        let crossed = json!({ "kinds": { "lowDisk": { "notice": 1 } } });
        assert!(conflict(&changed(&defaults(), crossed)).is_some());
        for wrong in [
            json!({ "kinds": { "allSessions": { "after": 3 } } }),
            json!({ "kinds": { "lowDisk": { "agents": own } } }),
            json!({ "kinds": { "idleAgent": { "notice": 0 } } }),
            json!({ "kinds": { "other": {} } }),
        ] {
            assert!(parse_patch(&json!({ "alerts": wrong })).is_err(), "{wrong}");
        }
    }
}
