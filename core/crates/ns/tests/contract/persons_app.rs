//! The characters and skills a test's person keeps in the app.

use std::fs;
use std::path::{Path, PathBuf};

use nightshift_application::system::app_store::{AppStore, Records};
use serde_json::json;

use crate::support::Fixture;

/// The skill `key` in `folder`, with a file of its own.
pub fn skill(folder: &Path, key: &str, body: &str) {
    fs::create_dir_all(folder.join("refs")).expect("a folder");
    fs::write(
        folder.join("SKILL.md"),
        format!("---\nname: {key}\ndescription: What {key} is for.\n---\n{body}\n"),
    )
    .expect("a skill");
    fs::write(folder.join("refs/more.md"), format!("more of {key}\n")).expect("a file of it");
}

/// A person's app folder, with the characters and the skills they keep.
pub struct Person {
    pub app: PathBuf,
}

impl Person {
    /// The person of `f`, whose home its commands are given.
    pub fn of(f: &Fixture) -> Self {
        Self::at(&f.project.join(".home"))
    }

    /// The person whose home is `home`, with the characters Mo, Ada and Bo.
    fn at(home: &Path) -> Self {
        let app = home.join(".config/nightshift/app");
        fs::create_dir_all(&app).expect("the app folder");
        let person = Self { app };
        person.character("m0m0", "Mo", "Mo keeps the plan in view.", &json!([]));
        person.character(
            "k3x9",
            "Ada",
            "Ada doubts every number.",
            &json!([
                { "source": "personal", "key": "pdf", "enabled": true },
                { "source": "personal", "key": "charts", "enabled": false },
            ]),
        );
        person.character("b2b2", "Bo", "Bo writes short sentences.", &json!([]));
        skill(&person.app.join("skills/pdf"), "pdf", "PDF BODY");
        skill(&person.app.join("skills/charts"), "charts", "CHARTS BODY");
        person
    }

    pub fn character(&self, id: &str, name: &str, words: &str, skills: &serde_json::Value) {
        let record = json!({
            "id": id, "createdAt": "2026-12-13T08:00:00.000Z", "name": name,
            "instructions": words, "skills": skills,
            "preferredSeats": [{ "host": "codex", "model": "codex-only" }],
        });
        AppStore::open(&self.app)
            .and_then(|s| s.put(Records::Characters, id, &record.to_string()))
            .expect("the character is kept");
    }
}
