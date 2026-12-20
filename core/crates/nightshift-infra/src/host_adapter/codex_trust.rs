//! Whether Codex still trusts the hooks of a plugin copy. Codex keeps, for each hook a person
//! trusted, the fingerprint of the whole plugin folder it trusted, and runs the hook only while the
//! folder still has that fingerprint: every update of the plugin asks for the hooks to be trusted
//! again. The fingerprint is Codex's own (`codex-rs/hooks/src/engine/plugin_fingerprint.rs`).

use std::fmt::Write as _;
use std::fs;
use std::io::{self, Read as _};
use std::path::Path;

use sha2::{Digest as _, Sha256};

/// Where Codex's fingerprint starts, naming its own format.
const FORMAT: &[u8] = b"codex-plugin-bundle-v1";

/// Generated files Codex leaves out of the fingerprint.
fn generated(name: &str) -> bool {
    matches!(name, "__pycache__" | ".venv")
        || Path::new(name)
            .extension()
            .is_some_and(|e| e == "pyc" || e == "egg-info")
}

fn length(bytes: usize) -> [u8; 8] {
    u64::try_from(bytes).unwrap_or(u64::MAX).to_le_bytes()
}

/// The fingerprint Codex gives the plugin folder `root`: every folder and file under it, in name
/// order, with each file's bytes.
///
/// # Errors
/// A folder or file under `root` cannot be read, or is neither.
pub(super) fn fingerprint(root: &Path) -> io::Result<String> {
    let mut hash = Sha256::new();
    hash.update(FORMAT);
    let mut pending = vec![root.to_path_buf()];
    while let Some(path) = pending.pop() {
        let relative = path.strip_prefix(root).map_err(io::Error::other)?;
        if relative
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(generated)
        {
            continue;
        }
        let name = relative.as_os_str().as_encoded_bytes();
        hash.update(length(name.len()));
        hash.update(name);
        let meta = fs::symlink_metadata(&path)?;
        if meta.is_dir() {
            hash.update(b"directory");
            let mut entries = fs::read_dir(&path)?.collect::<io::Result<Vec<_>>>()?;
            entries.sort_by_key(fs::DirEntry::file_name);
            pending.extend(entries.iter().rev().map(fs::DirEntry::path));
        } else if meta.is_file() {
            let mut bytes = Vec::new();
            fs::File::open(&path)?.read_to_end(&mut bytes)?;
            hash.update(b"file");
            hash.update(length(bytes.len()));
            hash.update(&bytes);
        } else {
            return Err(io::Error::other(format!(
                "{} is neither a folder nor a file",
                path.display()
            )));
        }
    }
    let hex = hash
        .finalize()
        .iter()
        .fold(String::with_capacity(64), |mut out, byte| {
            nightshift_domain::put!(out, "{byte:02x}");
            out
        });
    Ok(format!("sha256:{hex}"))
}

/// The folder fingerprints the `config.toml` text holds for the hooks of `plugin`, such as
/// `nightshift@nightshift`, one for each hook trusted with one.
pub(super) fn trusted(config: &str, plugin: &str) -> Vec<String> {
    let opening = format!("[hooks.state.\"{plugin}:");
    let mut inside = false;
    let mut found = Vec::new();
    for line in config.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line.starts_with(&opening);
            continue;
        }
        if !inside {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            if key.trim() == "trusted_content_hash" {
                found.push(value.trim().trim_matches('"').to_owned());
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::{fingerprint, trusted};
    use std::fs;

    #[test]
    fn the_fingerprint_is_the_one_codex_gives_a_folder_and_leaves_bytecode_out() {
        let scratch = crate::scratch::Scratch::new(&std::env::temp_dir()).expect("a folder");
        let root = scratch.path();
        fs::create_dir_all(root.join("hooks/codex")).expect("folders");
        fs::create_dir_all(root.join("__pycache__")).expect("folders");
        fs::write(root.join("hooks/codex/hooks.json"), "{\"hooks\":{}}\n").expect("a file");
        fs::write(root.join("plugin.toml"), "name = \"x\"\n").expect("a file");
        fs::write(root.join("__pycache__/a.pyc"), "ignored").expect("a file");
        // Codex's own algorithm gives this folder this fingerprint, hashing each relative name in
        // the platform's own form, so `hooks\codex` on Windows.
        let codex = if cfg!(windows) {
            "sha256:370d780765a78f91e3b949d4fad3669866914b5aaf5461ba214a4e1ccc469598"
        } else {
            "sha256:2477ac1ed1c32a917c4b0b315c8dcd3ef7f8a3aba81561d20f5bc4d705403d74"
        };
        assert_eq!(fingerprint(root).expect("it reads"), codex);
        fs::write(root.join("plugin.toml"), "name = \"y\"\n").expect("a change");
        assert_ne!(fingerprint(root).expect("it reads"), codex);
    }

    #[test]
    fn the_trusted_fingerprints_are_read_for_one_plugin_alone() {
        let config = "[hooks.state]\n\n[hooks.state.\"nightshift@nightshift:hooks/codex/hooks.json:stop:0:0\"]\ntrusted_hash = \"sha256:a\"\ntrusted_content_hash = \"sha256:one\"\n\n[hooks.state.\"nightshift@other:hooks/codex/hooks.json:stop:0:0\"]\ntrusted_content_hash = \"sha256:two\"\n\n[profile]\ntrusted_content_hash = \"sha256:three\"\n";
        assert_eq!(trusted(config, "nightshift@nightshift"), ["sha256:one"]);
        assert_eq!(trusted(config, "nightshift@none"), Vec::<String>::new());
    }
}
