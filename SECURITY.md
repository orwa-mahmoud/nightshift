# Security Policy

## Supported versions

Only the latest release is supported. Nightshift itself has no telemetry and
does not phone home. A running shift does launch the coding agent selected by
the owner (`claude`, `codex`, or Cursor's `agent`), whose own network behaviour
and policies still apply. If the owner configures `notifyCommand`, Nightshift also executes that
command locally at the documented shift-ending or recovery-failure events; the
command may access the network because it is unrestricted owner-provided shell.

The primary Nightshift attack surface is therefore its local hook and runtime
scripts, the permissions granted to the coding agent, and any owner-configured
notification command.

## What the runtime needs

The plugin is one native program, the Nightshift core, with its skills and Markdown. It installs
no package. A POSIX `sh` launcher starts the core on macOS and Linux, and a PowerShell 5.1 or later
launcher on native Windows. Git is needed for a shift that works a repository. Nothing else is
required to enforce the owner's rules: no `jq`, Python or Node.js.

## Tightening an unattended shift

Beyond protecting its own state files, Nightshift restricts only what the owner chooses: a shift
can do what the host session allows. The owner narrows it in `.nightshift/rules.json`, and the
hooks enforce those rules in every permission mode:

- `forbiddenCommands` denies a command that matches a pattern, such as `git push`.
- `protectedDirs` keeps named directories out of `git add` and every commit.
- `neverCommitPatterns` refuses a commit whose diff matches a pattern, such as a key or a password.
- `expectedEmail` refuses a commit made under another identity.
- `toolDeny` denies named host tools.
- `elevation` covers five categories that create system state (`sudo`, `containers`,
  `global-packages`, `daemons`, `external-services`), each allowed or denied by the owner.

Three shipped profiles set common combinations: No push, Own branch only, and
No secrets in commits. A profile sets only the sections it names, and a section it leaves out
stays as the project has it. The three lines on what is kept from the agent add to what the
project keeps already.
[Owner knobs](docs/knobs.md) lists every setting. During a shift a rule changes only at the owner's own request, which the agent
passes on with `ns set-rule` and the runtime [checks against the owner's message](docs/shift-lifecycle.md#which-messages-count).
These guards are hardening, not a sandbox.

## Secrets

During a shift the agent can neither read nor rewrite `rules.json`. `neverCommitPatterns` and
`protectedDirs` keep credentials out of commits. The support bundle that `ns export-support`
writes leaves known sensitive fields out, stays on the machine, and is never uploaded.

## Reporting

Report security issues in a public issue. Nightshift is a local plugin: gate, hardhat,
knobs, receipts, and other local guard misses belong in the open, including a
bound agent that can defeat its own contract. A commit-guard hole that lets the
night stage a file it can already read is a public hardening report too. Leave
secrets, prompts and repository content out of the issue.

A failed or interrupted night that is not a new hardening report belongs on a
[Failed shift](https://github.com/orwa-mahmoud/nightshift/issues/new?template=failed_shift.yml)
report. That form asks for host/version and sanitized markers; it must not
include prompts, credentials, repository content, or a full transcript.

When reporting, please include:

- The coding agent (Claude Code, Codex, Cursor or Google Antigravity), its version, and the plugin
  version.
- The operating system and shell version.
- A minimal reproduction.

You'll get a reply within a week.
