# The Nightshift app

A local app for Nightshift's records: projects, runs, plans and decisions from every agent, in one
place. Its server is the Nightshift core (`ns ui`); this folder holds the screens (`ui/`), the
contracts the screens and the core share (`contracts/`), the npm launcher (`launcher/`) and the
packaging tool (`tools/package.ts`).

## Run it from a checkout

```bash
npm ci --prefix app
npm run build --prefix app
npm start --prefix app
```

`npm start` builds the core and starts `ns ui`, which prints the link that signs the browser in.

## What a release ships

`node app/tools/package.ts --out <folder> --core <asset>=<binary> [--core …]` builds every artifact
from the release's core binaries, the built screens and the plugin folder:

| Artifact | Holds | Installs with |
| --- | --- | --- |
| `assets/ns-<asset>` | The core for one platform. | The plugin's `ns install-core`, which checks its pinned SHA-256. |
| `native/nightshift-<version>-<asset>.tar.gz` | The plugin folder with `bin/ns` and `ui/dist` beside it. | Unpacking it. `nightshift/runtime/ns ui` starts the app; nothing else is needed. |
| `npm/nightshift-agents-<version>.tgz` | The launcher and the plugin folder. | `npm install nightshift-agents`, then `npx nightshift-agents`. |
| `npm/nightshift-core-<platform>-<version>.tgz` | The core for one OS, CPU and Linux C library. | npm, as the one optional dependency whose `os`, `cpu` and `libc` match. |
| `npm/nightshift-ui-<version>.tgz` | The compiled screens and their `manifest.json`. | npm, as a dependency. |

The npm package downloads and compiles nothing at install: no package has an install script. On
its first start the launcher copies the platform package's core into the per-user store
(`$XDG_DATA_HOME/nightshift/core/<version>/<platform>/ns`), the store the plugin's hooks and
watchman read, so the app and a plugin of the same version run one core.

The screens carry their own version. `manifest.json` names the contract they were built for, and
the core says at start when the screens it found were built for another one, so a release of the
screens alone reaches every core whose contract it matches.

When npm leaves the platform package out (`--omit=optional`, or a lockfile written on another
platform), the launcher starts on a core of the same version already in the store, and otherwise
names the missing package and the command that installs it.

## The app and the plugin

The app reads and steers the same `.nightshift/` records the plugin writes, by the same run ids,
through the same `ns` verbs. A workspace a newer release wrote stays readable; writing verbs refuse
it and say to upgrade.

A shift that works unattended, and recovers from a crash or a usage limit, runs on the plugin's
hooks in the agent that works it. A background worker started from the app loads the app's plugin
copy for that session on a host that can load one (`NS_HOST_SESSION_LOADER` in
`plugins/nightshift/hosts/`) and has no copy installed; a host with its own copy runs that copy,
and one with neither is asked to install the plugin. The app's start says when no agent has the
plugin installed.

## Check a packaged release

```bash
tests/packed-install.sh <folder> [<core of another version>]
```

runs the release in clean Linux containers with no network: the npm install on glibc and musl, the
native archive on images with no Node, and one workspace worked through both. It needs the release
packaged for the CPU docker runs, from a core built for `<cpu>-unknown-linux-musl`, which runs on
both C libraries.
