# The Nightshift app

A local app for Nightshift's records: projects, shifts, plans and decisions from every agent, in one
place. Its server is the Nightshift core (`ns ui`); this folder holds the screens (`ui/`), the
contracts the screens and the core share (`contracts/`) and the packaging and release tools
(`tools/`). The npm launcher is `launcher/` at the repository root.

## Run it from a checkout

```bash
npm ci --prefix app
npm run build --prefix app
npm start --prefix app
```

`npm start` builds the core and starts `ns ui`, which prints a link that signs one browser in, once. One app
serves every project of a person; `ns ui --isolated` starts a separate one, for tests.

## What a release ships

`node app/tools/package.ts --out <folder> --core <asset>=<binary> [--core …] --pin` builds every
artifact from core binaries, the built screens and the plugin folder. The three components are
versioned on their own:

| Artifact | Holds | Version | Installs with |
| --- | --- | --- | --- |
| `assets/ns-<asset>` | The core for one platform. | Core | The plugin's `ns install-core`, which checks its pinned SHA-256. |
| `npm/nightshift-core-<platform>-<version>.tgz` | The same core for one OS, CPU and Linux C library. | Core | npm, as the one optional dependency whose `os`, `cpu` and `libc` match. |
| `native/nightshift-<version>-<asset>.tar.gz` | The plugin folder with `bin/ns` and `ui/dist` beside it. | Plugin | Unpacking it. `nightshift/runtime/ns ui` starts the app; nothing else is needed. |
| `npm/nightshift-agents-<version>.tgz` | The launcher (`launcher/`) and the plugin folder. | Plugin | `npm install nightshift-agents`, then `npx nightshift-agents`. |
| `ui/nightshift-ui-<version>.tar.gz` | The compiled screens and their `manifest.json`, with a `.sha256` beside it. | App | A native install, on its own. |
| `npm/nightshift-ui-<version>.tgz` | The same screens. | App | npm, as the dependency `nightshift-agents` names by a version range. |

The plugin pins the core it runs in `plugins/nightshift/runtime/core-release.tsv`, and a plugin
package carries exactly those cores; `--pin` pins the given cores instead, for a build no release
published. `nightshift-agents` depends on the exact pinned core version and on the screens' minor
line (`~0.3.0`): the newest ones published for the contract that core speaks when it is packaged,
and any later patch. A release of the screens alone reaches a new install or `npm update` without a
new plugin, and an update of the plugin replaces screens of another line.
`node app/tools/release.ts <core|plugin|app> --remote <github|folder:path> [--publish]` publishes
one released component, or prints what it would publish; [Releasing](../CONTRIBUTING.md#releasing)
describes the order.

The npm package downloads and compiles nothing at install: no package has an install script. On
its first start the launcher copies the platform package's core into the per-user store
(`$XDG_DATA_HOME/nightshift/core/<version>/<platform>/ns`), the store the plugin's hooks and
watchman read, so the app and a plugin of the same version run one core.

## Screens released on their own

Every version of one minor line is built for the same contract, and a changed contract starts the
next line: after `0.3.0`, screens for the same contract are `0.3.1` and screens for a new one are
`0.4.0`. `node app/tools/check-screens-line.ts` checks that on every release pull request, and
`release.ts app` refuses to publish against it.

The screens carry their own version, and `manifest.json` names it and the digest of the contract
they were built for. A change to the screens alone releases only them: the `nightshift-ui` package
on npm, and `nightshift-ui-<version>.tar.gz` with its `.sha256` on the GitHub release tagged
`app-v<version>`, for native installs.

- **npm** installs the new `nightshift-ui` package; the launcher hands its folder to the core in
  `NIGHTSHIFT_APP_UI_ROOT`.
- **The app itself** offers newer screens that fit its core, and `ns ui` fetches the ones the plugin
  names (`plugins/nightshift/runtime/ui-release.tsv`) when none that fit are installed.
- **By hand**, `ns install-ui` has the core download a release, and the plugin's installer
  verifies the archive and keeps each version in the per-user store
  (`$XDG_DATA_HOME/nightshift/ui/<version>/`) beside the earlier ones. `ns install-ui --from`
  installs an archive already on disk, with no core and no Node.js.

`ns ui` serves the newest version, in the store or beside the core, whose contract is the core's
own; it skips screens built for another core, names them at start with what to do, and falls back
to the newest version that fits. `ns install-ui --pin <version>` or `ns ui --screens <version>`
goes back to an earlier one, and `ns install-ui --remove <version>` deletes one.
[Install](../docs/install.md#the-apps-screens) has the details.

When npm leaves the platform package out (`--omit=optional`, or a lockfile written on another
platform), the launcher starts on a core of the same version already in the store, and otherwise
names the missing package and the command that installs it.

## The app and the plugin

The app reads and steers the same `.nightshift/` records the plugin writes, by the same shift ids,
through the same `ns` verbs. A workspace a newer release wrote stays readable; writing verbs refuse
it and say to upgrade.

A shift that works unattended, and recovers from a crash or a usage limit, runs on the plugin's
hooks in the agent that works it. A background session started from the app loads the app's plugin
copy for that session on a host that can load one (`NS_HOST_SESSION_LOADER` in
`plugins/nightshift/hosts/`) and has no copy installed; a host with its own copy runs that copy,
and one with neither is asked to install the plugin. The app's start says when no agent has the
plugin installed.

## How an open page stays current

The core watches the records of every listed project and tells the open pages which of them changed.
A page reads its project again at the first change, then at most every two seconds. While a shift
only goes on with its work, such as writing its log or its usage, the pages read the shifts, plans,
usage and history again and leave the rest. A project's health is looked at again at most every 30
seconds, and a page with nothing new to show asks for nothing.

## Laying out a page

- **A card is never drawn inside another card.** A page's parts are cards (`Section`, `LineCard`, a
  table's cards), side by side or one below the other. What a card or a window lists is parted by a line
  (`ListRow` in `ui/src/shared/ui/listed.tsx`), and one part that stands apart has a line along its
  start (`Inset`). When the parts deserve cards of their own, the card around them goes. In a window, a
  titled part may have a thin border (`RecordPart`), one level deep.
- **Nothing that matters waits below a list.** A form, a warning, a choice that waits for the person, or a
  line about the whole page stands before a list that can grow, also on a narrow window.
- **A link opens what its place and its words say.** One in an item's menu opens that item's own file, one
  in the contract's window the contract.

## Agents, connections and models

The Agents page lists the person's connections, one entry each: an agent's subscription, or an API key
or connection of their own under a name they choose. A sign-in or key the app finds is added by itself
and stays until the person removes it, also when it stops working; one they removed comes back only
with the page's button. An agent has one subscription and any number of keys, and an agent that is not
connected is offered only in the window that adds one. An entry shows its agent's command line, its own
sign-in or key, the Nightshift copy in the agent and whether its hooks run. The app finds its own runtime apart from them: a
root `NIGHTSHIFT_PLUGIN_ROOT` names, else the copy its core was packaged with, else the newest
copy an agent installed. A missing runtime leaves every agent's command line, sign-in, models and
conversations as they are, and the page says what the runtime is needed for.

An agent (a host) reaches a provider through a connection, and a model is chosen within a
connection; the effort is a fourth, separate choice. Every agent has its own sign-in as a
connection, and its API key as another where it takes one. A person adds connections and models by
hand, names them, and states a model's window, capabilities and effort levels; what the agent
reports fills in the rest and never removes what was written. This is kept in `agents.json` in the
person's Nightshift folder (`$XDG_CONFIG_HOME/nightshift`, `~/.config/nightshift`, or
`%APPDATA%\nightshift`), which `ns hosts` reads too. A connection's key is kept in the system
keychain, by agent and connection, and reaches only that connection's own launches; it is never
written to a record. `NIGHTSHIFT_KEYCHAIN=memory` keeps keys only until the app closes, on a computer with
no keychain service.

## Quote, reply and rewind in a conversation

Select words in any message and **Quote the selection** adds them above the composer; several
quotes can wait there, each with its own remove button. **Reply** on a message adds a strip naming
what is answered. Both go out as the opening of the message, as Markdown quotes, so every agent
reads them as quotes and a transcript keeps them. A sent reply shows what it answers as a link
that scrolls to that message and marks it.

**Edit** on one of your own earlier messages carries the conversation on from that message with the
new words, as a new conversation that opens in place. The conversation you edited stays in the
list as it was. Only the conversation goes back: files, commits and everything an agent already
did stay as they are, and no tool call runs again. Codex forks its own conversation through the
turn before the message; the other agents start fresh and are told what was said up to that
point, and the new thread says which happened. A conversation with a shift's agent offers no edit,
because it works the shift.

## What the app keeps, and where

Records stay Markdown in each project's `.nightshift/`, and the app changes them only through `ns`
commands. Beside them the core keeps two SQLite files, compiled into `ns`, in the person's own
folders and never in a workspace or in Git:

| File | Holds | If it is lost |
| --- | --- | --- |
| `<data folder>/nightshift/index/<project>.db` | An index of the project's decision records: what the Decisions pages filter, search and sort. | Nothing: it is built again from the records the next time it is asked, and a record that changed is read again. |
| `<app folder>/app.db` | What no record can rebuild: the app's settings and the conversations with agents, each with every event it kept (messages, thinking, tool calls and results, compactions, changes of agent or model) and the messages still waiting in its line. | It is the only copy. `app.db.backup` beside it is the store as it stood before the day's first write. |

The data folder is `$XDG_DATA_HOME` (`~/.local/share`), `%LOCALAPPDATA%` on Windows; the app folder
is `nightshift/app` in the person's configuration folder. Settings and conversations an earlier
version kept as files there are brought into `app.db` once and moved to `before-app-db/`. Both files
use SQLite's write-ahead log, so keep them off network and synced folders.

## Check a packaged release

```bash
tests/packed-install.sh <folder> [<core of another version>]
```

runs the release in clean Linux containers with no network: the npm install on glibc and musl, the
native archive on images with no Node, and one workspace worked through both. It needs the release
packaged for the CPU docker runs, from a core built for `<cpu>-unknown-linux-musl`, which runs on
both C libraries.
