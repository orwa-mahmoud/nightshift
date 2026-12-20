//! Which ignored files a tool makes again, and which a person or an agent may have written or kept
//! inside a folder that a tool fills. A folder's name says only what the folder is for: whatever
//! lies in it is judged by its own name and by where it is.

/// What fills a folder that has the name of build output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filled {
    /// A package manager, with whole packages of other people's files.
    Packages,
    /// One tool, for itself: a cache in a folder of the tool's own name.
    Cache,
    /// A build or a test run, whose folder other people use too.
    Output,
}

/// Folders that package managers, compilers and test tools fill and can fill again.
const FOLDERS: [(&str, Filled); 24] = [
    ("target", Filled::Output),
    ("node_modules", Filled::Packages),
    ("dist", Filled::Output),
    ("build", Filled::Output),
    (".next", Filled::Cache),
    (".nuxt", Filled::Cache),
    (".output", Filled::Output),
    (".svelte-kit", Filled::Cache),
    (".angular", Filled::Cache),
    (".astro", Filled::Cache),
    (".turbo", Filled::Cache),
    (".vite", Filled::Cache),
    (".parcel-cache", Filled::Cache),
    (".gradle", Filled::Cache),
    (".dart_tool", Filled::Cache),
    ("__pycache__", Filled::Cache),
    (".pytest_cache", Filled::Cache),
    (".mypy_cache", Filled::Cache),
    (".ruff_cache", Filled::Cache),
    (".tox", Filled::Packages),
    (".venv", Filled::Packages),
    ("coverage", Filled::Output),
    (".nyc_output", Filled::Cache),
    (".eggs", Filled::Packages),
];

/// Files the same tools and the desktop write beside a person's own.
const FILES: [&str; 5] = [
    ".DS_Store",
    "Thumbs.db",
    ".eslintcache",
    ".coverage",
    "next-env.d.ts",
];
const FILE_ENDINGS: [&str; 2] = [".pyc", ".tsbuildinfo"];

/// What fills the folder called `name`; `None` for a folder no tool is known to fill.
#[must_use]
pub fn filled(name: &str) -> Option<Filled> {
    FOLDERS.iter().find(|(n, _)| *n == name).map(|(_, f)| *f)
}

/// Whether an ignored entry, as Git lists it (a folder ends in `/`), has the name of build output.
/// Only its own name counts: a file listed by itself inside a `build` folder may be a person's.
#[must_use]
pub fn is_named_so(entry: &str) -> bool {
    let name = |path: &str| path.rsplit('/').next().unwrap_or_default().to_owned();
    if let Some(folder) = entry.strip_suffix('/') {
        return filled(&name(folder)).is_some();
    }
    let file = name(entry);
    FILES.contains(&file.as_str()) || FILE_ENDINGS.iter().any(|end| file.ends_with(end))
}

/// Endings of environment files that hold no values of anybody's.
const BLANK_ENVIRONMENTS: [&str; 5] = ["example", "sample", "template", "dist", "defaults"];
/// Files that hold a key or a password.
const SECRETS: [&str; 10] = [
    "id_rsa",
    "id_dsa",
    "id_ecdsa",
    "id_ed25519",
    ".netrc",
    ".pgpass",
    ".htpasswd",
    ".npmrc",
    ".pypirc",
    ".envrc",
];
const SECRET_ENDINGS: [&str; 12] = [
    "pem", "key", "p12", "pfx", "p8", "jks", "keystore", "ppk", "kdbx", "gpg", "asc", "ovpn",
];
const DATABASE_ENDINGS: [&str; 11] = [
    "sqlite", "sqlite3", "db", "db3", "mdb", "accdb", "duckdb", "sql", "dump", "rdb", "realm",
];
/// What people write: documents, tables, drawings, settings, patches, scripts and sources.
const DOCUMENT_ENDINGS: [&str; 52] = [
    "md",
    "markdown",
    "mdx",
    "rst",
    "org",
    "adoc",
    "txt",
    "doc",
    "docx",
    "odt",
    "rtf",
    "pdf",
    "xls",
    "xlsx",
    "ods",
    "csv",
    "tsv",
    "ppt",
    "pptx",
    "ipynb",
    "pages",
    "numbers",
    "drawio",
    "excalidraw",
    "psd",
    "sketch",
    "fig",
    "patch",
    "diff",
    "orig",
    "rej",
    "bak",
    "swp",
    "bundle",
    "sh",
    "ps1",
    "bat",
    "eml",
    "yaml",
    "yml",
    "toml",
    "ini",
    "cfg",
    "conf",
    "rs",
    "py",
    "go",
    "java",
    "kt",
    "swift",
    "rb",
    "php",
];
/// The ones nobody but a person writes, wherever they lie.
const NOTES: [&str; 4] = ["md", "markdown", "docx", "pdf"];
/// Words in a file's name that say a person or an agent keeps it.
const KEPT_WORDS: [&str; 20] = [
    "evidence",
    "note",
    "notes",
    "todo",
    "todos",
    "handover",
    "handoff",
    "backup",
    "draft",
    "drafts",
    "secret",
    "secrets",
    "credential",
    "credentials",
    "password",
    "passwords",
    "screenshot",
    "screenshots",
    "recording",
    "findings",
];
/// What a bundler or compiler writes, whose names come from the sources.
const PRODUCT_ENDINGS: [&str; 16] = [
    "js", "mjs", "cjs", "css", "map", "html", "ts", "mts", "cts", "d", "o", "rlib", "rmeta",
    "class", "woff2", "wasm",
];
/// Text files that tools write into what they fill.
const TOOL_TEXTS: [&str; 18] = [
    "robots.txt",
    "cmakecache.txt",
    "cmakelists.txt",
    "install_manifest.txt",
    "link.txt",
    "r.txt",
    "package-aware-r.txt",
    "mapping.txt",
    "usage.txt",
    "seeds.txt",
    "configuration.txt",
    "resources.txt",
    "missing_rules.txt",
    "coverage.txt",
    "bundle_dmg.sh",
    "lock.yaml",
    ".modules.yaml",
    ".yarn-state.yml",
];
const TOOL_TEXT_WORDS: [&str; 5] = ["license", "licence", "copying", "copyright", "notice"];
/// Folders inside a build's output whose text files and sources are the build's own.
const TOOL_TEXT_FOLDERS: [&str; 4] = ["intermediates", "outputs", "tmp", "logs"];
const GENERATED: &str = "generated";
const REPORTS: &str = "reports";

/// Whether what a tool writes into `folder`, inside a build's output, reads as a person's would.
fn is_tools_own(folder: &str) -> bool {
    TOOL_TEXT_FOLDERS.contains(&folder)
        || folder.starts_with(GENERATED)
        || folder.ends_with(REPORTS)
}

/// The folder in which everything is kept on purpose.
#[must_use]
pub fn keeps_all(folder: &str) -> bool {
    folder.eq_ignore_ascii_case("evidence")
}

fn is_environment(name: &str) -> bool {
    const ENV: &str = ".env";
    let of = name.strip_prefix(ENV);
    if of == Some("") || name.strip_suffix(ENV).is_some() {
        return true;
    }
    of.and_then(|rest| rest.strip_prefix('.'))
        .is_some_and(|rest| {
            !rest
                .split('.')
                .any(|part| BLANK_ENVIRONMENTS.contains(&part))
        })
}

/// Whether the file `name` may be something a person or an agent wrote or keeps, where `within`
/// fills the folder and `up` names the folders between that one and the file.
#[must_use]
pub fn may_be_kept(name: &str, within: Filled, up: &[String]) -> bool {
    let name = name.to_ascii_lowercase();
    if is_environment(&name) || SECRETS.contains(&name.as_str()) {
        return true;
    }
    let (stem, ending) = match name.rsplit_once('.') {
        Some((stem, ending)) if !stem.is_empty() => (stem, ending),
        _ => (name.as_str(), ""),
    };
    if SECRET_ENDINGS.contains(&ending) {
        return true;
    }
    let cache = within == Filled::Cache;
    if DATABASE_ENDINGS.contains(&ending) {
        // Several tools keep their cache in a database.
        return !cache;
    }
    if DOCUMENT_ENDINGS.contains(&ending) {
        let readme = stem == "readme" && up.is_empty() && within != Filled::Output;
        let tools = TOOL_TEXTS.contains(&name.as_str())
            || TOOL_TEXT_WORDS.iter().any(|word| name.contains(word))
            || !NOTES.contains(&ending) && up.iter().any(|f| is_tools_own(f));
        return !(tools || readme);
    }
    !cache
        && !PRODUCT_ENDINGS.contains(&ending)
        && stem
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|word| KEPT_WORDS.contains(&word))
}

/// Whether a folder called `name` is one a compiler names after what it holds, such as Cargo's
/// `openssl-sys-0123456789abcdef` or the `0123456789abcdef` inside `openssl-sys`.
#[must_use]
pub fn is_hashed(name: &str) -> bool {
    const DIGITS: usize = 16;
    let hash = name.rsplit('-').next().unwrap_or_default();
    hash.len() == DIGITS && hash.bytes().all(|b| b.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_names_tools_give_count_as_build_output() {
        for entry in [
            "target/",
            "app/node_modules/",
            "src/__pycache__/",
            "a/b.pyc",
            ".DS_Store",
        ] {
            assert!(is_named_so(entry), "{entry}");
        }
        for entry in [
            ".env",
            ".env.local",
            "build/local.cfg",
            "dist/.env",
            "target/notes/",
            "data/",
            "target",
            "key.pem",
        ] {
            assert!(!is_named_so(entry), "{entry}");
        }
    }

    #[test]
    fn what_a_person_keeps_is_told_from_what_a_build_writes() {
        for name in [
            ".env",
            ".env.production",
            "prod.env",
            "notes.md",
            "NOTES",
            "TODO",
            "app.sqlite",
            "server.key",
            "id_ed25519",
            "evidence.json",
            "login-screenshot.png",
            "fix.patch",
            "plan.docx",
        ] {
            assert!(may_be_kept(name, Filled::Output, &[]), "{name}");
        }
        for name in [
            ".env.example",
            "main.js",
            "notes-3f2a.js",
            "main.js.LICENSE.txt",
            "robots.txt",
            "CMakeCache.txt",
            "app",
            "libapp.rlib",
            "lcov.info",
            "index.html",
            "logo.png",
            "CACHEDIR.TAG",
        ] {
            assert!(!may_be_kept(name, Filled::Output, &[]), "{name}");
        }
        assert!(!may_be_kept("cache.db", Filled::Cache, &[]));
        assert!(!may_be_kept("README.md", Filled::Cache, &[]));
        assert!(may_be_kept("notes.md", Filled::Cache, &[]));
        let reports = ["reports".to_owned()];
        assert!(!may_be_kept("lint.txt", Filled::Output, &reports));
        assert!(may_be_kept("lint.txt", Filled::Output, &[]));
        assert!(is_hashed("openssl-sys-0123456789abcdef") && is_hashed("0123456789abcdef"));
        assert!(!is_hashed("sdk-1234"));
    }
}
