//! Which ignored files a tool makes again, and which a person or an agent may have written or kept
//! inside a folder that a tool fills. A folder's name says only what the folder may be for. Where it
//! stands and what its tool leaves in it say whose it is: a `build` beside a build file or at the
//! project's top is a tool's, one among the sources is somebody's. Whatever lies in a tool's folder
//! is then judged by its own name and by where it is.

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

/// The files a tool is run by: what it builds goes beside them.
const BUILD_FILES: [&str; 40] = [
    "angular.json",
    "build.bazel",
    "build.gradle",
    "build.gradle.kts",
    "build.sbt",
    "build.xml",
    "cargo.toml",
    "cmakelists.txt",
    "composer.json",
    "conf.py",
    "deno.json",
    "deno.jsonc",
    "foundry.toml",
    "gemfile",
    "gnumakefile",
    "go.mod",
    "gruntfile.js",
    "gulpfile.js",
    "justfile",
    "makefile",
    "meson.build",
    "mix.exs",
    "mkdocs.yml",
    "package.json",
    "package.swift",
    "platformio.ini",
    "podfile",
    "pom.xml",
    "project.json",
    "pubspec.yaml",
    "pyproject.toml",
    "rakefile",
    "requirements.txt",
    "settings.gradle",
    "settings.gradle.kts",
    "setup.cfg",
    "setup.py",
    "tox.ini",
    "tsconfig.json",
    "workspace.bazel",
];
const BUILD_FILE_ENDINGS: [&str; 12] = [
    ".cabal",
    ".config.cjs",
    ".config.js",
    ".config.mjs",
    ".config.ts",
    ".csproj",
    ".fsproj",
    ".gemspec",
    ".podspec",
    ".sln",
    ".vcxproj",
    ".xcodeproj",
];

/// What a tool leaves at the top of a folder it fills, and nobody writes.
const MARKS: [&str; 21] = [
    "cachedir.tag",
    ".rustc_info.json",
    "cmakecache.txt",
    "cmakefiles",
    "build.ninja",
    ".ninja_log",
    ".last_build_id",
    ".buildinfo",
    "intermediates",
    "lcov.info",
    "lcov-report",
    "coverage-final.json",
    "coverage-summary.json",
    "clover.xml",
    "cobertura-coverage.xml",
    ".package-lock.json",
    ".modules.yaml",
    ".yarn-integrity",
    ".yarn-state.yml",
    ".bin",
    "pyvenv.cfg",
];

/// Whether a folder with the name of build output is a tool's by its place: at the project's `top`,
/// or with a build file among the names `beside` it.
#[must_use]
pub fn stands_as_a_tools(top: bool, mut beside: impl Iterator<Item = String>) -> bool {
    top || beside.any(|name| {
        let name = name.to_ascii_lowercase();
        BUILD_FILES.contains(&&*name) || BUILD_FILE_ENDINGS.iter().any(|end| name.ends_with(end))
    })
}

/// Whether one of the names `inside` a folder is a mark of the tool that fills it.
#[must_use]
pub fn is_marked(mut inside: impl Iterator<Item = String>) -> bool {
    inside.any(|name| MARKS.contains(&&*name.to_ascii_lowercase()))
}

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
/// What people write: documents, tables, drawings, settings, patches and scripts.
const DOCUMENT_ENDINGS: [&str; 44] = [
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
];
/// Sources, which a build reads and seldom writes.
const SOURCE_ENDINGS: [&str; 46] = [
    "asm", "astro", "c", "cc", "clj", "coffee", "cpp", "cs", "cts", "cxx", "dart", "erl", "ex",
    "exs", "fs", "go", "graphql", "groovy", "h", "hpp", "hs", "java", "jl", "jsx", "kt", "less",
    "lua", "m", "ml", "mm", "mts", "php", "pl", "proto", "py", "r", "rb", "rs", "sass", "scala",
    "scss", "swift", "ts", "tsx", "vue", "zig",
];
/// The sources compilers do write: declarations beside what they compile.
const DECLARATIONS: [&str; 3] = [".d.ts", ".d.mts", ".d.cts"];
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
/// Those of them that say it is a secret.
const SECRET_WORDS: [&str; 8] = [
    "secret",
    "secrets",
    "credential",
    "credentials",
    "password",
    "passwords",
    "token",
    "tokens",
];
/// What a bundler or compiler writes, whose names come from the sources.
const PRODUCT_ENDINGS: [&str; 13] = [
    "js", "mjs", "cjs", "css", "map", "html", "d", "o", "rlib", "rmeta", "class", "woff2", "wasm",
];
/// Text files that tools write into what they fill.
const TOOL_TEXTS: [&str; 20] = [
    "llms.txt",
    "llms-full.txt",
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

/// The words of a file's or a folder's name.
fn words(name: &str) -> impl Iterator<Item = &str> {
    name.split(|c: char| !c.is_ascii_alphanumeric())
}

/// Whether the file or folder `path` may hold a key, a password or another secret, as far as its
/// name tells, so nobody is told to commit it.
#[must_use]
pub fn is_secret(path: &str) -> bool {
    path.to_ascii_lowercase().split('/').any(|name| {
        is_environment(name)
            || SECRETS.contains(&name)
            || name
                .rsplit_once('.')
                .is_some_and(|(_, ending)| SECRET_ENDINGS.contains(&ending))
            || words(name).any(|word| SECRET_WORDS.contains(&word))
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
    if SOURCE_ENDINGS.contains(&ending) {
        // Packages and generators bring sources of their own.
        let made = DECLARATIONS.iter().any(|end| name.ends_with(end))
            || up.iter().any(|f| is_tools_own(f));
        return !cache && !made;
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
        && words(stem).any(|word| KEPT_WORDS.contains(&word))
}

/// Words that say a file, or all of a folder, is what a check found.
const RESULT_WORDS: [&str; 4] = ["report", "reports", "result", "results"];
const PAGE: &str = "html";

/// Whether the file `name` in a build's output reads as a report or a result somebody may still
/// want, where `up` names the folders between the output and the file. A bundle or an object file
/// with such a name is not one, and neither is a page deep in the documentation a tool wrote.
#[must_use]
pub fn is_a_result(name: &str, up: &[String]) -> bool {
    let says_so = |text: &str| words(text).any(|word| RESULT_WORDS.contains(&word));
    let name = name.to_ascii_lowercase();
    let ending = name.rsplit_once('.').map_or("", |(_, ending)| ending);
    let made = if ending == PAGE {
        up.len() > 1
    } else {
        PRODUCT_ENDINGS.contains(&ending)
    };
    up.iter().any(|folder| says_so(folder)) || !made && says_so(&name)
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
            "plan.ts",
            "Report.tsx",
            "theme.scss",
            "main.c",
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
            "index.d.ts",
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

    #[test]
    fn a_folder_is_a_tools_by_its_place_or_by_the_tools_mark() {
        let names = |all: &[&str]| all.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
        for beside in [
            &["package.json"][..],
            &["Makefile", "build"],
            &["App.csproj"],
        ] {
            assert!(stands_as_a_tools(false, names(beside).into_iter()));
        }
        // The folder itself is among the names beside it.
        let sources = names(&["build", "index.ts", "coverage"]);
        assert!(!stands_as_a_tools(false, sources.clone().into_iter()));
        assert!(stands_as_a_tools(true, sources.into_iter()));
        assert!(is_marked(names(&["debug", "CACHEDIR.TAG"]).into_iter()));
        assert!(!is_marked(names(&["plan.ts", "debug"]).into_iter()));
    }

    #[test]
    fn nobody_is_told_to_commit_a_secret() {
        for file in [
            ".env",
            "web/.env.local",
            "server.key",
            "certs/dev.pem",
            "api-token.txt",
            "secrets/",
            ".npmrc",
        ] {
            assert!(is_secret(file), "{file}");
        }
        for file in ["data.json", "src/build/", ".env.example", "notes.md"] {
            assert!(!is_secret(file), "{file}");
        }
    }
}
