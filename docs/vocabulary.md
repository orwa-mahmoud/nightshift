# Vocabulary

The working files and the terms you will see during a shift. Who writes each file under
`.nightshift/`, whether it can be rebuilt, and when it changes or is filed is in the
[state map](../plugins/nightshift/skills/nightshift/references/shift/state-map.md#every-file-and-who-writes-it).

| Term | File / mechanism | Meaning |
|---|---|---|
| **punch list** | `.nightshift/punch-list.md` | the approved work and its checkboxes; the shift contract above the items survives Archive and binds the next shift |
| **state workspace** | `.nightshift/` | the folder that owns run state — punch list, rules, receipts; may sit beside or above the work target |
| **work target** | `.nightshift/run/work-target` | the folder that receives inspection and verification — a Git repository in repository mode, a persistent non-Git folder in artifact mode |
| **work mode** | `.nightshift/run/work-mode` | `repository` or `artifact`; legacy repositories can omit it, but a non-Git folder needs Setup to record artifact mode |
| **clock-out gate** | Stop hook + `.shift-armed` | the bound session can't clock out while the armed punch list has open Items |
| **hardhat** | PreToolUse hook | mandatory safety equipment — your forbidden commands, protected dirs, secret patterns, and expected commit identity; denied, not discouraged |
| **process lease** | `.nightshift/run/.shift-lease` | transient ownership of the active shift process — each watchman recovery advances its generation, admitting the recovered worker and fencing stale processes on the same conversation without locking other tabs |
| **item gate** | project verification commands | checks run at the selected cadence: per item, final, custom, or none; a check that runs must pass |
| **receipt** | `.nightshift/receipts/` | one file per item, written by the agent, plus the index and the morning receipt the runtime writes: progress, results, verification, outputs, and measured usage and duration |
| **archive** | one folder per shift, `.nightshift/archive/<YYYY-MM-DD>/` by default and laid out like the live site; `archive.root` and `archive.layout` move and name it | where a finished shift is filed: ticked items, their receipts, handled snags and answered decisions; open work stays live |
| **site inspection** | interval commands | the scheduled heavy inspection (coverage, dead code, Sonar) every N items or H hours |
| **owner walkthrough** | ready-made shift | your own objective, kept word for word, worked until quitting time or until its acceptance criteria are verified |
| **hunt** | Nightshift Hunt | composes catalog work with Guided or Automatic selection and review-first or direct execution |
| **work order** | `.nightshift/staging/work-orders.md` | a prepared job ticket — the item plus its hours, clock not running until the cut |
| **snag log** | `.nightshift/inbox/snag-log.md` | findings ledger across runs — cycle 4 never re-reports cycle 1 |
| **product research** | `.nightshift/product/product-research.md` | dated evidence about the product, users, comparable tools, and unmet needs; conclusions keep their source links |
| **opportunity map** | `.nightshift/product/opportunity-map.md` | ranked product opportunities with evidence, value, differentiation, effort, reversibility, risk, and an explicit status; its single `building` entry is the resumable current cycle |
| **parking lot** | `.nightshift/inbox/parking-lot.md` | the page of parked decisions. Each one is a file under `inbox/decisions/`, and `.nightshift/decisions.md` lists them all. A default is chosen and the run continues |
| **park, don't ask** | `toolDeny` question entries | during a shift the host's ask tool is denied with the configured message — the question is parked with a default chosen; an empty native entry allows ask-and-wait instead |
| **quality survey** | Nightshift Quality | the optional debt audit — review findings first or choose a direct run that fixes them |
| **doctor** | `/nightshift:doctor` | read-only diagnosis — facts, warnings, classified next actions; invoking it never repairs |
| **evidence catalog** | `catalogs/evidence/` and the shipped entries | what to capture for each sort of change, such as screenshots for a layout or figures for a speed-up; suggested per item in the plan room |
| **plan** | `.nightshift/staging/plans/<name>.md` | a complete punch list with its own contract, checks and items, written in the plan room and waiting its turn; Start runs the one you pick |
| **draft** | `.nightshift/staging/drafts/<slug>-<id>.md` | known work for a later shift, one file each; an **idea** is one not worked out yet |
| **decision** | `.nightshift/runs/<run>/inbox/decisions/<slug>-<id>.md` | a question only you can answer, with the default the shift chose; answered, put into a plan (**follow-up**) or put off into a draft (**later**) |
| **finding** | one bullet of the snag log | something a shift saw; open until it says what became of it |
| **priority**, **tag** | `catalogs/priorities/`, `catalogs/tags/` and the shipped entries | how urgent a decision or a draft is, and what it is about; the words are yours to change |
| **drafting table** | `.nightshift/staging/drafting-table.md` | the table of the open drafts and ideas; a line typed below its rule becomes one |
| **plan room** | `/nightshift:plan` + `.nightshift/run/plan-room` | a planning conversation reminded on each owner message that it builds nothing; its edit tools write only the plan, and the owner's `planRoom` lists block what they name; only the owner leaves it, by typing `/nightshift:plan-exit` or `/nightshift:start` or running `ns plan-exit` |
| **plan record** | `.nightshift/staging/plan-record.md` | the plan room's notebook — decisions, rejected options, open questions and where the discussion stands, so a new conversation resumes; an entry closes as captured or dropped |
| **shift lines** | `## Shift` in a plan | how that plan's own shift works: when checks run, what happens to a question, how long it lasts, the main agent and the helpers |
| **touches** | `Touches:` line of an item | the files an item changes, so items that share none can be worked side by side |
| **fallback** | `Fallback:` line of an item | who takes the item over when its helper drops out |
| **item budget** | `Budget:` sub-bullet, `shift.itemBudget` | a soft and/or hard limit in working time and/or tokens; soft tells the agent once to finish up, hard allows only wrap-up |
| **stopped item** | `- [-]` with a `Stopped:` line | an item closed at its hard budget — never ticked, closed for the gate, open work for the owner |
| **issue import** | Nightshift Import issues | copies selected GitHub issues into drafts, as quoted source; never searches, never writes back to GitHub; Hunt consumes them only in repository mode |
| **quitting time** | `.nightshift/run/deadline` | UNIX epoch seconds; past that instant the next stop attempt clocks the shift out and starts nothing new — a whistle, not an axe: it bounds the night without killing work mid-item |
| **red-tag** | stall guard | a stuck run is flagged in the shift log and held open by default; `NIGHTSHIFT_STALL_MAX=N` clocks it out after N stuck attempts instead |
| **stop-work order** | `.nightshift/STOP` | Nightshift Stop — or the platform-native terminal command that creates this file — ends the shift at the agent's next stop attempt; the site rules stay armed until it actually stops |
| **morning whistle** | `NIGHTSHIFT_NOTIFY_CMD` | optional shift-end ping (ntfy / Pushover / `say`) |
| **night watchman** | `plugins/nightshift/runtime/` | one per host and operating-system runtime — after positive death evidence it advances the process lease and resumes its recorded session; host-specific pause and close signals determine when it stands down |

---

[Follow a shift from start to finish](how-it-works.md#how-nightshift-works) · [Documentation index](README.md#documentation)
