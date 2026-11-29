# Nightshift for Antigravity

This local preview supports attended work in the Antigravity app and interactive `agy` on macOS
and Linux. It requires Bash and Git. It uses the same workspace and punch list as the other
Nightshift hosts. Keep the session open and use one worker per run. Automatic clock-out, host
permission hooks, unattended recovery, and token accounting are outside this preview.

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

Google's [plugin guide](https://antigravity.google/docs/build-plugins) describes the App and CLI
plugin format.
