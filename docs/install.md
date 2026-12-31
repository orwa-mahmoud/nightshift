# Install

Run this command and Nightshift opens in your browser. It needs Node 22.22 or later, and no
account, service or API key of its own:

```bash
npx nightshift-agents@latest
```

Then, in the app:

1. **Add Nightshift to each agent, once.** The **Agents** page lists the agents on your computer and says which
   have Nightshift. **Install Nightshift** runs the agent's own plugin commands in Claude Code, Codex and
   Antigravity. For Cursor, the page shows the steps to follow inside Cursor. Codex holds a plugin's hooks until
   you trust them, and the page shows where.
2. **Add your project's folder** and set it up there.
3. **Write a plan**, by hand or with an agent, and start [your first shift](../README.md#your-first-shift).

The sections below add the plugin to an agent by hand. The app shows an agent as ready either way.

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
changes any file of the plugin, so review and trust them once more after every update; until then
the guards, the clock-out gate and the pulse do not run, in a running shift as well. The watchman
tells you before it starts a session there without them.

Open the project you want Nightshift to change, or connect Codex to its GitHub repository.

## Cursor

Open **Customize → Add → From GitHub Repository**, paste
`https://github.com/orwa-mahmoud/nightshift`, choose a scope, and select **Import**. Then select
Nightshift from the imported marketplace to install it. The
[Cursor Directory listing](https://cursor.directory/plugins/nightshift) links here for discovery.

## Antigravity

```bash
agy plugin install https://github.com/orwa-mahmoud/nightshift/tree/main/plugins/nightshift
```

This puts the plugin in `~/.gemini/config/plugins/`, for every workspace; the same command updates it.
For one workspace only, copy `plugins/nightshift` from this repository into its `.agents/plugins/`.

`agy plugin validate ~/.gemini/config/plugins/nightshift` checks the copy. The plugin's hooks run the
hardhat, the pulse, the clock-out gate and the plan-room exit, and the watchman resumes a shift with
`agy --conversation <id> -p`. A headless revival answers no permission prompt, so allow the commands
a shift needs in Antigravity's own settings. Native Windows has no Antigravity support.

Seen on macOS with Antigravity's CLI 1.5.20 and Nightshift 0.72.0: a shift whose worker was killed in the middle
of an item went on in the same conversation and finished with its work kept, and a stopped shift stayed stopped.
A shift in a conversation of the Antigravity app has not been tried.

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

This adds one small skill that installs the full plugin into Claude Code, Codex, Cursor, or
Antigravity.

## In the terminal of any editor

Your editor need not be one of the agents above. Claude Code, Codex, Cursor's CLI and Antigravity's CLI run in
the terminal of any editor, with the same shifts, guards and receipts as in a terminal of its own. This is the
agent in a terminal, not a plugin of that editor: the editor's own AI chat knows nothing of Nightshift.

These are the steps with Claude Code. First run `npx nightshift-agents@latest` once and
[add Nightshift to Claude Code](#claude-code). Then open the editor's terminal and make a project. A shift
works on a branch of its own, so the repository needs a first commit:

```bash
mkdir lamp-notes && cd lamp-notes
git init
git commit --allow-empty -m "Start"
```

Set the project up, write a plan, and start it by its name:

```bash
claude -p "/nightshift:setup Use every default"
claude -p "/nightshift:plan Make a plan named Hello with one item: create hello.txt with the line hello, and commit it. Ask nothing, save the plan and leave the plan room"
claude -p "/nightshift:start Hello"
```

With `-p` nobody answers a permission prompt, so allow the commands the work needs in Claude Code's settings.
To answer prompts and questions yourself, run `claude` and type each `/nightshift:` line there.

The item's receipt is in `.nightshift/shifts/hello/receipts/`, and its commit is on the shift's own branch, which
the end of the run names. A second shift in the same project, started by its own name from another terminal,
has its own folder and branch, and neither touches the other.

Tried on macOS with Claude Code 2.1.358 and Nightshift 0.72.0, in the terminal of Visual Studio Code 1.149.0 and
in a plain shell.

## Requirements

- **A supported host:** Claude Code, Codex, Cursor, or Antigravity.
- **macOS or Linux:** a POSIX `sh` for the launcher, and `sha256sum`, `shasum` or `openssl` to
  verify the core. No `jq` or Python.
- **Native Windows:** PowerShell 5.1 or later for the launcher. No Git Bash, WSL, Python, or `jq`.
- **Node.js 22.22 or later**, for the one command that installs the core.
- **Git:** for a shift that works a repository. A plain folder needs none.
- **Network access once per release**, to install the core. Shifts and hooks need none.

## The core

The plugin runs one native program, the Nightshift core, and brings none of it along. The command that opens
the app installs it. Run it once, and again when an update names a newer core:

```bash
npx nightshift-agents@latest
```

It installs the core for your platform, checks it against the SHA-256 the plugin pins, keeps it in
a per-user folder, `~/.local/share/nightshift/core/<version>/<platform>/` (`$XDG_DATA_HOME` when
set) or `%LOCALAPPDATA%\nightshift\core\<version>\<platform>\` on Windows, and opens the app.
Earlier versions stay, so a shift that is running through an update keeps its core. Until the core
is installed, each new session says so once, Nightshift's commands say so, both with the command for the
plugin's own version, and every other hook ends quietly: the guards, the clock-out gate and the pulse are
off. Claude Code and Codex show the line themselves, Codex once you have trusted the plugin's hooks. In
Cursor and Antigravity the agent is asked to pass it on.

To keep the app in a folder of your own, run `npm install nightshift-agents` there, then start it
with `npx nightshift-agents`. `npm start` starts it too, from the package's own folder,
`node_modules/nightshift-agents`.

With no Node.js, or no network on the computer that runs the agent, download the asset for your
platform from the core's release (for example `ns-linux-x64`) and run the plugin's installer:

```bash
"<plugin folder>/runtime/ns" install-core --from <the downloaded file, or the folder that holds it>
```

Native Windows: `& "<plugin folder>\runtime\windows\ns.ps1" install-core --from <file or folder>`.
`ns install-core --check` says whether the core is installed.

## Updating

When an update moves a project's files to a new layout, Start names the one command that carries the project
over: [Migrate an existing project](migrate.md#migrate-an-existing-project).

Update the plugin, then the core. Each plugin version names the core it runs and the screens that
fit it: when the core it names is missing, each new session and Nightshift's commands say so, with the
command that installs it, `npx nightshift-agents@<the plugin's version>`, and `ns ui` fetches the named screens as it starts.

An agent may update the plugin by itself while a shift runs. The shift's watchman then downloads the core
the new copy names, has that copy's installer check it against its SHA-256, and goes on from the new copy.
While that fails, without a network for example, it tries again at every look and tells you once why.

- **The plugin** is updated in each agent. In Claude Code, `/plugin` → **Marketplaces** → the
  Nightshift marketplace turns auto-update on; it is off until you do. The app and Doctor name every
  agent whose copy is older than the newest one, and the app updates it through the agent's own
  command where it has one, with the core the new version names. Cursor has none, so the app shows its
  steps: refresh the marketplace with
  `agent plugin marketplace update https://github.com/orwa-mahmoud/nightshift`, then restart Cursor.
- **Old versions** go by themselves. When the app starts it clears the cores and the screens nothing uses
  any more. The two newest stay, and so does each one a plugin copy names, a running program uses or you
  pinned.
- **The app's screens** are also released on their own. The app offers newer ones that fit its core
  with an **Update** button at the top of the window; they show once the page reloads, with no
  restart. An app installed with npm is updated with npm: stop it, update, and start it again. One that
  ran through the update goes on with installed screens that fit it, or its page asks you to start it
  again. [The app](app.md#the-app) says how to open it.

Twice a day the running app asks npm which versions are published. **Settings → Updates** looks at
once, and has the switch that stops it. It sends nothing about you or your projects.

## The app's screens

The app's screens are released on their own, under tags named `app-v<version>`, each version built
for one contract with the core. A native install carries the screens of its release beside the
core. `ns install-ui` adds a later release of the screens alone, with no Node.js or package
manager:

```bash
"<plugin folder>/runtime/ns" install-ui                      # the newest published screens
"<plugin folder>/runtime/ns" install-ui --version <version>  # one release
"<plugin folder>/runtime/ns" install-ui --from <path>        # no network, and no core: see below
"<plugin folder>/runtime/ns" install-ui --list               # what is installed, and what is served
```

Native Windows: `& "<plugin folder>\runtime\windows\ns.ps1" install-ui`, with the same options.
macOS and Linux need `tar`; Windows needs nothing beyond PowerShell.

The core downloads `nightshift-ui-<version>.tar.gz` and its `.sha256` from the release, and the
plugin's installer checks the SHA-256 before unpacking, refuses an archive with an entry outside its `nightshift-ui/` folder,
a link, or a manifest that is missing, unreadable or names another version, and only then
moves the screens into the per-user store: `~/.local/share/nightshift/ui/<version>/`
(`$XDG_DATA_HOME` when set), or `%LOCALAPPDATA%\nightshift\ui\<version>\` on Windows. A download
or a check that fails leaves the store as it was. `ns ui` does the same as it starts when no
installed screens fit its core, or when the plugin names newer ones, checked against the SHA-256 the
plugin pins (`--named` does that by hand). With no version named, `ns install-ui` installs the
newest release published for the core's contract. The plugin's own scripts and hooks never
download.

`--from` takes the release's archive (its `.sha256` beside it is checked when present, and the
installer says so when it is absent), a folder that holds archives, or a folder of built screens
such as `app/dist/ui`.

**Which screens the app serves.** At start, `ns ui` serves the newest version, in the store or
beside the core, whose contract is the core's own, and prints which one and where from. Screens
built for another core are skipped, so a release newer than the core falls back to the newest one
that fits, and to the screens beside the core after that; the start names each skipped version and
what to do about it. Every installed version stays until you remove it.

**Going back.** `ns install-ui --pin <version>` serves that installed version from the app's next
start until `ns install-ui --unpin`; `ns ui --screens <version>` does so for one start. A pinned or
named version is served even when it was built for another core, with a warning.
`ns install-ui --remove <version>` deletes one version; a pinned version is unpinned first. Nothing
is removed automatically. The installer cannot tell whether an app is running, so restart an app
that was serving the removed version.

`NIGHTSHIFT_UPDATES_INDEX` replaces the address the app asks for published versions, with
`{package}` in place of the package name. `NIGHTSHIFT_UI_MIRROR` points the download at a mirror of the release assets, with `{version}` in
place of the version (for example `https://mirror.example/app-v{version}`), and `NIGHTSHIFT_CORE_MIRROR` does the same
for the core the watchman downloads. All three accept `file://`
addresses. `NIGHTSHIFT_APP_UI_ROOT` names a folder of screens to serve over every
installed version; the npm package sets it to its own screens. `NIGHTSHIFT_APP_START_COMMAND` is the command
an open page shows for starting the app again once it has stopped; the npm package sets it to its own, and
without it the page shows `ns ui` as the app was started.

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
