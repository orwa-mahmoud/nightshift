# Install

Nightshift installs as a native plugin from this repository's marketplace, with no separate app,
service, or API key. Install it once, then run [your first shift](../README.md#your-first-shift).

## Claude Code

Run inside Claude Code:

```text
/plugin marketplace add orwa-mahmoud/nightshift
/plugin install nightshift@nightshift
```

## Codex

```text
codex plugin marketplace add orwa-mahmoud/nightshift
codex plugin add nightshift@nightshift
```

Add the marketplace once per Codex installation. Then review and trust the plugin's hooks,
with `/hooks` in the CLI or, in the Codex app, the **Review hooks** button (the hook icon in the
message box) or **Settings → Hooks**. Codex holds a plugin's hooks again whenever an update
changes their definition, so review and trust them once more after such an update; until then
the guards, the clock-out gate and the pulse do not run.

Open the project you want Nightshift to change, or connect Codex to its GitHub repository.

## Cursor

Open **Customize → Add → From GitHub Repository**, paste
`https://github.com/orwa-mahmoud/nightshift`, choose a scope, and select **Import**. Then select
Nightshift from the imported marketplace to install it. The
[Cursor Directory listing](https://cursor.directory/plugins/nightshift) links here for discovery.

## Antigravity

Antigravity loads a plugin folder from `~/.gemini/config/plugins/` for every workspace, or from
`.agents/plugins/` for one workspace. Copy `plugins/nightshift` from this repository there:

```bash
git clone https://github.com/orwa-mahmoud/nightshift.git
cp -R nightshift/plugins/nightshift ~/.gemini/config/plugins/nightshift
```

`agy plugin validate ~/.gemini/config/plugins/nightshift` checks the copy. The plugin's hooks run the
hardhat, the pulse, the clock-out gate and the plan-room exit, and the watchman resumes a shift with
`agy --conversation <id> -p`. A headless revival answers no permission prompt, so allow the commands
a shift needs in Antigravity's own settings. Native Windows has no Antigravity support.

## The skills-only edition for ChatGPT

The [OpenAI Plugin Directory](https://chatgpt.com/plugins/plugins_6a7c58f65d708191b3a705a8625baffe)
lists a skills-only edition. It works the punch list, receipts, and parked decisions with the
session's own tools, but the directory does not accept
[lifecycle hooks](https://developers.openai.com/plugins/build/plugins#bundled-mcp-servers-and-lifecycle-hooks),
so it has no clock-out gate, recovery, or usage accounting. Use it while you watch the session, and
the full plugin for a shift you leave alone. Its Setup offers the full plugin; once that is
installed, turn the directory copy off so only one Nightshift is enabled.

A ChatGPT chat with no project behind it cannot keep project changes, so Setup sends you to Codex
before it writes anything.

## skills.sh

```text
npx skills add https://github.com/orwa-mahmoud/nightshift --skill install-nightshift
```

This adds one small skill that installs the full plugin into Claude Code, Codex, or Cursor.

## Requirements

- **A supported host:** Claude Code, Codex, Cursor, or Antigravity.
- **macOS or Linux:** a POSIX `sh` for the launcher, `curl` or `wget` to download the core, and
  `sha256sum`, `shasum` or `openssl` to verify it. No `jq`, Python or Node.js.
- **Native Windows:** PowerShell 5.1 or later for the launcher. No Git Bash, WSL, Node.js, Python,
  or `jq`.
- **Git:** for a shift that works a repository. A plain folder needs none.
- **Network access once per release**, to download the core. Shifts and hooks need none.

## The core

The plugin runs one native program, the Nightshift core, and installs no package. The first
Nightshift command after an install or an update downloads the core that plugin version runs from
the core's GitHub release, checks it against the SHA-256 the plugin pins, and keeps it in a per-user folder:
`~/.local/share/nightshift/core/<version>/<platform>/` (`$XDG_DATA_HOME` when set), or
`%LOCALAPPDATA%\nightshift\core\<version>\<platform>\` on Windows. Earlier versions stay, so a shift
that is running through an update keeps its core. Hooks never download: until the core is
installed, they say so and name the command that installs it.

To install it yourself, or with no network on the computer that runs the agent, download the asset
for your platform from the core's release (for example `ns-linux-x64`) and run the plugin's installer:

```bash
"<plugin folder>/runtime/ns" install-core --from <the downloaded file, or the folder that holds it>
```

Native Windows: `& "<plugin folder>\runtime\windows\ns.ps1" install-core --from <file or folder>`.
`ns install-core --check` says whether the core is installed. `NIGHTSHIFT_CORE_MIRROR` points the
download at a mirror of the release assets.

## Versions

Each plugin release carries one version number, shared by the Claude Code, Codex, Cursor, and
Antigravity manifests. The core has its own version: the plugin names the core it runs, and
`ns version` prints it. Release Please cuts releases from conventional commit subjects and writes
the plugin's [changelog](../CHANGELOG.md) and the core's. Only the latest release is supported.

## Platforms

Every platform runs the same core: a POSIX `sh` launcher starts it on macOS and Linux, and a
PowerShell launcher on native Windows, with no Git Bash or WSL needed. Under WSL, keep the host, the plugin, the repository, and the watchman in one
Linux distribution. [Native Windows](windows.md#native-windows) and
[Remote environments](remote-environments.md#remote-ssh-and-devcontainers) cover the details.

[Your first shift](../README.md#your-first-shift) · [Setup](setup.md#setup) ·
[Troubleshooting](troubleshooting.md#troubleshooting) · [Documentation index](README.md#documentation)
