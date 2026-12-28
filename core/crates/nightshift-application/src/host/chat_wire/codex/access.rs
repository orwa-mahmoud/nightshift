//! What the person lets Codex do without asking, as Codex's own settings say for one folder.

use nightshift_domain::chat::{AskReason, AskSetting};
use serde_json::{json, Value};

use super::{APPROVAL_POLICY, FULL_SANDBOX, UNATTENDED_APPROVAL};

const APPROVAL: &str = "approval_policy";
const SANDBOX_MODE: &str = "sandbox_mode";
/// A named set of permissions; Codex goes by it before the sandbox mode.
const PERMISSIONS: &str = "default_permissions";
const FULL_PERMISSIONS: &str = ":danger-full-access";

/// The request for the settings Codex goes by in the folder `cwd`, read from its files each time.
#[must_use]
pub fn read(id: u64, cwd: &str) -> Value {
    json!({ "id": id, "method": "config/read", "params": { "cwd": cwd, "includeLayers": false } })
}

/// Codex's settings for one folder. Settings that could not be read are lower than full access.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Access(Value);

impl Access {
    /// The settings in the result of a `config/read`; `None` for any other result.
    #[must_use]
    pub fn of(result: &Value) -> Option<Self> {
        result
            .get("config")
            .is_some_and(Value::is_object)
            .then(|| Self(result.clone()))
    }

    fn setting(&self, name: &str) -> Option<String> {
        match self.0.get("config")?.get(name)? {
            Value::Null => None,
            Value::String(s) => Some(s.clone()),
            other => Some(other.to_string()),
        }
    }

    /// The settings that keep Codex below full access, each with the value that is full access.
    fn short_of_full(&self) -> Vec<AskSetting> {
        let permissions = self.setting(PERMISSIONS);
        let (room, value, full) = if permissions.is_some() {
            (PERMISSIONS, permissions, FULL_PERMISSIONS)
        } else {
            (SANDBOX_MODE, self.setting(SANDBOX_MODE), FULL_SANDBOX)
        };
        [
            (APPROVAL, self.setting(APPROVAL), UNATTENDED_APPROVAL),
            (room, value, full),
        ]
        .into_iter()
        .filter(|(_, value, full)| value.as_deref() != Some(*full))
        .map(|(name, value, full)| AskSetting {
            name: name.to_owned(),
            value,
            full: full.to_owned(),
        })
        .collect()
    }

    /// Whether the person gave Codex full access: it asks about nothing, and nothing is closed to it.
    #[must_use]
    pub fn is_full(&self) -> bool {
        self.short_of_full().is_empty()
    }

    /// Why Codex asks: the settings below full access and the file that holds them, `config` when
    /// they are written nowhere yet.
    #[must_use]
    pub fn reason(&self, config: Option<&str>) -> AskReason {
        let settings = self.short_of_full();
        let origin = settings
            .iter()
            .find_map(|s| self.0.get("origins")?.get(&s.name)?.get("name"));
        let file = match origin {
            Some(origin) => {
                let text = |key: &str| origin.get(key).and_then(Value::as_str);
                text("file").map(str::to_owned).or_else(|| {
                    text("dotCodexFolder").map(|folder| {
                        std::path::Path::new(folder)
                            .join(super::CONFIG_FILE)
                            .display()
                            .to_string()
                    })
                })
            }
            None => config.map(str::to_owned),
        };
        AskReason { settings, file }
    }

    /// Have a turn, and those after it, work at this access: at full access nothing is asked, and
    /// below it every command is.
    pub(super) fn apply(&self, turn: &mut Value) {
        if self.is_full() {
            turn["approvalPolicy"] = json!(UNATTENDED_APPROVAL);
            turn["sandboxPolicy"] = json!({ "type": "dangerFullAccess" });
            return;
        }
        let room = |key: &str| {
            self.0
                .pointer(&format!("/config/sandbox_workspace_write/{key}"))
        };
        let allowed = |key: &str| room(key).and_then(Value::as_bool).unwrap_or(false);
        turn["approvalPolicy"] = json!(APPROVAL_POLICY);
        turn["sandboxPolicy"] = json!({
            "type": "workspaceWrite",
            "writableRoots": room("writable_roots").filter(|v| v.is_array()).cloned().unwrap_or_else(|| json!([])),
            "networkAccess": allowed("network_access"),
            "excludeTmpdirEnvVar": allowed("exclude_tmpdir_env_var"),
            "excludeSlashTmp": allowed("exclude_slash_tmp"),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(config: &Value, origins: &Value) -> Access {
        Access::of(&json!({ "config": config, "origins": origins })).expect("settings")
    }

    #[test]
    fn only_codexs_own_full_access_asks_nothing() {
        let full = |config: Value| set(&config, &json!({})).is_full();
        assert!(full(
            json!({ "approval_policy": "never", "sandbox_mode": "danger-full-access" })
        ));
        assert!(full(
            json!({ "approval_policy": "never", "default_permissions": ":danger-full-access" })
        ));
        // Codex goes by the named permissions before the sandbox mode.
        assert!(!full(
            json!({ "approval_policy": "never", "sandbox_mode": "danger-full-access", "default_permissions": ":workspace" })
        ));
        assert!(!full(
            json!({ "approval_policy": "never", "sandbox_mode": "workspace-write" })
        ));
        assert!(!full(
            json!({ "approval_policy": "on-request", "sandbox_mode": "danger-full-access" })
        ));
        assert!(!full(json!({ "approval_policy": null })));
        assert!(!Access::default().is_full());
    }

    #[test]
    fn a_request_names_the_setting_behind_it_and_the_file_that_holds_it() {
        let access = set(
            &json!({ "approval_policy": "never", "sandbox_mode": "workspace-write" }),
            &json!({ "sandbox_mode": { "name": { "type": "user", "file": "/home/me/.codex/config.toml" } } }),
        );
        assert_eq!(
            access.reason(Some("/other")),
            AskReason {
                settings: vec![AskSetting {
                    name: "sandbox_mode".into(),
                    value: Some("workspace-write".into()),
                    full: "danger-full-access".into(),
                }],
                file: Some("/home/me/.codex/config.toml".into()),
            }
        );
        let unset = set(&json!({}), &json!({})).reason(Some("/home/me/.codex/config.toml"));
        assert_eq!(unset.settings.len(), 2);
        assert_eq!(unset.file.as_deref(), Some("/home/me/.codex/config.toml"));
        // One an administrator holds is in no file of the person's.
        let held = set(
            &json!({ "approval_policy": "on-request", "sandbox_mode": "danger-full-access" }),
            &json!({ "approval_policy": { "name": { "type": "mdm", "domain": "d", "key": "k" } } }),
        );
        assert_eq!(held.reason(Some("/home/me/.codex/config.toml")).file, None);
    }

    #[test]
    fn a_turn_below_full_access_keeps_the_rooms_the_person_opened() {
        let mut turn = json!({});
        set(
            &json!({ "approval_policy": "on-request", "sandbox_workspace_write": { "writable_roots": ["/cache"], "network_access": true } }),
            &json!({}),
        )
        .apply(&mut turn);
        assert_eq!(turn["approvalPolicy"], "untrusted");
        assert_eq!(turn["sandboxPolicy"]["writableRoots"], json!(["/cache"]));
        assert_eq!(turn["sandboxPolicy"]["networkAccess"], true);
    }
}
