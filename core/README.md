# The Nightshift core

One native program, `ns`, that does what the model cannot do for itself, and nothing a model
does better. Every verb, hook and watchman the plugin, schedules and the app call is here.

## Crates

| Crate | Holds | Depends on |
| --- | --- | --- |
| `nightshift-domain` | The rules: records, the punch list, decisions, receipts, catalogs, leases, budgets, events, time states, the layout and lifecycle tables. And the **ports** (`src/ports/`): a trait for each thing the program needs from outside itself, such as "how much room do these folders take". It touches no file, process, clock or network. | nothing of ours |
| `nightshift-infra` | The **adapters**: one for each port, with the macOS, Linux and Windows differences inside it. It knows no plan, shift or receipt. | domain |
| `nightshift-application` | The operations: the verbs, the hooks, the watchman, the dispatcher, plans, shifts, receipts, history and migrations. They work through the ports. | domain |
| `nightshift-http` | The app's local server: a request in, an operation, an answer out. | domain, application |
| `ns` | The executable. It connects each adapter to its port, names the operation and hands it its arguments. | application, http, infra |

`ns` and the app reach the core only through `nightshift-application`.

## Ports and adapters

A port is a trait in `nightshift-domain/src/ports/`; `Ports` there holds one of each. Its adapter is
in `nightshift-infra`, and `nightshift_infra::adapters()` gives the whole set. `ns` passes that set to
`nightshift_application::connect` before it does anything else.

An operation does not name a port. It calls `nightshift-application/src/system/`, which has the names
of the standard library in front of the ports: `system::fs`, `system::process`, `system::env`,
`system::clock`, and one module each for locks, the network, the keychain, memory, the room things take
on the disk, the app's own store and the rest.

- **Something new from outside the program** (a file, a process, a size, the clock, the network) gets
  its port, its adapter and its `system` function with the first use.
- **One job, one function.** Look for it in `system/` and in the domain (`words.rs`, `line_ends.rs`,
  `path_text.rs`, `digest.rs`, `calendar.rs`, `bytes.rs`) before writing one.
- **Every size a person sees** comes from `system::disk_use`: the room something takes on the disk, a
  file with several names counted once. A file's length says only how far it has grown.
- **Every Git command** starts at `checkout/git.rs`.
- Clippy refuses `std::fs`, `std::process`, `std::env` and the system clock in `nightshift-application`
  and `nightshift-http`; each crate's `clippy.toml` names what to call. Threads, channels and the
  program's own input and output are the standard library's.
- A test connects the real adapters the same way, and may read the disk itself to check a result.

## What goes where

- **Core** is supervision a model cannot do for itself: the stop hook with STOP and the deadline;
  the guard hook and the shift's protected files; the watchman's supervision and revival after a
  crash or a usage limit; one owner per shift (the lease) and no two writers on one file (locks);
  usage recording; the receipt timeline and the time states behind it.
- **An application operation** is a deterministic action the app, the CLI or an unattended
  process relies on to give the same result every time, done at once without a model: answering
  a decision, moving a plan item, a schedule, a recovery, filing a shift. It lives in
  `nightshift-application`, calls domain logic, and reaches disk and processes through the
  ports.
- **The model** does judgement, planning and writing: composing a shift, reviewing work,
  checking a cited report, an inventory, applying a profile. A skill says how; no code here does
  it. When something people or unattended processes depend on needs a consistent result, it is
  code, whoever could technically do it.
- **A migration** reads an old format or layout. It is a versioned adapter in `record/migrate.rs`, driven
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
  (`nightshift-application/src/host/host_adapter.rs`), both registered in that file's `shipped()`; its
  conversations with the app in a connector (`nightshift-application/src/app/connectors.rs`, on
  the wire formats in `nightshift-application/src/host/chat_wire/`) and its supervision in a watchman adapter
  (`nightshift-application/src/watchman/<host>.rs`), registered in `host_registry.rs`; its hook
  manifest and its plugin manifest. Shared code asks the registry for a capability and never names
  a host; a capability a host did not register is not offered, and the rest of it still works.
  A host, a provider connection, a model and an effort are four separate things, with one identity
  each in `nightshift-domain/src/agent_identity.rs`.
- **A platform**: the adapters in `nightshift-infra`, `process/` for processes and owner commands,
  `files.rs` for the file system and `disk.rs` for the room things take; `path_text.rs` in the domain for
  paths as text.

## Checks

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

The contract suite in `crates/ns/tests/contract/` replays the recorded behaviour of every verb
and hook from `crates/ns/tests/fixtures/shell/`. A deliberate change to that behaviour updates the
fixtures it touches in the same commit.
