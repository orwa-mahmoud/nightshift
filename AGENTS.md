# Agent contribution guide

AI-assisted contributions are welcome. The same correctness, security, licensing,
testing, and quality standards apply regardless of which tools are used.

- Read [`CONTRIBUTING.md`](CONTRIBUTING.md) before changing the repository.
- Use the [contribution map](docs/contribution-map.md) to choose an area, likely files, and focused
  checks.
- Work from an open issue for anything beyond a typo or small fix.
- Keep Nightshift inside the native Claude Code, Codex, and Cursor plugin, skill, and hook
  ecosystems; do not introduce another runtime or installation channel.
- Keep each pull request focused on one concern.
- Run the checks required by `CONTRIBUTING.md` and report their exact results.
- Never claim that a check passed unless it was actually run successfully.
- Treat generated work as untrusted until it has been reviewed for correctness,
  security, licensing, and repository fit.

## Words

Nightshift uses one word for each thing, in commands, flags, folders, code, screens, messages,
skills and docs.

- **Shift** — the work a person plans, starts, pauses, stops, files and reads: a punch list worked
  to completion. "Run" is only a verb ("run a shift", "the app runs"); it never names a thing.
- **Agents** — any mix of the roles below. Identify one by its role, its item and, in a
  competition, its candidate number: "the Reviewer of item ab12", "Builder 2 of item ab12".
- **Coordinator** — directs the shift, hands out items and integrates them. It can do the whole
  shift alone.
- **Builder** — produces one assigned item, or one candidate in a competition.
- **Reviewer** — examines completed work before it is integrated.
- **Judge** — evaluates the candidates of a competition.
- **Competition** — producing and evaluating alternative solutions for one item. An ordinary item
  has none.
- **Candidate** — one solution in a competition, assigned to a Builder, whether candidates are
  built at the same time or one after another. A retry of the same assignment keeps its candidate
  number.

A role names the job and its permissions. A character is separate: the instructions and skills
the owner gives an agent in that role.

The app ships in six languages, and each has one word for each of these too:
[the words in each language](docs/vocabulary.md#words-in-each-language). Use them for every new
string.

## Versions of the app's screens

The screens and the core must share one contract, the files in `app/contracts/`. Installs take any
patch of the screens they have, so a patch must always work with the same core.

- **The contract did not change:** the next version is a patch, `0.3.0` to `0.3.1`, or a minor for a
  feature. Existing installs can take a patch at once.
- **The contract changed, in any way:** the next version is a new minor, `0.3.1` to `0.4.0`, never
  `0.3.2`. Commit the change as `feat:` when it adds something. When only `fix:` commits are waiting,
  Release Please proposes a patch and the release pull request fails: land a commit that changes only
  files under `app/` and ends with `Release-As: 0.4.0`.

Never edit the version by hand, and never link the screens by an npm dist-tag: npm keeps the old
version on an update. [The app's README](app/README.md#screens-released-on-their-own) has the rest.

## How Nightshift is built

- **The model decides; the runtime does only what a model cannot.** Mechanics are for what the
  model cannot see or do for itself: keeping a process alive and reviving it, holding a deadline,
  honouring STOP, surviving a crash, keeping files safe from two writers, and keeping a session
  working while a box is still open. Planning, judging when work is done, resolving conflicts and
  choosing what to share belong to the model, guided by clear instructions in the skills. Before
  adding a check, validator, state machine or setting, ask whether an instruction would do. Add the
  mechanism only when the model cannot handle the case, and say why in the pull request. An error
  names a fix the model can make, and never stops the model from fixing what it can.
- **Instruct, don't police.** When the model needs steering, such as an open item when it tries to
  stop or a receipt that is due, a hook gives it a short instruction at that moment. Hooks do not
  verify its work or second-guess its judgement.
- **One source of truth.** Every fact lives in one place and is read from there. Never add a
  setting that repeats what a file the owner already edits says (Git's ignore rules, the punch-list
  contract, a template), and never keep the same value, message or rule in two files.
- **The owner can change everything.** Rules, templates, contracts, gates and every shipped default
  belong to the owner, who may edit or replace any of them with their own. Ship commented defaults
  the owner edits, not settings that generate them. A guard restricts only what the owner turned
  on, or what protects the shift's own records.
- **Nothing is published by default.** Nightshift commits locally. It pushes, opens a pull request
  or posts only when the owner's punch list says so.
- **The feature list stays true.** `plugins/nightshift/skills/features/SKILL.md` lists everything Nightshift
  can do, and an agent reads it first when someone asks whether Nightshift can do something. A change that
  adds, changes or removes a feature updates its entry in the same change: what it does, what it can be
  used for, and where its details are, in two or three lines.
- **Already done is not a failure.** A step that finds its work already done skips it, says so
  in its output, and goes on. It fails only when it cannot do what is still needed.
