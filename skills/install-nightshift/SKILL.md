---
name: install-nightshift
license: MIT
description: Install the full Nightshift plugin, with its hooks and runtime, into Claude Code, Codex, Cursor or Antigravity.
---

# Install Nightshift

Nightshift is a plugin, not a standalone skill. Its skills call a bundled runtime and depend on
hooks: the clock-out gate, the guard and the usage accounting. A copied skill folder carries none
of that, so this skill installs the real plugin from its marketplace,
`https://github.com/orwa-mahmoud/nightshift`, on each host the user wants it on.

## 1. Read what is installed

Check each host that exists on this machine. A host whose CLI is not on `PATH` and whose folder is
absent is not installed. Skip it.

| Host | Present when | Nightshift installed when |
| --- | --- | --- |
| Claude Code | `claude` runs | `claude plugin list` shows `nightshift@nightshift` |
| Codex | `codex` runs | `codex plugin list` shows a `nightshift@…` entry `installed` |
| Cursor | `agent` runs, or `~/.cursor` exists | `~/.cursor/plugins/cache/` or `~/.cursor/plugins/local/` holds a folder with `nightshift` in its name |
| Antigravity | `agy` runs | `agy plugin list` shows `nightshift`, or `~/.gemini/config/plugins/nightshift` exists |

On Windows, `~` is `%USERPROFILE%`. Report each host on one line: absent, present without
Nightshift, or present with Nightshift and its version.

Where a Nightshift runtime already answers, `ns hosts` says the same in one `plugin` line per host,
and tells the cases apart:

| `plugin` | Meaning | What to do |
| --- | --- | --- |
| `installed` | The full plugin, with hooks and runtime. | Nothing, or update an older version. |
| `skills-only` | Skills without hooks or runtime, as a directory edition installs. | Install the full plugin, then turn the skills-only copy off so one Nightshift is enabled. |
| `unusable` | A copy whose runtime cannot run. | Run that copy's `runtime/install-core`, or update the plugin. |
| `absent` | The host's own record holds no Nightshift. | Install it. |
| `unknown` | The host keeps no record that can be read. | Check in the host's own plugin list before installing, so no second copy is added. |

Cursor lists no installed plugins from its command line. When neither folder above exists, say
that it cannot be told from outside, and ask the user to look under **Settings → Plugins** before
installing.

**One copy per host.** Codex can hold two Nightshift copies, for example a directory install and
the marketplace one. Two enabled copies both run their hooks, and Start refuses the shift. When a
host shows two, name both with their versions, keep the `nightshift@nightshift` copy, and give the
user the command to remove the other, such as `codex plugin remove nightshift@<other-marketplace>`.
Never add a copy beside an existing one.

## 2. Install on this host first

Install on the host you are running in, unless it already has Nightshift. For an older version,
update it instead.

- **Claude Code**

  ```bash
  claude plugin marketplace add orwa-mahmoud/nightshift
  claude plugin install nightshift@nightshift
  ```

  Update: `claude plugin marketplace update nightshift`, then
  `claude plugin update nightshift@nightshift`.

- **Codex**

  ```bash
  codex plugin marketplace add orwa-mahmoud/nightshift
  codex plugin add nightshift@nightshift
  ```

  Update: `codex plugin marketplace upgrade nightshift`.

- **Cursor** installs plugins in its own window. Give the user these steps: open
  **Customize → Add → From GitHub Repository**, paste `https://github.com/orwa-mahmoud/nightshift`,
  choose a scope, select **Import**, then select Nightshift from the imported marketplace.

- **Antigravity** loads a plugin folder from the user profile. It is supported on macOS and Linux;
  on native Windows, say so and skip it. Fetch the repository into a temporary folder, copy the
  plugin folder, and check the copy:

  ```bash
  git clone --depth 1 https://github.com/orwa-mahmoud/nightshift.git "$TMPDIR/nightshift-install"
  mkdir -p ~/.gemini/config/plugins
  cp -R "$TMPDIR/nightshift-install/plugins/nightshift" ~/.gemini/config/plugins/nightshift
  agy plugin validate ~/.gemini/config/plugins/nightshift
  ```

  For one workspace only, copy it to `.agents/plugins/nightshift` in that workspace instead.
  Update: replace the copied folder with the new one; never keep two.

A marketplace that is already added makes `marketplace add` report it. That is not a failure;
continue with the install.

## 3. Offer the other hosts

For each other host that is present without Nightshift, ask once whether to set it up as well,
and install only on a yes. Never install on a host the user did not agree to.

## 4. Say what each host still needs

Finish with one line per host you touched:

- **Claude Code:** restart Claude Code to load the plugin.
- **Codex:** review and trust the plugin's hooks with `/hooks`, then start a new conversation.
- **Cursor:** start a new agent chat once Nightshift shows as installed.
- **Antigravity:** allow the plugin's hooks when Antigravity asks, and allow the commands a shift
  needs in its settings: a headless revival answers no permission prompt.

A host whose hooks are not allowed yet runs the skills and none of the supervision. Say so in that
host's line, with the step above, and do not install a second copy to work around it.

Then name the first step: open the project Nightshift should work on, and run Setup
(`/nightshift:setup` on Claude Code and Cursor, `$nightshift:setup` on Codex, the Nightshift Setup
skill on Antigravity).

If a command fails, show its output and stop on that host. Do not retry with other flags.
