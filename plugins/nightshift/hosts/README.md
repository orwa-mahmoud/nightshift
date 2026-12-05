# Hosts

Every hook runs as `hooks/run.sh <host> <hook>`, and every watchman as `runtime/<host>/watchman.sh`
over `runtime/shared/watchman-loop.sh`. The hook programs, the watchman loop and the library are
the same for every host; `hosts/<host>.sh` holds everything about a host that differs, and Windows
reads the same file. Adding a host is one descriptor here, its watchman adapter, its hook manifest,
and its plugin manifest.

`hosts/<host>.ps1` holds the same optional behaviours for the Windows runtime, where the host has
them. The hooks dot-source it; the module runs one behaviour of any host through
`Invoke-NSHostBehaviour`, in a scope of its own. Both sides read every descriptor once, when the
library loads, so a watchman whose install was removed under it still knows its hosts.

## Data

The library reads these as text (`ns_host_field`), so a field is one `NS_HOST_<FIELD>=` line.

| Field | Meaning |
| --- | --- |
| `NS_HOST` | The host's name, as the lease, the session record and the ownership fence know it. |
| `NS_HOST_PLUGIN_DIR` | Where the host installs plugins, under the user's home. A copy installed there answers only this host. |
| `NS_HOST_MANIFEST_DIR` | The plugin's manifest folder for this host, which carries the version. |
| `NS_HOST_TITLE` | The host's name as the owner reads it. |
| `NS_HOST_BIN` | The CLI `ns hosts` looks up on PATH. Empty means this host has no CLI to probe. |
| `NS_HOST_VERSION_ARGS` | Arguments that print the CLI's version and exit. |
| `NS_HOST_AUTH_ARGS` | Arguments that print whether the CLI is signed in and exit. Empty means the CLI cannot say, and `ns hosts` reports sign-in as unknown. |
| `NS_HOST_MODELS_ARGS` | Arguments that list model ids and exit, without spending tokens. Empty means the CLI has no such list, and `ns hosts` reports the CLI's own default only. |
| `NS_HOST_PROJECT_ENV` | Variables, in order, that name the project. Then the payload `cwd`, then the working directory. The first is the one a worker the runtime starts is given. |
| `NS_HOST_DETECT_ENV` | Variables whose presence says a command runs under this host. |
| `NS_HOST_DETECT_MASKED_BY` | Hosts whose own signals, when present, mean this host's are an alias and do not count. |
| `NS_HOST_DETECT_WINS` | `1` when this host wins a tie the installing copy does not settle. |
| `NS_HOST_INPUT_ENV` | Variables that carry the payload when stdin is empty and no argument was passed. |
| `NS_HOST_TRANSCRIPT_ENV` | Variables that carry the transcript path when the payload has none. |
| `NS_HOST_IN_SESSION`, `NS_HOST_IN_TRANSCRIPT`, `NS_HOST_IN_TOOL`, `NS_HOST_IN_COMMAND`, `NS_HOST_IN_CWD`, `NS_HOST_IN_FILEPATH`, `NS_HOST_IN_PROMPT`, `NS_HOST_IN_STOP_STATUS`, `NS_HOST_IN_TOOL_INPUT` | jq paths for the payload fields whose place differs by host. `a // b` tries `a`, then `b`. Without jq the plain keys are read with sed. |
| `NS_HOST_SHELL_TOOLS` | Tools that run shell commands: their command text meets every command guard. |
| `NS_HOST_WRITE_TOOLS` | Tools whose payload names the files they write. |
| `NS_HOST_QUESTION_TOOLS` | The host's question tools. Each reads its own required `toolDeny` entry. |
| `NS_HOST_UNFENCED_QUESTIONS` | What Start says when the host asks through a tool no hook sees, so the deny cannot be enforced. |
| `NS_HOST_OWNER_PING` | The tool that reaches the owner's phone and whose reply returns to the session, for `askOwner`. Unset means the host has none and decisions are parked. |
| `NS_HOST_BINDING_TOOLS` | Tools whose first call may claim an unbound shift for the conversation. |
| `NS_HOST_DENY`, `NS_HOST_BLOCK`, `NS_HOST_PROMPT_BLOCK` | Reply templates for a refused tool, a held stop, and a prompt turned back. `@R@` is replaced by the reason as a JSON string. Empty means the host has no such reply. |
| `NS_HOST_RELEASE` | What a permitted stop prints. Empty means silence. |
| `NS_HOST_CONTEXT`, `NS_HOST_CONTEXT_EVENTS` | The template that hands the model extra context, with `@EVENT@` for the event name, and the events that carry it. |
| `NS_HOST_SILENT_EVENTS` | Space-separated events whose hook output this host ignores. The pulse for one of them returns once the payload is read and finishes with its streams closed. |
| `NS_HOST_OWNER_END_REASONS`, `NS_HOST_END_REASON_DEFAULT` | Session-end reasons that are the owner's hand on the door (`*` for every reason), and the reason a payload without one reports. |
| `NS_HOST_VOUCHES_ANCESTRY` | `1` when the hook's process ancestry identifies the interactive conversation, so its pid and start time are recorded. |
| `NS_HOST_USAGE_SOURCE` | `transcript` when token use is read from the transcript the payload names, `payload` when it rides on the payload itself. |
| `NS_HOST_USAGE_OVERLAP` | What is already counted inside what in the host's token figures, said once in the receipts. |
| `NS_HOST_SCOPE_ENV`, `NS_HOST_SCOPE_FROM_ARGS` | Where the session's launch scope is read: variables the host sets with it, or the ancestor process arguments when one of the listed variables is set. |
| `NS_HOST_LAUNCH_SCOPES` | The recorded scopes a revival may name on the host's command line. |
| `NS_HOST_UNRECORDED_SCOPE` | What Start says when the host records no launch scope at all, so inheriting one cannot work. |
| `NS_HOST_SCHEDULE_AGENT` | The headless command a scheduled entry runs. Empty means the host has no scheduled entry. |
| `NS_HOST_CLI_WORKER` | `1` when a dead IDE session is handed to a CLI worker with a conversation id of its own (`.shift-worker`). |
| `NS_HOST_ADOPTS_LEASE_FROM` | A host whose hooks also run in this host's conversations; its lease is taken over for the conversation the record names. |
| `NS_HOST_HOOKS_TRUST` | What the watchman tells the owner when this host has been working and no Nightshift hook has run. |

## Optional functions

A host defines only the behaviours it has. The caller runs each one when the descriptor defines
it, and otherwise does nothing.

| Function (`.sh` / `.ps1`) | Called by | Meaning |
| --- | --- | --- |
| `host_stands_down <ns> <transcript>` / `Test-NSHostStandsDown` | hardhat, gate, pulse | This copy runs inside another host's conversation, whose own copy owns the surface. |
| `host_session_host <transcript>` / `Get-NSHostSessionHost` | hardhat, gate | The host name recorded when a conversation claims the shift. |
| `host_stop_at_limit <transcript>` / `Test-NSHostStopAtLimit` | gate | The host ends the turn at a usage limit whatever the gate answers, so the stop is released. |
| `host_stop_released <stop-status>` | gate | The stop is the owner's interrupt: release without reinjecting or clocking out. |
| `host_stale_origin <ns> <sid>`, `host_stale_origin_message <ns> <project>`, `host_prompt_allowed_at_stale_origin <prompt>` | hardhat, gate, prompt-submit | The conversation the shift has moved away from, and the pointer to where it went. |
| `host_session_end_owner <ns> <sid> <session-file>` / `Test-NSHostSessionEndOwner` | session-end | Whose session end counts, in place of the recorded conversation and the lease. |
| `host_after_pulse <ns> <raw-payload>` / `Invoke-NSHostAfterPulse` | pulse | Anything the host records after each pulse. |
| `host_usage_read <ns> <sid> <source>` / `Read-NSHostUsage` | pulse | Take the session's token reading from the transcript or payload and record it. |
| `host_worker_usage <ns> <log>` / `Add-NSHostWorkerUsage` | worker end | Read a finished CLI worker's stream and record its model and tokens. |
| `host_current_install <home>` / `Find-NSHostInstall` | watchman upgrade check, Doctor | The install of Nightshift the host itself records. |
| `host_check_permissions` / `Get-NSHostPermissionsVerdicts` | Start | What a headless worker or revival of this host will be allowed to do. |
| `host_check_identity <sid>` / `Get-NSHostIdentityVerdicts` | Start | Whether the recorded conversation can be resumed as it is. |
| `host_doctor_identity <sid>` / `Get-NSHostDoctorIdentity` | Doctor | The same, as Doctor's facts and actions. |
| `host_owner_ping_gaps <project>` / `Get-NSHostOwnerPingGaps` | Start's preflight, Doctor | What the host's own settings do not show for `askOwner`, one sentence per line. Reads only. |
| `host_schedule_check <project> <home> <agent>` / `Get-NSHostScheduleCheck` | schedule preflight | What a headless scheduled run of this host needs, checked. |

On Windows, the Start and Doctor checks return their lines (`ok …`, `warn …`, `refuse …`,
`repair …`; `fact …`, `warn …`, `act <level> …`) and the script writes them.

## Watchman adapter

`runtime/<host>/watchman.sh` defines what the watchman loop needs from the host and sources
`runtime/shared/watchman-loop.sh`, whose header lists the contract: how the host shows life, how a
revival and a clock-out are spawned, and what the owner is told. The path stays per host because a
running watchman of an earlier version re-runs the adapter at that path after an update.
