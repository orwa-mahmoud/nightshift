//! The person's skills and where they come from: their own, kept as `SKILL.md` packages in the app
//! folder, and the local libraries they add, read in place and never written. A skill is known by
//! its source and its key, so two libraries may share a name. Customizing a library's skill copies
//! it as one of the person's own and leaves the library as it is. Characters keep only which skills
//! they have; what a skill says is read here, from its source, each time it is needed.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{json, Value};

use nightshift_domain::character::Offered;
use nightshift_domain::fits::{titled, LIBRARY, SKILL};
use nightshift_domain::skill::{Package, SkillRef, SKILL_FILE};
use nightshift_infra::app_store::{AppStore, Lazy};
use nightshift_infra::skills::{self as files, Unreadable};

use super::contract::{number, pattern, text, value};

/// Why a skills request did not do what was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkillError {
    /// No such skill or library.
    Unknown(String),
    /// The request cannot be done as asked, in words a person reads.
    Invalid(String),
    /// A record or a file cannot be read or written.
    Store(String),
}

impl std::fmt::Display for SkillError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (Self::Unknown(why) | Self::Invalid(why) | Self::Store(why)) = self;
        f.write_str(why)
    }
}

/// The source of the person's own skills.
fn personal() -> &'static str {
    text("PERSONAL_SKILL_SOURCE")
}

/// What the agent is told a skill of the person's own comes from.
const PERSONAL_TO_AGENT: &str = "your own";

/// A local library the person added: its id, the name they gave it and its folder.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Library {
    id: String,
    name: String,
    path: PathBuf,
    added_at: String,
}

impl Library {
    fn to_record(&self) -> Value {
        json!({ "id": self.id, "name": self.name, "path": self.path.to_string_lossy(), "addedAt": self.added_at })
    }

    fn from_record(id: &str, record: &str) -> Result<Self, String> {
        let v: Value = serde_json::from_str(record)
            .map_err(|e| format!("the skill library {id} is not JSON: {e}"))?;
        let field = |k: &str| {
            v.get(k)
                .and_then(Value::as_str)
                .map(str::to_owned)
                .ok_or_else(|| format!("the skill library {id} lacks its {k}"))
        };
        Ok(Self {
            id: id.to_owned(),
            name: field("name")?,
            path: PathBuf::from(field("path")?),
            added_at: field("addedAt")?,
        })
    }
}

/// A library's id, from its folder: the same folder added again is the same source, so the
/// characters that kept its skills find them again.
fn library_id(path: &Path) -> String {
    let digest = nightshift_domain::retention::sha256_hex(path.to_string_lossy().as_bytes());
    digest[..LIBRARY_ID_LEN].to_owned()
}

/// How many hex digits of its folder's digest a library's id keeps.
const LIBRARY_ID_LEN: usize = 16;

/// One source as it was found: its contract shape, and its skills when it could be read.
struct Read {
    id: String,
    name: String,
    kind: &'static str,
    path: PathBuf,
    state: &'static str,
    problem: Option<String>,
}

/// A skill as it is listed, and where its package is.
#[derive(Debug, Clone)]
pub struct Listed {
    pub skill: SkillRef,
    pub description: String,
    pub folder: PathBuf,
    /// The source's name as the agent is told it.
    pub source_name: String,
    pub origin: Option<Value>,
}

impl Listed {
    /// As an agent is told it.
    fn offered(&self) -> Offered {
        Offered {
            key: self.skill.key.clone(),
            source: self.source_name.clone(),
            description: self.description.clone(),
            file: self.folder.join(SKILL_FILE).to_string_lossy().into_owned(),
        }
    }
}

/// Every source, skill and problem, as they stand on disk now.
pub struct Listing {
    sources: Vec<Read>,
    pub skills: Vec<Listed>,
    problems: Vec<(String, PathBuf, String)>,
}

impl Listing {
    /// Every library the person added, by its id, its name and its folder.
    pub fn libraries(&self) -> impl Iterator<Item = (&str, &str, &Path)> {
        self.sources
            .iter()
            .filter(|s| s.id != personal())
            .map(|s| (s.id.as_str(), s.name.as_str(), s.path.as_path()))
    }

    /// What cannot be offered, each by its source's id, its folder and why: a whole source, or a
    /// package in one.
    pub fn problems(&self) -> impl Iterator<Item = (&str, &Path, &str)> {
        let whole = self
            .sources
            .iter()
            .filter_map(|s| Some((s.id.as_str(), s.path.as_path(), s.problem.as_deref()?)));
        let packages = self
            .problems
            .iter()
            .map(|(id, folder, why)| (id.as_str(), folder.as_path(), why.as_str()));
        whole.chain(packages)
    }

    /// The skill `r` names, when it can be offered.
    #[must_use]
    pub fn find(&self, r: &SkillRef) -> Option<&Listed> {
        self.skills.iter().find(|s| &s.skill == r)
    }

    /// That no source offers the skill `r` names, and the skills there are, each by its source's
    /// id and its key.
    #[must_use]
    pub fn no_skill(&self, r: &SkillRef) -> String {
        let named = |r: &SkillRef| format!("{}/{}", r.source, r.key);
        SKILL.refusal(&named(r), self.skills.iter().map(|s| named(&s.skill)))
    }

    /// That no library has the id `said`, and the ones the person added.
    #[must_use]
    pub fn no_library(&self, said: &str) -> String {
        LIBRARY.refusal(said, self.libraries().map(|(id, name, _)| titled(id, name)))
    }

    /// The skill `key` names without its source: the person's own before a library's, and the
    /// libraries in the order they were added.
    #[must_use]
    pub fn find_by_key(&self, key: &str) -> Option<&Listed> {
        self.skills.iter().find(|s| s.skill.key == key)
    }

    /// As the contract's `SkillsResponse` shapes it.
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "sources": self.sources.iter().map(|s| json!({
                "id": s.id, "name": s.name, "kind": s.kind, "path": s.path.to_string_lossy(),
                "state": s.state, "problem": s.problem,
            })).collect::<Vec<_>>(),
            "skills": self.skills.iter().map(summary).collect::<Vec<_>>(),
            "problems": self.problems.iter().map(|(source, folder, problem)| json!({
                "source": source, "folder": folder.to_string_lossy(), "problem": problem,
            })).collect::<Vec<_>>(),
        })
    }

    /// Adds one source's packages: a broken one, or a key more than one package uses, is a problem.
    fn take_found(
        &mut self,
        found: Vec<files::Found>,
        by_key: &BTreeMap<String, usize>,
        id: &str,
        is_own: bool,
        origins: &BTreeMap<String, Value>,
        told: &str,
    ) {
        for f in found {
            match f.package {
                Err(why) => self.problems.push((id.to_owned(), f.folder, why)),
                Ok(p) if by_key.get(&p.key).copied().unwrap_or_default() > 1 => {
                    self.problems.push((
                        id.to_owned(),
                        f.folder,
                        format!(
                            "more than one package here is called {}, so none of them is offered",
                            p.key
                        ),
                    ));
                }
                Ok(p) => self.skills.push(Listed {
                    origin: if is_own {
                        origins.get(&p.key).cloned().filter(|o| !o.is_null())
                    } else {
                        None
                    },
                    skill: SkillRef {
                        source: id.to_owned(),
                        key: p.key,
                    },
                    description: p.description,
                    folder: f.folder,
                    source_name: told.to_owned(),
                }),
            }
        }
    }
}

fn summary(s: &Listed) -> Value {
    json!({
        "source": s.skill.source, "key": s.skill.key, "description": s.description,
        "folder": s.folder.to_string_lossy(), "origin": s.origin,
    })
}

/// A key the person can give a skill of their own.
fn check_key(key: &str) -> Result<(), SkillError> {
    let max = usize::try_from(number("SKILL_KEY_MAX")).unwrap_or(usize::MAX);
    if !pattern("SKILL_KEY_PATTERN").is_match(key) {
        return Err(SkillError::Invalid(format!(
            "{key:?} cannot be a skill's key: use lowercase letters and digits, words joined by single hyphens"
        )));
    }
    if key.chars().count() > max {
        return Err(SkillError::Invalid(format!(
            "a skill's key is at most {max} characters"
        )));
    }
    Ok(())
}

/// A description a skill of the person's own can have: one line, not blank, not too long.
fn check_description(description: &str) -> Result<(), SkillError> {
    let max = usize::try_from(number("SKILL_DESCRIPTION_MAX")).unwrap_or(usize::MAX);
    if description.trim().is_empty() {
        return Err(SkillError::Invalid(
            "a skill needs a short description of what it is for".to_owned(),
        ));
    }
    if description.contains(['\n', '\r']) {
        return Err(SkillError::Invalid(
            "a skill's description is one line".to_owned(),
        ));
    }
    if description.chars().count() > max {
        return Err(SkillError::Invalid(format!(
            "a skill's description is at most {max} characters"
        )));
    }
    Ok(())
}

fn text_field(body: &Value, field: &str) -> Result<Option<String>, SkillError> {
    match body.get(field) {
        None => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(SkillError::Invalid(format!("{field} must be text"))),
    }
}

fn required(body: &Value, field: &str) -> Result<String, SkillError> {
    text_field(body, field)?.ok_or_else(|| SkillError::Invalid(format!("{field} is required")))
}

/// Only the fields `allowed` names may be in `body`.
fn only(body: &Value, allowed: &[&str], what: &str) -> Result<(), SkillError> {
    let fields = body
        .as_object()
        .ok_or_else(|| SkillError::Invalid(format!("{what} is an object")))?;
    match fields.keys().find(|k| !allowed.contains(&k.as_str())) {
        Some(k) => Err(SkillError::Invalid(format!("{k} is not a field of {what}"))),
        None => Ok(()),
    }
}

/// The person's skills and libraries.
pub struct Skills {
    app_folder: PathBuf,
    store: Lazy,
}

impl Skills {
    /// The skills kept in `app_folder`, and the libraries its store names.
    #[must_use]
    pub fn new(app_folder: PathBuf) -> Arc<Self> {
        Arc::new(Self {
            store: Lazy::new(app_folder.clone()),
            app_folder,
        })
    }

    fn with_store<T>(
        &self,
        work: impl FnOnce(&AppStore) -> Result<T, String>,
    ) -> Result<T, SkillError> {
        self.store.with(work).map_err(SkillError::Store)
    }

    fn personal_folder(&self) -> PathBuf {
        files::personal_folder(&self.app_folder)
    }

    /// Every library, in the order it was added.
    fn libraries(&self) -> Result<Vec<Library>, SkillError> {
        let mut all = self
            .with_store(AppStore::skill_libraries)?
            .iter()
            .map(|(id, record)| Library::from_record(id, record))
            .collect::<Result<Vec<_>, _>>()
            .map_err(SkillError::Store)?;
        all.sort_by(|a, b| (&a.added_at, &a.id).cmp(&(&b.added_at, &b.id)));
        Ok(all)
    }

    /// Where each skill of the person's own was customized from, by key.
    fn origins(&self) -> Result<BTreeMap<String, Value>, SkillError> {
        self.with_store(AppStore::personal_skills)?
            .into_iter()
            .map(|(key, record)| {
                serde_json::from_str::<Value>(&record)
                    .map_err(|e| {
                        SkillError::Store(format!(
                            "the record of your skill {key} is not JSON: {e}"
                        ))
                    })
                    .map(|v| (key, v.get("origin").cloned().unwrap_or(Value::Null)))
            })
            .collect()
    }

    /// Every source, the skills each offers and the packages that cannot be offered, read from
    /// disk now.
    ///
    /// # Errors
    /// The store cannot be read.
    pub fn listing(&self) -> Result<Listing, SkillError> {
        let origins = self.origins()?;
        let mut listing = Listing {
            sources: Vec::new(),
            skills: Vec::new(),
            problems: Vec::new(),
        };
        let own = (
            personal().to_owned(),
            String::new(),
            value("SKILL_SOURCE_KINDS", "personal"),
            self.personal_folder(),
            PERSONAL_TO_AGENT.to_owned(),
        );
        let libraries = self.libraries()?.into_iter().map(|l| {
            (
                l.id,
                l.name.clone(),
                value("SKILL_SOURCE_KINDS", "library"),
                l.path,
                l.name,
            )
        });
        for (id, name, kind, path, told) in std::iter::once(own).chain(libraries) {
            let is_own = id == personal();
            let found = match files::scan(&path) {
                Ok(found) => Ok(found),
                // The person's own folder is made with their first skill.
                Err(Unreadable::Missing) if is_own => Ok(Vec::new()),
                Err(e) => Err(e),
            };
            let (state, problem) = match &found {
                Ok(_) => (value("SKILL_SOURCE_STATES", "ready"), None),
                Err(Unreadable::Missing) => (
                    value("SKILL_SOURCE_STATES", "missing"),
                    Some(format!("{} is not there", path.display())),
                ),
                Err(Unreadable::Failed(why)) => (
                    value("SKILL_SOURCE_STATES", "unreadable"),
                    Some(why.clone()),
                ),
            };
            let found = found.unwrap_or_default();
            let mut by_key: BTreeMap<String, usize> = BTreeMap::new();
            for f in &found {
                if let Ok(p) = &f.package {
                    *by_key.entry(p.key.clone()).or_default() += 1;
                }
            }
            listing.take_found(found, &by_key, &id, is_own, &origins, &told);
            listing.sources.push(Read {
                id,
                name,
                kind,
                path,
                state,
                problem,
            });
        }
        Ok(listing)
    }

    /// Every source, skill and problem, as the contract's `SkillsResponse` shapes them.
    ///
    /// # Errors
    /// The store cannot be read.
    pub fn list(&self) -> Result<Value, SkillError> {
        Ok(self.listing()?.to_json())
    }

    fn listed(&self, r: &SkillRef) -> Result<Listed, SkillError> {
        self.listing()?
            .find(r)
            .cloned()
            .ok_or_else(|| SkillError::Unknown(format!("{}/{}", r.source, r.key)))
    }

    /// One skill with its instructions, as the contract's `Skill` shapes it.
    ///
    /// # Errors
    /// No such skill, or its package cannot be read.
    pub fn get(&self, r: &SkillRef) -> Result<Value, SkillError> {
        let listed = self.listed(r)?;
        let package = files::read(&listed.folder).map_err(SkillError::Store)?;
        let mut v = summary(&listed);
        v["instructions"] = Value::String(package.instructions);
        Ok(v)
    }

    /// Make a skill of the person's own from a `SkillDraft`.
    ///
    /// # Errors
    /// A key or description that cannot be one, a key already used, or a package that cannot be
    /// written.
    pub fn create(&self, draft: &Value) -> Result<Value, SkillError> {
        only(
            draft,
            &["key", "description", "instructions"],
            "a new skill",
        )?;
        let key = required(draft, "key")?;
        let description = required(draft, "description")?.trim().to_owned();
        check_key(&key)?;
        check_description(&description)?;
        let package = Package {
            key: key.clone(),
            description,
            instructions: required(draft, "instructions")?,
            other: Vec::new(),
        };
        files::create(&self.personal_folder(), &package).map_err(SkillError::Invalid)?;
        self.keep_origin(&key, &Value::Null)?;
        self.get(&SkillRef {
            source: personal().to_owned(),
            key,
        })
    }

    fn keep_origin(&self, key: &str, origin: &Value) -> Result<(), SkillError> {
        let record = json!({ "key": key, "origin": origin, "createdAt": nightshift_infra::clock::utc_millis() });
        self.with_store(|store| store.put_personal_skill(key, &record.to_string()))
    }

    /// Change a skill of the person's own: each field a `SkillChange` names is set. A library's
    /// skill is never changed; it is customized instead.
    ///
    /// # Errors
    /// A library's skill, no such skill, a field that cannot take its value, or a package that
    /// cannot be written.
    pub fn change(&self, r: &SkillRef, change: &Value) -> Result<Value, SkillError> {
        if r.source != personal() {
            return Err(SkillError::Invalid(format!(
                "{} comes from a library, which is never changed: customize it to make your own copy",
                r.key
            )));
        }
        only(
            change,
            &["description", "instructions"],
            "a change to a skill",
        )?;
        let listed = self.listed(r)?;
        let mut package = files::read(&listed.folder).map_err(SkillError::Store)?;
        if let Some(d) = text_field(change, "description")? {
            check_description(d.trim())?;
            d.trim().clone_into(&mut package.description);
        }
        if let Some(i) = text_field(change, "instructions")? {
            package.instructions = i;
        }
        files::write(&listed.folder, &package).map_err(SkillError::Store)?;
        self.get(r)
    }

    /// Copy a skill, every file of it, as one of the person's own under the key a
    /// `SkillCustomization` names. Its source is only read.
    ///
    /// # Errors
    /// No such skill, a key that cannot be one or is already used, or a package that cannot be
    /// copied.
    pub fn customize(&self, body: &Value) -> Result<Value, SkillError> {
        only(body, &["source", "key", "as"], "a customization")?;
        let from = SkillRef {
            source: required(body, "source")?,
            key: required(body, "key")?,
        };
        let key = required(body, "as")?;
        check_key(&key)?;
        let listing = self.listing()?;
        let listed = listing
            .find(&from)
            .ok_or_else(|| SkillError::Invalid(listing.no_skill(&from)))?;
        files::copy(&listed.folder, &self.personal_folder(), &key).map_err(SkillError::Invalid)?;
        let origin = json!({
            "source": from.source,
            "sourceName": if from.source == personal() { "" } else { listed.source_name.as_str() },
            "key": from.key,
        });
        self.keep_origin(&key, &origin)?;
        self.get(&SkillRef {
            source: personal().to_owned(),
            key,
        })
    }

    /// Add a local folder of skill packages as a library, from a `SkillLibraryDraft`, and answer
    /// its id. Nothing in it is copied, installed or run.
    ///
    /// # Errors
    /// A name that is blank or already used, a path that is not an existing folder or is already a
    /// library, or a record that cannot be kept.
    pub fn add_library(&self, draft: &Value) -> Result<String, SkillError> {
        only(draft, &["name", "path"], "a new skill library")?;
        let name = required(draft, "name")?.trim().to_owned();
        if name.is_empty() || name.contains(['\n', '\r']) {
            return Err(SkillError::Invalid(
                "a library needs a name of one line".to_owned(),
            ));
        }
        let given = nightshift_infra::registrations::from_home(required(draft, "path")?.trim());
        if !given.is_absolute() {
            return Err(SkillError::Invalid(format!(
                "{} is not a full path: give the library's folder from the root",
                given.display()
            )));
        }
        let path = std::fs::canonicalize(&given).map_err(|e| {
            SkillError::Invalid(format!("{} cannot be opened: {e}", given.display()))
        })?;
        if !path.is_dir() {
            return Err(SkillError::Invalid(format!(
                "{} is not a folder",
                given.display()
            )));
        }
        // Before the person's first skill their folder is not there, and nothing can be inside it.
        let own = std::fs::canonicalize(self.personal_folder())
            .unwrap_or_else(|_| self.personal_folder());
        if path.starts_with(&own) || own.starts_with(&path) {
            return Err(SkillError::Invalid(
                "your own skills are already offered: add a folder that neither holds them nor is inside them".to_owned(),
            ));
        }
        let libraries = self.libraries()?;
        if let Some(l) = libraries
            .iter()
            .find(|l| l.name.to_lowercase() == name.to_lowercase())
        {
            return Err(SkillError::Invalid(format!(
                "a library is already called {}",
                l.name
            )));
        }
        if let Some(l) = libraries.iter().find(|l| l.path == path) {
            return Err(SkillError::Invalid(format!(
                "{} is already the library {}",
                path.display(),
                l.name
            )));
        }
        let library = Library {
            id: library_id(&path),
            name,
            path,
            added_at: nightshift_infra::clock::utc_millis(),
        };
        let record = library.to_record().to_string();
        self.with_store(|store| store.put_skill_library(&library.id, &record))?;
        Ok(library.id)
    }

    /// Forget the library `id`. Its folder is left as it is, and a character that has one of its
    /// skills keeps it, shown as missing, until the person removes it or adds the library again.
    ///
    /// # Errors
    /// No such library, or a record that cannot be kept.
    pub fn remove_library(&self, id: &str) -> Result<(), SkillError> {
        if !self.libraries()?.iter().any(|l| l.id == id) {
            return Err(SkillError::Unknown(id.to_owned()));
        }
        self.with_store(|store| store.remove_skill_library(id))
    }

    /// The skills of `refs` that can be offered now, in their order, as an agent is told them.
    /// One whose source or package is gone is not offered; the screens show it as missing.
    ///
    /// # Errors
    /// The store cannot be read.
    pub fn offered<'a>(
        &self,
        refs: impl Iterator<Item = &'a SkillRef>,
    ) -> Result<Vec<Offered>, SkillError> {
        let listing = self.listing()?;
        Ok(refs
            .filter_map(|r| listing.find(r))
            .map(Listed::offered)
            .collect())
    }

    /// The skill `key` names without its source, as an agent is told it; `None` when no source
    /// offers it.
    ///
    /// # Errors
    /// The store cannot be read.
    pub fn offered_by_key(&self, key: &str) -> Result<Option<Offered>, SkillError> {
        Ok(self.listing()?.find_by_key(key).map(Listed::offered))
    }
}
