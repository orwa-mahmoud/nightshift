# Nightshift for Antigravity

This local preview supports attended work in the Antigravity app and interactive `agy`, plus an
opt-in CLI launcher for approved local work on macOS and Linux. It requires Bash, Git and `jq`.
It uses the same workspace and punch list as the other Nightshift hosts.

From a Nightshift checkout, use Bash and `jq` to assemble the plugin, then use `agy` to
install it into your Antigravity profile:

```sh
bash integrations/antigravity/build.sh ./nightshift-agy
agy plugin validate --strict ./nightshift-agy
agy plugin install ./nightshift-agy
```

Open a local Git repository in the Antigravity app or launch `agy` from the repository. Use
`/nightshift-shift` to draft a plan, work one approved item, or review a receipt. Start with one
small change and a check you can run locally. Sign in to Antigravity before starting a session.

For terminal inspection, use `runtime/ns` inside the assembled plugin directory. Run it from the
repository, passing the absolute plugin path. For example:

```sh
/absolute/path/to/nightshift-agy/runtime/ns status
/absolute/path/to/nightshift-agy/runtime/ns path punch-list receipts
```

For a named run, set `NIGHTSHIFT_RUN` before using `path`. To pause a task in this preview,
interrupt the Antigravity conversation. The unfinished item stays open for the next session.

## Managed CLI run

Plan and approve the items first. From the repository root, run the launcher from the assembled
plugin directory. Omit the run name if there is only one run:

```sh
/absolute/path/to/nightshift-agy/scripts/ns-agy my-run
```

Use a signed-in `agy` with the same package installed and enabled. The launcher requests the CLI
sandbox, uses the current Antigravity tool permissions, and runs in the foreground. It uses no
approval bypass flag. The Stop hook asks the bound conversation to continue when approved items
remain, with one reminder for the current count of open items. Clock-out requires the original
list to be complete and any blocking evidence checks to pass.

If the CLI exits with an error after the hook has identified its conversation, the launcher tries
that exact conversation once. Both attempts have a 30-minute CLI timeout. If the CLI exits before
binding, ends with open items, or fails again, the launcher returns a failure and leaves the
punch list and receipts available. Use the terminal stop command for the selected run, or
interrupt the launcher. Resolve any approval prompt in an attended session.

After a stop order, use the standard Nightshift `reset-shift` for the selected run before running
it again. Set `NIGHTSHIFT_RUN` to the run name when several runs exist. Reset preserves the punch
list and receipts and clears the stop marker and deadline.

The desktop app remains attended. The launcher supervises its own CLI process, so it covers a
failed agent invocation during that run. Host permission hooks, restart after loss of the
launcher, and token accounting are outside this preview.

Google's [plugin guide](https://antigravity.google/docs/build-plugins) describes the App and CLI
plugin format.
