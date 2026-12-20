# The Nightshift core

One native program, `ns`, that does what the model cannot do for itself, and nothing a model
does better. Every verb, hook and watchman the plugin, schedules and the app call is here.

## Crates

| Crate | Holds | Depends on |
| --- | --- | --- |
| `nightshift-domain` | Pure logic: records, the punch list, decisions, receipts, catalogs, leases, budgets, events, time states, the layout and lifecycle tables. No I/O. | nothing of ours |
| `nightshift-infra` | Adapters: the file system, processes (`process.rs` is the one platform seam), locks, Git, host descriptors and host adapters, migrations. | domain |
| `nightshift-application` | Every operation: the verbs, the hooks, the watchman, the dispatcher, and the ports the operations reach storage and tools through. | domain, infra |
| `ns` | The executable: it names the operation and hands it its arguments. | application |

The `ns` binary and the app reach the core only through `nightshift-application`. Domain logic
holds no file, process, clock or transport code.

## What goes where

- **Core** is supervision a model cannot do for itself: the stop hook with STOP and the deadline;
  the guard hook and the shift's protected files; the watchman's supervision and revival after a
  crash or a usage limit; one owner per shift (the lease) and no two writers on one file (locks);
  usage recording; the receipt timeline and the time states behind it.
- **An application operation** is a deterministic action the app, the CLI or an unattended
  process relies on to give the same result every time, done at once without a model: answering
  a decision, moving a plan item, a schedule, a recovery, filing a shift. It lives in
  `nightshift-application`, calls domain logic, and reaches disk and processes through
  infrastructure adapters.
- **The model** does judgement, planning and writing: composing a shift, reviewing work,
  checking a cited report, an inventory, applying a profile. A skill says how; no code here does
  it. When something people or unattended processes depend on needs a consistent result, it is
  code, whoever could technically do it.
- **A migration** reads an old format or layout. It is a versioned adapter in `migrate.rs`, driven
  by the rows of `state-layout.tsv`, and runs when a workspace is opened; everything else reads
  only the current format.

These rules decide where code lives, never whether an approved change is built.

## Storage

- A record is Markdown: a short header code writes (identity, links, status and the few fields
  the app reads) and a body the model writes freely. No code reads the body as a source of facts.
- Checks, competitions, usage and activity are events, appended to the shift's
  `events/<writer>.jsonl`, one stream per writer and machine, every event with a unique id. Readers
  keep one copy of an event seen twice and flag ids whose copies disagree. The streams are the
  history and are filed with the shift.
- `plugins/nightshift/lib/state-layout.tsv` says where every file lives;
  `plugins/nightshift/lib/file-lifecycle.tsv` says what each one is (temporary, operational,
  historical, derived or personal), who writes it and what proves it kept. Both are compiled in,
  and a key must be in both. A new file gets a row in each before code writes it. `ns files` shows
  the lifecycle to cleanup; a file no key names is never touched.

## Where things plug in

- **A host**: its data in `plugins/nightshift/hosts/<host>.conf`, its behaviour in a host adapter
  (`nightshift-infra/src/host_adapter.rs`), both registered in that file's `shipped()`; its
  conversations with the app in a connector (`nightshift-application/src/app/connectors.rs`, on
  the wire formats in `nightshift-infra/src/chat_wire/`) and its supervision in a watchman adapter
  (`nightshift-application/src/watchman/<host>.rs`), registered in `host_registry.rs`; its hook
  manifest and its plugin manifest. Shared code asks the registry for a capability and never names
  a host; a capability a host did not register is not offered, and the rest of it still works.
  A host, a provider connection, a model and an effort are four separate things, with one identity
  each in `nightshift-domain/src/agent_identity.rs`.
- **A tool, connector or MCP server**: one `Tool` in `nightshift-application/src/ports.rs`,
  registered in `tools()`, offered the same to every model under every host adapter. Use what a
  host already has (its own connectors) before adding one.
- **A platform**: `nightshift-infra/src/process.rs` for processes and owner commands,
  `paths.rs` for the home folder, `path_text.rs` in the domain for paths as text. No other module
  carries platform-only code.

## Checks

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

The contract suite in `crates/ns/tests/contract/` replays the recorded behaviour of every verb
and hook from `crates/ns/tests/fixtures/shell/`. A deliberate change to that behaviour updates the
fixtures it touches in the same commit.
