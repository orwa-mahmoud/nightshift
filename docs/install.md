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
a shift needs in Antigravity's own settings. Its hooks run through the bundled Bash runtime; native
Windows has no Antigravity support.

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
- **macOS or Linux:** Bash 3.2 or later and the standard POSIX tools. `jq` or `python3` reads JSON
  when present. With neither, the owner's rules are still enforced and the agent writes the
  morning receipt instead of the runtime rendering it.
- **Native Windows:** PowerShell 5.1 or later. No Git Bash, WSL, Node.js, Python, or `jq`.
- **Git:** for a shift that works a repository. A plain folder needs none.
- **No network access** for Nightshift itself. The coding agent uses the network as it always does.

The plugin ships no binary and installs no package.

## Versions

Each release carries one version number, shared by the Claude Code, Codex, Cursor, and Antigravity
manifests.
Release Please cuts releases from conventional commit subjects and writes the
[changelog](../CHANGELOG.md). Only the latest release is supported.

## Platforms

macOS and Linux use the bundled Bash runtime. Native Windows uses bundled PowerShell, with no Git
Bash or WSL needed. Under WSL, keep the host, the plugin, the repository, and the watchman in one
Linux distribution. [Native Windows](windows.md#native-windows) and
[Remote environments](remote-environments.md#remote-ssh-and-devcontainers) cover the details.

[Your first shift](../README.md#your-first-shift) · [Setup](setup.md#setup) ·
[Troubleshooting](troubleshooting.md#troubleshooting) · [Documentation index](README.md#documentation)
