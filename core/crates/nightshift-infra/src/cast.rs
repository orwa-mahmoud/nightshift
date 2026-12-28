//! The characters of a shift as they stood when the shift first needed them: each character with
//! its instructions, and a copy of every skill package it works with. An agent started, resumed or
//! replaced later works from these, so an edit, a deletion or a library that goes away changes no
//! shift under way. They are the runner's own, kept with the shift's runtime files; the punch
//! list, the agents' records and the shift log name a character and its skills and hold no more.

use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

use serde_json::{json, Map, Value};

use nightshift_domain::agent_line;
use nightshift_domain::assignment::{Assignment, Unreadable};
use nightshift_domain::assignment_pick::character_id;
use nightshift_domain::assignment_places::{self, Misread, Place, Placed};
use nightshift_domain::assignment_resolve::{Available, Effective, Offer, Origin, Unusable};
use nightshift_domain::character::{shift_brief, Book, Character};
use nightshift_domain::fits;
use nightshift_domain::layout::AGENT_RECORD;
use nightshift_domain::plan_records::{self, HostSeat, RoleSeat};
use nightshift_domain::rule_schema::SEAT;
use nightshift_domain::rules::AGENTS_BLOCK;
use nightshift_domain::skill::{Package, SkillRef, SKILL_FILE};
use nightshift_domain::worker_choice::name_ok;

use crate::prompt::Prompt;
use crate::site::Site;
use crate::{hosts, lease, plugin, prefs, prompt as prompts, skills, worker, write};

/// The layout's key for the folder they are kept in.
const KEY: &str = "characters";
/// The folder of that folder that holds the skills, one folder each.
const SKILLS: &str = "skills";
/// What a kept skill is: its source, its key, what it is for.
const ABOUT: &str = "skill.json";
/// The copy of a kept skill's package.
const PACKAGE: &str = "package";
/// The field of an agent's record that names its character and its skills.
pub const ACTS_FIELD: &str = "acts";
/// The fields of an agent's record that name what it was given when it was started: its host or the
/// name of a custom agent, its model and effort, and the plan's words its place came from.
pub const HOST_FIELD: &str = "host";
pub const MODEL_FIELD: &str = "model";
pub const EFFORT_FIELD: &str = "effort";
pub const PLACE_FIELD: &str = "place";
/// The variable a launched worker is told the nonce of its lease by.
const NONCE_ENV: &str = "NIGHTSHIFT_LEASE_NONCE";

/// One skill as the shift keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptSkill {
    pub skill: SkillRef,
    pub description: String,
    /// The shift's own copy of the package.
    pub folder: PathBuf,
}

/// What a shift keeps of its characters.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Kept {
    pub characters: Vec<Character>,
    pub skills: Vec<KeptSkill>,
}

impl Kept {
    #[must_use]
    pub fn character(&self, id: &str) -> Option<&Character> {
        self.characters.iter().find(|c| c.id == id)
    }

    #[must_use]
    pub fn skill(&self, skill: &SkillRef) -> Option<&KeptSkill> {
        self.skills.iter().find(|s| s.skill == *skill)
    }

    /// Whether the shift has `skill` to give.
    ///
    /// # Errors
    /// It has none.
    pub fn offers(&self, skill: &SkillRef) -> Result<(), Unusable> {
        self.skill(skill).map(drop).ok_or(Unusable::Missing)
    }
}

fn folder(site: &Site) -> Result<PathBuf, String> {
    site.path(KEY)
        .ok_or_else(|| "this layout keeps no characters with a shift".to_owned())
}

/// The folder a skill is kept in: named by a digest, since a key may hold any character.
fn skill_folder(root: &Path, skill: &SkillRef) -> PathBuf {
    let named = format!("{}/{}", skill.source, skill.key);
    root.join(SKILLS)
        .join(nightshift_domain::retention::sha256_hex(named.as_bytes()))
}

fn entries(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let failed = |e: std::io::Error| format!("listing {} failed: {e}", dir.display());
    let listing = match fs::read_dir(dir) {
        Ok(listing) => listing,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(failed(e)),
    };
    let mut out = listing
        .map(|entry| entry.map(|e| e.path()).map_err(failed))
        .collect::<Result<Vec<_>, _>>()?;
    out.sort();
    Ok(out)
}

fn record(file: &Path) -> Result<Value, String> {
    fs::read_to_string(file)
        .map_err(|e| e.to_string())
        .and_then(|text| serde_json::from_str(&text).map_err(|e| e.to_string()))
        .map_err(|e| format!("reading {} failed: {e}", file.display()))
}

/// What the shift of `site` keeps; nothing before its first character. A kept skill whose copy
/// cannot be read is not among them, so it is taken anew.
///
/// # Errors
/// A kept record cannot be read, by its path.
pub fn load(site: &Site) -> Result<Kept, String> {
    let Some(root) = site.path(KEY) else {
        return Ok(Kept::default());
    };
    let mut kept = Kept::default();
    for file in entries(&root)? {
        if file.extension().is_some_and(|e| e == "json") {
            let c = Character::from_json(&record(&file)?)
                .map_err(|e| format!("{}: {e}", file.display()))?;
            kept.characters.push(c);
        }
    }
    for dir in entries(&root.join(SKILLS))? {
        let file = dir.join(ABOUT);
        if !file.is_file() {
            continue;
        }
        let package = dir.join(PACKAGE);
        if skills::read(&package).is_err() {
            continue;
        }
        let about = record(&file)?;
        let text = |key: &str| {
            about[key]
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| format!("{} lacks its {key}", file.display()))
        };
        kept.skills.push(KeptSkill {
            skill: SkillRef {
                source: text("source")?,
                key: text("key")?,
            },
            description: text("description")?,
            folder: package,
        });
    }
    Ok(kept)
}

/// Keep `c` as it stands now, unless the shift keeps it already.
///
/// # Errors
/// It cannot be written.
pub fn keep_character(site: &Site, c: &Character) -> Result<(), String> {
    let root = folder(site)?;
    let file = root.join(format!("{}.json", c.id));
    if file.exists() {
        return Ok(());
    }
    fs::create_dir_all(&root)
        .and_then(|()| write::replace_private(&file, &format!("{:#}\n", c.to_json())))
        .map_err(|e| format!("writing {} failed: {e}", file.display()))
}

/// Keep a copy of the skill `skill`, whose package is in `from`, unless the shift keeps one that
/// can be read. Returns what the copy leaves out, by its path in the package.
///
/// # Errors
/// The package cannot be read or copied.
pub fn keep_skill(
    site: &Site,
    skill: &SkillRef,
    description: &str,
    from: &Path,
) -> Result<Vec<String>, String> {
    let root = folder(site)?;
    let place = skill_folder(&root, skill);
    let is_kept = || skills::read(&place.join(PACKAGE)).is_ok();
    if is_kept() {
        return Ok(Vec::new());
    }
    // Filled beside its place and renamed in, so a copy cut short is never read as a skill.
    let filling = place.with_extension(std::process::id().to_string());
    let failed = |e: std::io::Error| format!("keeping a copy of {} failed: {e}", from.display());
    fs::create_dir_all(filling.join(PACKAGE)).map_err(failed)?;
    let done = skills::copy_for_reading(from, &filling.join(PACKAGE)).and_then(|left_out| {
        let about = json!({ "source": skill.source, "key": skill.key, "description": description });
        write::replace(&filling.join(ABOUT), &format!("{about:#}\n")).map_err(failed)?;
        if place.exists() && !is_kept() {
            fs::remove_dir_all(&place).map_err(failed)?;
        }
        match fs::rename(&filling, &place) {
            // Another start of this shift kept it first.
            Err(_) if is_kept() => Ok(Vec::new()),
            Err(e) => Err(failed(e)),
            Ok(()) => Ok(left_out),
        }
    });
    if filling.exists() {
        fs::remove_dir_all(&filling)
            .map_err(|e| format!("removing {} failed: {e}", filling.display()))?;
    }
    done
}

/// Every place the open work of the shift's punch list names an agent for, and every line that
/// cannot be read.
#[must_use]
pub fn places(site: &Site) -> (Vec<Placed>, Vec<Misread>) {
    let text = site
        .path("punch-list")
        .and_then(|p| crate::punch_file::read(&p).ok())
        .unwrap_or_default();
    places_in(site, &text)
}

/// As [`places`], for the punch list `text` of a plan not started yet.
#[must_use]
pub fn places_in(site: &Site, text: &str) -> (Vec<Placed>, Vec<Misread>) {
    let known = |name: &str| known(site, name);
    assignment_places::of(&plan_records::plan("", text, None), &known, &name_ok)
}

/// Whether a line of `placed` names a character or a skill.
#[must_use]
pub fn shapes_its_agent(placed: &Placed) -> bool {
    placed.lines.iter().any(|(_, said)| said.shapes_its_agent())
}

/// The project's default agent for `role`, as its rules name it: each part empty when they do not.
#[must_use]
pub fn project_seat(site: &Site, role: &str) -> RoleSeat {
    SEAT.map(|field| {
        let v = prefs::pref(site, AGENTS_BLOCK, &format!("{role}.{field}"));
        if v == "null" {
            String::new()
        } else {
            v
        }
    })
}

/// The default agent for `role` of a plan that waits, when `own`, its own rules, name one: a part
/// they leave out is the project's.
#[must_use]
pub fn plan_seat(site: &Site, own: &Map<String, Value>, role: &str) -> Option<RoleSeat> {
    let said = own.get(AGENTS_BLOCK)?.get(role)?;
    let mut seat = project_seat(site, role);
    for (part, name) in seat.iter_mut().zip(SEAT) {
        if let Some(value) = said.get(name) {
            value.as_str().unwrap_or_default().clone_into(part);
        }
    }
    Some(seat)
}

/// The rules' word for the agents of `place`.
#[must_use]
pub fn rules_role(place: Place) -> &'static str {
    match place {
        Place::Coordinator => "coordinator",
        Place::Reviewer | Place::Judge(_) => "reviewer",
        Place::AnyBuilder { .. } | Place::Builder | Place::Candidate(_) | Place::Fallback(_) => {
            nightshift_domain::shift_records::BUILDER
        }
    }
}

/// Who works as `lines` say, with the characters of `book`, the skills `skill` offers and the hosts
/// that run as `offer` says. Which models a host has is for its launch to say: a character's
/// preferred model is only ever given to the host it is for.
#[must_use]
pub fn effective(
    lines: &[(Origin, Assignment)],
    project: &RoleSeat,
    book: &Book,
    skill: &dyn Fn(&SkillRef) -> Result<(), Unusable>,
    offer: &dyn Fn(&HostSeat) -> Offer,
) -> Effective {
    Effective::of(
        lines,
        project,
        &Available {
            characters: book,
            offer,
            skill,
            untold: &|host, c| prompts::refused(host, &c.instructions),
        },
    )
}

/// Whether a word names an agent of the project: a host, or a custom agent its rules define.
#[must_use]
pub fn known(site: &Site, name: &str) -> bool {
    hosts::known(name) || worker::custom_load(site, name).is_ok()
}

/// The custom agents the project's rules define.
fn added(site: &Site) -> Vec<String> {
    worker::custom_rules(site).map_or_default(|rules| worker::custom_names(&rules))
}

/// Every agent the project can name: the hosts, then the custom agents its rules define.
#[must_use]
pub fn agents(site: &Site) -> Vec<String> {
    hosts::names()
        .into_iter()
        .map(str::to_owned)
        .chain(added(site))
        .collect()
}

/// The agents the project added that can take `role`, a role as the rules call it, on this computer.
#[must_use]
pub fn added_for(site: &Site, role: &str) -> Vec<String> {
    let mut names = added(site);
    names.retain(|name| cannot_be(site, role, name).is_none());
    names
}

/// Why `host` is given neither a model nor an effort: the project added it, and it runs its own
/// command. `None` for a host, and when neither is named.
#[must_use]
pub fn takes_no_model(host: &str, model: &str, effort: &str) -> Option<String> {
    let names_one = !model.is_empty() || !effort.is_empty();
    (names_one && !host.is_empty() && !hosts::known(host))
        .then(|| format!("{host} runs the command in rules.json and takes no model or effort"))
}

/// Why `name` is no agent the project can use: what keeps the custom agent of that name from
/// running, else that there is none and the agents there are. `None` for an agent it can use.
#[must_use]
pub fn no_agent(site: &Site, name: &str) -> Option<String> {
    if known(site, name) {
        return None;
    }
    let agents = agents(site);
    if agents.iter().any(|agent| agent == name) {
        return worker::custom_load(site, name).err();
    }
    Some(fits::AGENT.refusal(name, agents))
}

/// Why `name` cannot be the project's agent for `role`, a role as the rules call it: as [`no_agent`]
/// says, and for the Coordinator also that the project added it, since a shift is watched and brought
/// back only on a host. `None` for an agent that can.
#[must_use]
pub fn cannot_be(site: &Site, role: &str, name: &str) -> Option<String> {
    if role != rules_role(Place::Coordinator) || hosts::known(name) {
        return no_agent(site, name);
    }
    if !agents(site).iter().any(|agent| agent == name) {
        return Some(hosts::no_host(name));
    }
    Some(format!(
        "{name} is an agent of your own, which works items and cannot coordinate a shift; agents that can: {}",
        hosts::names().join(", ")
    ))
}

/// Why words that name an agent cannot be read in the project: for an agent it does not have, the
/// ones it has.
#[must_use]
pub fn misnamed(site: &Site, why: &Unreadable) -> String {
    match why {
        Unreadable::UnknownAgent(name) => no_agent(site, name).unwrap_or_else(|| why.to_string()),
        _ => why.to_string(),
    }
}

/// The character and skills the agent of `site` works with: an agent's from its record, the
/// Coordinator's from the punch list, with what the shift keeps. `None` when it has neither.
///
/// # Errors
/// What the shift keeps cannot be read.
pub fn acts(site: &Site) -> Result<Option<(Assignment, Kept)>, String> {
    let shift = site.selected_shift().unwrap_or_default();
    let is_agents = site.parent_shift().is_some();
    let said = if is_agents {
        site.layout()
            .agent_field(&shift, ACTS_FIELD)
            .and_then(|words| Assignment::read(&words, &|_| false, &name_ok).ok())
    } else {
        let (placed, _) = places(site);
        let own = placed
            .into_iter()
            .find(|p| p.place == Place::Coordinator)
            .filter(shapes_its_agent);
        match own {
            None => None,
            Some(own) => {
                let kept = load(site)?;
                if let Some(id) = character_id(&own).filter(|id| kept.character(id).is_none()) {
                    return Err(not_kept(id));
                }
                let book = Book {
                    characters: kept.characters.clone(),
                    ..Book::default()
                };
                let offered = |s: &SkillRef| kept.offers(s);
                let who = effective(
                    &own.lines,
                    &RoleSeat::default(),
                    &book,
                    &offered,
                    // It is at work already: whether its host runs is no question here.
                    &|_| Offer::Unknown,
                );
                Some(acting(&who.assignment()))
            }
        }
    };
    match said.filter(Assignment::shapes_its_agent) {
        None => Ok(None),
        Some(said) => Ok(Some((said, load(site)?))),
    }
}

/// `said` without its agent: the character and the skills alone, as a record keeps them beside the
/// agent, the model and the effort.
#[must_use]
pub fn acting(said: &Assignment) -> Assignment {
    Assignment {
        seat: None,
        ..said.clone()
    }
}

fn not_kept(id: &str) -> String {
    format!("the shift keeps no character {id}: start it again to read the character anew")
}

/// The command that reads a skill for the agent whose records are called `shift`.
fn skill_command(shift: &str) -> String {
    format!("{} skill --shift {shift}", command())
}

/// The command a session runs to read who it acts as.
#[must_use]
pub fn command() -> String {
    let ns = plugin::ns_command(plugin::root().as_deref());
    if ns.contains(' ') && !ns.contains('"') {
        format!("\"{ns}\" character")
    } else {
        format!("{ns} character")
    }
}

/// What the agent of `site` is told of its character and skills; empty when it has neither.
///
/// # Errors
/// What the shift keeps cannot be read, or no longer holds the character.
pub fn brief(site: &Site) -> Result<String, String> {
    let Some((said, kept)) = acts(site)? else {
        return Ok(String::new());
    };
    let character = said
        .character_id()
        .map(|id| kept.character(id).ok_or_else(|| not_kept(id)))
        .transpose()?;
    let skills: Vec<(SkillRef, String)> = said
        .skills_on()
        .filter_map(|s| kept.skill(s))
        .map(|s| (s.skill.clone(), s.description.clone()))
        .collect();
    Ok(shift_brief(
        character.map(|c| c.name.as_str()),
        character.map_or("", |c| &c.instructions),
        &skills,
        &skill_command(&site.selected_shift().unwrap_or_default()),
    ))
}

/// `text` with what its session is told of the character it acts as.
///
/// # Errors
/// As [`brief`].
pub fn prompt(site: &Site, text: String) -> Result<Prompt, String> {
    Ok(Prompt {
        text,
        brief: brief(site)?,
        command: own_command(site),
    })
}

/// As [`prompt`]: a brief that cannot be read is said in the shift log, and the prompt stands
/// without it.
#[must_use]
pub fn told(site: &Site, text: String) -> Prompt {
    prompt(site, text.clone()).unwrap_or_else(|why| {
        crate::shift_log::note(site, &format!("a character could not be delivered: {why}"));
        text.into()
    })
}

/// The command that tells the agent of `site` who it acts as.
fn own_command(site: &Site) -> String {
    let shift = site.selected_shift().unwrap_or_default();
    format!("{} --shift {shift}", command())
}

/// What a conversation that goes on is told, in case it lost who it acts as: one sentence, empty
/// when it acts as nobody.
#[must_use]
pub fn reminder(site: &Site) -> String {
    let Ok(Some((said, kept))) = acts(site) else {
        return String::new();
    };
    let name = said.character_id().and_then(|id| kept.character(id));
    let who = name.map_or("with skills of your own".to_owned(), |c| {
        format!("as {}", c.name)
    });
    format!(
        " You work {who} in this shift: `{}` prints what that means again.",
        own_command(site)
    )
}

/// Refuses a session that asks for what another agent was given. A worker Nightshift launched
/// holds the nonce of its own lease. A session without one is the Coordinator's conversation, with
/// the subagents it starts, or a custom agent: none of their agents holds a nonce either.
///
/// # Errors
/// The agent of `site` is not the one that asks.
pub fn may_ask(site: &Site) -> Result<(), String> {
    let nonce = |site: &Site| lease::load(site).map_or_default(|l| l.nonce);
    let caller = std::env::var(NONCE_ENV).unwrap_or_default();
    let own = nonce(site);
    let parent = site
        .parent_shift()
        .map_or_default(|shift| nonce(&site.for_shift(&shift)));
    let is_its_own = if own.is_empty() {
        caller.is_empty() || caller == parent
    } else {
        caller == own
    };
    if is_its_own {
        return Ok(());
    }
    let name = site.selected_shift().unwrap_or_default();
    Err(match site.path(AGENT_RECORD).filter(|f| f.is_file()) {
        Some(_) => format!(
            "this session is not {}, and an agent reads only what it was given itself",
            agent_line::words(&name)
        ),
        None => format!(
            "this session is not the Coordinator of the shift {name}, and an agent reads only what it was given itself"
        ),
    })
}

/// The kept skill `asked`, when the agent of `site` has it.
///
/// # Errors
/// The agent has no such skill, or what the shift keeps cannot be read.
pub fn own_skill(site: &Site, asked: &SkillRef) -> Result<KeptSkill, String> {
    let named = format!("{}/{}", asked.source, asked.key);
    let Some((said, kept)) = acts(site)? else {
        return Err("this agent has no character and no skills in this shift".to_owned());
    };
    if !said.skills_on().any(|s| s == asked) {
        let on: Vec<String> = said
            .skills_on()
            .map(|s| format!("{}/{}", s.source, s.key))
            .collect();
        let has = if on.is_empty() {
            "it has none".to_owned()
        } else {
            format!("it has {}", on.join(", "))
        };
        return Err(format!("{named} is not a skill of this assignment: {has}"));
    }
    kept.skill(asked)
        .cloned()
        .ok_or_else(|| format!("the shift keeps no copy of {named}"))
}

impl KeptSkill {
    /// Its package.
    ///
    /// # Errors
    /// Its `SKILL.md` cannot be read.
    pub fn package(&self) -> Result<Package, String> {
        skills::read(&self.folder)
    }

    /// The files beside its `SKILL.md`, by their path in the package.
    ///
    /// # Errors
    /// A folder of it cannot be listed.
    pub fn files(&self) -> Result<Vec<String>, String> {
        let mut out = BTreeSet::new();
        let mut folders = vec![self.folder.clone()];
        while let Some(dir) = folders.pop() {
            for path in entries(&dir)? {
                if path.is_dir() {
                    folders.push(path);
                    continue;
                }
                let inside = path.strip_prefix(&self.folder).unwrap_or(&path);
                let words: Vec<_> = inside
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy())
                    .collect();
                out.insert(words.join("/"));
            }
        }
        out.remove(SKILL_FILE);
        Ok(out.into_iter().collect())
    }

    /// The file `asked` of the package, read.
    ///
    /// # Errors
    /// A path that leads out of the package, or a file that is not there or cannot be read.
    pub fn file(&self, asked: &str) -> Result<Vec<u8>, String> {
        let inside = Path::new(asked)
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
        let file = self.folder.join(asked);
        let resolved = || {
            Some((
                fs::canonicalize(&file).ok()?,
                fs::canonicalize(&self.folder).ok()?,
            ))
        };
        let leads_out = resolved().is_some_and(|(file, folder)| !file.starts_with(folder));
        if !inside || leads_out {
            return Err(format!(
                "{asked} is not inside the skill {}: name one of its own files",
                self.skill.key
            ));
        }
        fs::read(&file).map_err(|e| {
            format!(
                "the skill {} has no file {asked} to read: {e}",
                self.skill.key
            )
        })
    }
}
