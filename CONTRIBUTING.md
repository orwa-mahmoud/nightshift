# Contributing to Nightshift

Contributions are welcome across planning, execution, receipts, customization, recovery, and
supported hosts. Share something you use, improve a workflow, or help another developer get a
successful first shift. Pull requests are reviewed by the code owners in
[`.github/CODEOWNERS`](.github/CODEOWNERS).

## Choose a contribution

| Bring | Start here |
| --- | --- |
| A recurring workflow for code, research, documents, or other deliverables | [Shift catalog · #21](https://github.com/orwa-mahmoud/nightshift/issues/21) |
| A way to capture evidence that helps you review work | [Evidence entries · #219](https://github.com/orwa-mahmoud/nightshift/issues/219) |
| Checks that verify completed work for a project stack | [Gate stacks · #417](https://github.com/orwa-mahmoud/nightshift/issues/417) |
| Scenarios to consider during planning | [Edge-case packs · #220](https://github.com/orwa-mahmoud/nightshift/issues/220) |
| A shift and what you found in review, including an interrupted or unsuccessful one | [Shift receipts · #22](https://github.com/orwa-mahmoud/nightshift/issues/22) |
| An improvement to Nightshift | [Propose an enhancement](https://github.com/orwa-mahmoud/nightshift/issues/new?template=feature_request.yml) |

Catalog entries are Markdown files. Use a shipped template or write your own headings and layout.
[Add to a catalog](docs/add-to-a-catalog.md) describes the fields each catalog reads.
For code contributions, the [contribution map](docs/contribution-map.md) identifies the relevant
files and checks.

## Words

Code, commands, messages, skills and docs use one word for each thing: a **shift**, never a run, and agents named
by their role and item. [Words](AGENTS.md#words) defines them.

## Working on a change

- **Use an existing issue or ongoing thread** when it fits. Open an issue for a new feature or
  substantial behavior change before implementing it. Typos and small fixes can go straight to a PR.
- **Keep one concern per PR.** Include the implementation, tests, and documentation needed for
  that change together.
- **The core builds everywhere.** Every verb, hook and the watchman run in the Rust core under
  `core/`. It builds and passes its tests on Linux, macOS and native Windows, formats with
  `cargo fmt` and lints clean under `cargo clippy -D warnings` with the lints the workspace sets;
  fix a finding rather than allowing it.
- **Shell must stay portable.** The launcher (`plugins/nightshift/runtime/ns`), the hook entry
  (`plugins/nightshift/hooks/run.sh`) and the test scripts run under POSIX sh or bash, and must work
  on macOS's bash 3.2: no bashisms newer than 3.2, no GNU-only flags (`xargs -d`, `sed -i`
  without a suffix, etc.).
- **Assertions must fail on bash 3.2.** In a Bats test, end every `[[ ]]`,
  `(( ))` and `!` statement with `|| false` (or a `|| { ...; return 1; }`
  group): bash 3.2 ignores those failures anywhere but a test's last line, and
  no bash fails a test on `!`. `tests/bats-assertions.bats` rejects the bare forms.
- **PowerShell must stay portable.** The native Windows launcher
  (`plugins/nightshift/runtime/windows/ns.ps1`) and the hook dispatchers run under Windows
  PowerShell 5.1 and PowerShell 7. Avoid syntax and APIs that exist on only one of those runtimes.
- **Test both gate outcomes.** For a stop-gate change, demonstrate a blocked stop and a permitted
  stop. Include the focused test results or sanitized reproduction output in the PR.

## AI-assisted contributions

AI-assisted contributions are welcome. Every contribution must be reviewed and understood by
the person submitting it before opening a pull request.

Contributors should be able to explain the problem they are addressing, the value of the
proposed change, and how they verified it. Research and published standards are valid
foundations for a contribution.

AI may assist with research, drafting, implementation, and verification. Responsibility for
the contribution remains with the person submitting it.

## Setup

```bash
git clone https://github.com/orwa-mahmoud/nightshift.git
cd nightshift
```

Run the repository checks from this checkout. Exercise plugin changes in a separate scratch
project using the checkout's plugin.

For Claude Code, start a session from the scratch project with the absolute path to the plugin:

```sh
claude --plugin-dir /absolute/path/to/nightshift/plugins/nightshift
```

For Codex, register the checkout as a local marketplace, then install its plugin:

```sh
codex plugin marketplace add /absolute/path/to/nightshift
codex plugin add nightshift@nightshift
```

Review and trust the hooks, then open a new conversation in the scratch project. Enable one
Nightshift copy for the test and run `/nightshift:setup`.
[Installation and host setup](docs/install.md) covers hook trust and platform details.

## Checks

Run the tests covering the behavior you changed and report the command and result in your PR.
For example, a clock-out gate change starts with
`cargo test --manifest-path core/Cargo.toml --locked --test contract clock_out_gate`. For prose
changes, check links, paths, and commands.

The contract fixtures in `core/crates/ns/tests/fixtures/shell/` record what each verb and hook
prints, exits with and writes. A deliberate change to that behavior updates the fixtures it
touches in the same commit.

The commands below cover broader verification when the change needs it.

| Command | What it checks |
| --- | --- |
| `cargo test --workspace --locked` in `core/` | The core's unit tests and the contract suite. |
| `tests/core-tests.py` | The same tests several at once, the longest first; `tests/core-tests.py 2/4` runs the second of four shares, as CI deals them out to its machines. `--record` writes the timings the shares are dealt by. `--pack FILE` compiles the tests into an archive and `--packed FILE` runs them from it. |
| `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets --locked -- -D warnings` in `core/` | Format and lint for the core, as CI runs them. |
| `tests/run-parallel.sh` | The Bats suite (documentation, skills, manifests, the installer, hook manifests, CI tooling) in parallel, 6 shards by default. It drives the built core, so build it first with `cargo build --manifest-path core/Cargo.toml`. |
| `tests/run-shard.sh 1 1` | The Bats suite as CI runs it. `--list` prints its files without running Bats; `NIGHTSHIFT_SHARD_JOBS=4` runs four files at once. |
| `bats -r tests/` | The Bats suite, serially. |
| `npm run typecheck`, `npm run lint`, `npx vitest run` and `npm run build` in `app/`, after `npm ci` | The app's types, lint, tests and build. The server tests start the built core. |
| `tests/packed-install.sh <release folder>` | A packaged release installed in clean Linux containers; [the app's README](app/README.md) says how to package one. |
| `tests/ci-local.sh` | Every pull request check that runs off GitHub: on the developer's computer, and in Linux containers for the Linux, remote SSH, devcontainer and packaged-install jobs. `tests/ci-local.sh <job>` runs one; `--list` names them. |
| `tests/lint-shell.sh` | Shell lint, the same set CI checks. |
| `claude plugin validate . --strict` | The manifests and the marketplace. |
| `evals/run.sh` | The catalog contract schema, the case book, and the size budgets. |

The armed lifecycle runs in the core and needs neither Python nor jq.

For each affected surface, record the revision, environment, command and observed outcome in
the PR. If a check needs another platform or account, name the outstanding check and link its
CI job or verification issue. For a failed scanner, link the job and record the rule and file
when available. The contributor investigates the finding and the reviewer verifies the resolution.

For a new host, state which interface the evidence covers. A CLI claim needs a shift worked through the
CLI. An editor claim needs a shift started inside the editor, including the gate with work open,
completion receipts and owner STOP. A recovery claim needs an interrupted session returning to
the same conversation and a check that owner STOP ends recovery. Include the host version and
installation method so another contributor can repeat it.

### Adding or changing a host

A host is registered, never named in shared code. Shared code asks the registry for a capability
and gets it or learns it is not offered; it holds no host name and no host's wire format.

| To add | Put it in | Registered by |
| --- | --- | --- |
| What differs as data: the CLI and its probe arguments, payload fields, tool names, reply templates, how a model and an effort are spelled, the API key variable, the plugin's install commands | `plugins/nightshift/hosts/<host>.conf`; `hosts/README.md` lists every field | one line in `shipped()` in `core/crates/nightshift-application/src/host/host_adapter.rs` |
| What differs as behaviour at hook time and on the command line: where the host keeps its Nightshift copies, whether it runs their hooks, how it lists models, a headless agent's command line, usage readings, limit resets | a `HostAdapter` beside the others in `host_adapter.rs`; every method has a default, so implement only what the host does differently | the same line |
| A conversation with the app | a connector in `core/crates/nightshift-application/src/app/connectors.rs`, on the wire format in `core/crates/nightshift-application/src/host/chat_wire/`; reuse a protocol module another host already speaks | `connectors::shipped()` |
| Supervision of an unattended shift | a watchman adapter in `core/crates/nightshift-application/src/watchman/<host>.rs` | `watchman::shipped()` |
| The host's own plugin and hook manifests | `plugins/nightshift/` | the host's marketplace |

A capability a host does not register is not offered: `ns hosts` leaves it out of the `offers`
line, the app says why beside the agent, and a request for it is refused in words, while
everything else about the host keeps working. Never offer a host that only holds conversations as
an unattended agent. A new kind of capability gets a new method on the adapter, or a new entry
in the application registry (`host_registry.rs`), with a default that says it is not offered; a
new implementation of an existing one needs only the rows above and its tests.

Exercise it with `cargo test -p nightshift-application --test hosts`. That suite asks every
registered host for what it offers against CLIs that print known text, and registers a host of
its own with a subset of capabilities, which must work for what it registered and be refused the
rest without a change to shared code. Add the new host's CLI to the suite's fake CLIs so the same
checks cover it, then verify against the real CLI and its official documentation: `ns hosts
<host>` and `ns hosts --json <host>` on a computer that has it, signed in.

CI selects jobs from the paths changed ([`tests/ci-paths.sh`](tests/ci-paths.sh)), and one check,
`all-checks`, passes once every selected job has. Documentation runs the docs contract and skill
prose the skills contract. Core and plugin code run the core's tests on Ubuntu, macOS and native
Windows (under PowerShell 5.1 and 7), the Bats suite on Ubuntu and macOS (system Bash 3.2), and the
remote SSH and devcontainer fixtures. Changes to the app, the core or plugin code run the app's
types, lint, tests and build on Ubuntu and its server tests on macOS and Windows, and install a
packaged release in clean containers. Lint and plugin validation run for the files they cover.
Two skill scans, `Cisco skill-scanner` and `NVIDIA SkillSpector`, are required as well: a serious
finding in a shipped skill keeps the pull request from merging. They report on every pull request,
and scan when it changes a skill.

A test of behaviour the core implements once for every platform belongs in the core's Rust suite.
Bats and the PowerShell scripts under `tests/windows/` hold what needs a real process, file
system, shell, hook manifest, package or host: add to them only for that.

Every job builds the core with the dev profile. The Linux jobs that only run it share one static
build, and one Mac compiles the core's tests for the Macs that run them. Pull requests read caches and never write them: [`ci-cache`](.github/workflows/ci-cache.yaml)
writes them from `main`. Release builds run in the release workflow alone.
[CI workflow](.github/workflows/ci.yaml)

### Privacy lint

Stage your contribution and run `python3 tests/lint-privacy.py` with Gitleaks 8.30.1 on
your PATH. CI runs the same check on the proposed tree for every pull request. It checks
credential patterns, personal email addresses in text and filenames, private key and credential
files, environment files and common opaque bundles such as ZIP archives, PDFs and databases.
Use reserved addresses such as `tester@example.invalid` in examples. Environment templates
may use `.env.example`, `.env.sample` or `.env.template`; their contents are checked.

The report identifies the rule and location. Remove or replace the sensitive material before
pushing. If a real credential has already been shared, revoke or rotate it and follow
[the reporting guidance](SECURITY.md). The lint examines the staged snapshot. Historical
commits, image pixels, and arbitrary binary payloads need separate review.

## Releasing

Nothing is published by merging your pull request. Version numbers and the changelogs are not
yours to edit: [release-please](.github/workflows/release-please.yaml) writes them from commit
subjects, and holds them in one release pull request. A releaser approves and merges it when a
release is due; that merge tags the commit, and the same workflow publishes everything that waited.

Three components are released, each with its version, tag and changelog. A commit counts for the
component whose folder it changes:

| Component | Folder | Tag | Publishes |
| --- | --- | --- | --- |
| Plugin | `plugins/`, `skills/`, `launcher/` and the repository root | `v1.2.3` | The marketplace version, the native archives, `nightshift-agents` on npm |
| Core | `core/` | `core-v1.2.3` | One binary per platform, their checksums, the `nightshift-core-*` npm packages |
| App | `app/` | `app-v1.2.3` | The screens: an archive with its checksum, `nightshift-ui` on npm |

One release pull request is open at a time. While the core or the app has releasable commits it is
theirs, `chore: release main`, with the next version and changelog of whichever of the two changed.
Merging it releases them and the plugin with them: once every published file reads back with the
digest recorded for it, the same workflow merges the pull request that names the new screens and
the one that moves the pin to the new core, then opens the plugin's release and merges it
(`.github/ship-plugin.sh`). What the plugin's changelog was waiting to carry goes out with it, and a
comment on the release pull request lists those changes, brought up to date on every push to `main`.
While neither the core nor the app waits, the release pull request is the plugin's own, and merging
it releases the plugin alone, with the core it already pins. `release-please-config.json` holds the
core and the app, `release-please-plugin-config.json` the plugin.

A GitHub release stays a draft until all its files are on it and read back as they were built. Its
job then publishes it, and from then on GitHub refuses any change to its files or its tag.

The core is built once per target, and the release assets and npm packages are those same files.
The plugin pins the core it runs in `plugins/nightshift/runtime/core-release.tsv`: version,
contract and each asset's SHA-256, and names its screens in
`plugins/nightshift/runtime/ui-release.tsv`. When a step cannot be done, its pull request stays
open and the failed job says why; run the job again, or merge by hand, the screens and the pin
first. A release of the app alone ships the screens to every core whose contract they were built
for: a running app offers them. The plugin is released after it only when its changelog has
something waiting; otherwise its next release carries the screens to people who never took the
offer.

The core compiles in files from outside `core/` (the app's contract, host descriptors, catalog
tables). `core/shared-inputs.lock` records them, and a core test fails until the lock is rewritten
with the change, so such a change is released with the core too:

```bash
NIGHTSHIFT_UPDATE_SHARED_INPUTS=1 cargo test -p ns --test contract shared_inputs
```

`tests/release-dry-run.sh <binaries folder> <targets>` runs every release against a folder in place
of GitHub and npm: each component alone, all three in order, a target that failed to build, and a
publish cut off part way and run again. Publishing leaves alone what is already published with
the same content, so a failed release job is run again as it is.

Every pull request into `main` needs the `Release merge authorization` check, which passes once
the author, or a reviewer who approved the latest commit, holds the role the change needs:

| Change | Role |
| --- | --- |
| Every change but those below | a maintainer, listed in [`.github/MAINTAINERS`](.github/MAINTAINERS) |
| The Release Please pull request, and the files that decide a version: the plugin's manifests, the marketplace files, `core/version.txt` and the Release Please files | a releaser, listed in [`.github/RELEASERS`](.github/RELEASERS) |
| Workflows, the merge gate, `CODEOWNERS` and both lists | the repository owner |

Each role holds the rights of the roles above it. The pull requests the release app opens after a
release, naming the published core or screens in the plugin, merge as a maintainer's do. The plugin's
release that follows a release of the core or the app needs no second approval: the releaser who
merged that release gave it. A push after an approval returns the check to pending until the new
commit is approved.

Release tags (`v*`, `core-v*`, `app-v*`) are made by the release app. A release run started by hand, to
publish a tag again, goes on only when a releaser started it.

What decides the version is the subject line of your commits, so write them to the
[Conventional Commits](https://www.conventionalcommits.org/) spec:

| Subject | Effect |
| --- | --- |
| `fix: …` | patch — `0.7.4` → `0.7.5` |
| `feat: …` | minor — `0.7.4` → `0.8.0` |
| `feat!: …`, or a `BREAKING CHANGE:` footer | major |
| `docs: …` `chore: …` `ci: …` `test: …` `refactor: …` | no release, no changelog entry |

Use `feat:` for new catalog entries, even when they are Markdown, `fix:` for corrections to
catalog behavior, and `docs:` for documentation-only changes.

Only `fix:` and `feat:` reach the changelog, so a subject is user-facing text: say what the change
does for someone running a shift, not how it was implemented. Do not tag by hand, and do not edit
a host manifest's version, `core/version.txt`, the app's version or a `CHANGELOG.md` — a pull
request that does will conflict with the release it is trying to describe.

## Project fit

Nightshift integrates through the native plugins, skills, and hooks of Claude Code, Codex, Cursor,
and Antigravity. Keep implementations in those extension points, with shared behavior aligned
across hosts.
OS scheduling and recovery run outside the session so a shift can start or resume when the agent
is absent.

Preserve the owner's chosen rules, local state, and control over starting and stopping work.
Make new policy explicit and configurable. The MIT plugin runs locally with the coding agent
the owner selects. Keep additional hosted services, accounts, and connectors optional.

## License

MIT — by contributing you agree your work ships under it.
