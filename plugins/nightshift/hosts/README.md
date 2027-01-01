# Hosts

Every hook runs as `hooks/run.sh <host> <hook>` (on native Windows, `runtime/windows/ns.ps1 hook
<host> <hook>`), and every watchman as `ns watchman --host <host>`; both run in the Nightshift core.
The hook programs and the watchman loop are the same for every host. `hosts/<host>.conf` holds the
data that differs by host, and the core's host adapters
(`core/crates/nightshift-application/src/host/host_adapter.rs`, and the watchman's in
`core/crates/nightshift-application/src/watchman/`) hold the behaviour that differs. The core
compiles every descriptor in and registers it with its adapter, so a watchman whose install was
removed under it still knows its hosts. Adding a host is one descriptor here, its host and watchman
adapters, their registration, its hook manifest, and its plugin manifest; the contributor guide
has the steps and the checks.

## Data

The core reads these as text, never runs them, so a field is one `NS_HOST_<FIELD>=` line.

| Field | Meaning |
| --- | --- |
| `NS_HOST` | The host's name, as the lease, the session record and the ownership fence know it. |
| `NS_HOST_PLUGIN_DIR` | Where the host installs plugins, under the user's home. A copy installed there answers only this host. |
| `NS_HOST_SESSION_LOADER` | The CLI flag that loads a plugin folder for one session, followed by the folder. A headless launch on a host with no Nightshift copy installed passes it with the launching copy's folder. Empty means the host has none, and such a launch is refused until the plugin is installed. |
| `NS_HOST_MANIFEST_DIR` | The plugin's manifest folder for this host, which carries the version. |
| `NS_HOST_TITLE` | The host's name as the owner reads it. |
| `NS_HOST_SKILL_PREFIX` | What a person types before a Nightshift skill's name in this host, as its messages spell it. |
| `NS_HOST_BIN` | The CLI `ns hosts` looks up on PATH. Empty means this host has no CLI to probe. |
| `NS_HOST_BIN_HELP` | Words the CLI prints for `--help` when the program is this host's. Empty means any program of `NS_HOST_BIN` is taken. When set, a program of that name that does not print them is passed over, and each alias and every later place on PATH is tried. |
| `NS_HOST_VERSION_ARGS` | Arguments that print the CLI's version and exit. |
| `NS_HOST_AUTH_ARGS` | Arguments that print whether the CLI is signed in and exit. Empty means the CLI cannot say, and `ns hosts` reports sign-in as unknown. |
| `NS_HOST_LOGIN_ARGS` | Arguments that sign the CLI in: they open the browser, and end once the person is done there. The app runs them when the person presses Sign in, and shows the command. Empty means the CLI has no such command. |
| `NS_HOST_MODELS_ARGS` | Arguments that list model ids and exit, without spending tokens. Empty means the CLI has no such list, and `ns hosts` reports the CLI's own default only. |
| `NS_HOST_BIN_ALIASES` | Other names the same CLI is installed under. Looked up on PATH when `NS_HOST_BIN` is missing or is not this CLI. A command that starts with one takes the worker's model, effort and tool flags too. |
| `NS_HOST_MODEL_FLAG`, `NS_HOST_EFFORT_FLAG` | How the CLI spells a model and an effort: `--model` and `--effort` when unset. An effort flag in two words is a flag and the prefix its value is joined to (`-c model_reasoning_effort=`). |
| `NS_HOST_EFFORT_IN_MODEL` | `1` when the CLI has no effort flag and a level is part of the model id it lists. |
| `NS_HOST_PROVIDER` | Who the CLI's own sign-in reaches. Empty means nothing says, and the provider is reported as unknown. |
| `NS_HOST_KEY_ENV` | The variable the CLI reads an API key from. Empty means the host takes no key. |
| `NS_HOST_GUIDE_URL` | The host's own install and sign-in steps. |
| `NS_HOST_PLUGIN_INSTALL`, `NS_HOST_PLUGIN_UPDATE` | The CLI's own arguments that install and update the plugin, each command separated by ` ; `, with `@SOURCE@` for the marketplace source and `@ID@` for the plugin's id. Empty means only the host's own app can. |
| `NS_HOST_PLUGIN_INSTALL_STEPS`, `NS_HOST_PLUGIN_UPDATE_STEPS` | What Doctor tells a person to do where the host's CLI has no such command. |
| `NS_HOST_OPEN_CONVERSATION` | How a person opens one of the host's conversations: its CLI's command first, then any link, separated by ` ; `, with `@ID@` for the conversation's id and `@WORKSPACE@` for the project's folder. The watchman names them in the shift log, `ns conversation` prints them for a conversation's short label, and a shared record holds that command in their place. Empty means the host has no way. |
| `NS_HOST_CHAT_COMPACT` | How a conversation with the app is compacted when the person asks: `request` when the host's connector has a request for it, or the message the host reads as that request, such as a slash command. Empty means the host has no way to compact on request. |
| `NS_HOST_CHAT_FORK` | How the host carries a conversation on from an earlier message: `turn` when its connector forks the conversation through an earlier turn. Empty means a new conversation is started and told what was said up to that point. |
| `NS_HOST_SKILL_DIRS` | Folders, under the user's home, that the host reads skills from: the person's own and those of its plugins. The app offers the skills in them to import. A folder that is not there is passed over. |
| `NS_HOST_TOLD_COMPANY`, `NS_HOST_TOLD_PERSON` | The instruction files a company sets for everybody, and the person's own, by full path. In these and in `NS_HOST_MEMORIES`, `@SETTINGS@` stands for the host's settings folder and `@HOME@` for the user's home. Files are separated by `\|`; of the ones joined by ` > `, the host reads the first that is there. A folder stands for the Markdown files in it, and one whose header names `paths` or `globs` is given only once the agent works on such files. |
| `NS_HOST_TOLD_FOLDER`, `NS_HOST_TOLD_ABOVE` | The instruction files the host reads in the folder a conversation works in, and how far above it it also looks: `all` for every folder above, `repository` up to the repository's top. |
| `NS_HOST_TOLD_INSTEAD` | The files it reads in those folders when none of `NS_HOST_TOLD_FOLDER` is in any of them. |
| `NS_HOST_TOLD_IMPORTS` | `1` when a file of these takes in another by `@path`. |
| `NS_HOST_TOLD_SKILLS` | The folders of a project it reads skills from. |
| `NS_HOST_SKILLS_SYNCED` | The folders under the home folder where it keeps skills synced from an account, which a sync writes over. |
| `NS_HOST_MEMORIES`, `NS_HOST_MEMORY_INDEX` | The folders of the memories the agent saves by itself, `*` standing for one folder's name, and the file in each that every conversation is given. |
| `NS_HOST_MEMORIES_BY_HAND` | `1` when a person may change those files by hand. Empty when the host's guide advises against it. |
| `NS_HOST_TOKEN_CHARACTERS` | About how many characters of English text one of its tokens holds, to say how much room a text takes. |
| `NS_HOST_CHAT_IMAGES` | The media types a conversation with the app takes as images, separated by spaces. Empty means it takes no image; one still goes by its path when the host reads paths. |
| `NS_HOST_CHAT_IMAGE_BYTES` | The largest image the host takes, counted as the base64 text that carries it. A larger one goes by its path. Empty means the host states no limit. |
| `NS_HOST_CHAT_IMAGE_BY` | How an image goes: `data` inside the message, or `path` for a host that reads the image from its path. A host whose protocol says, when a conversation opens, whether its prompts take images is held to that answer. |
| `NS_HOST_CHAT_FILES` | How the agent reaches a file attached to a message: `path` when it reads files on the computer that runs the app. Empty means it cannot, and a file that cannot go as an image is refused with the reason. |
| `NS_HOST_CHAT_SKILLS` | `1` when a conversation with the app loads the skills of the installed plugin. Empty means it does not, and its instructions name the folder of the installed copy's skills. |
| `NS_HOST_CHAT_EFFORT` | How a conversation with the app takes an effort: `native` when the host's connector passes the level on its own, `model` when the level is part of the model id. Empty means a conversation has no separate effort. |
| `NS_HOST_PROJECT_ENV` | Variables, in order, that name the project. Then the payload `cwd`, then the working directory. The first is the one a worker the runtime starts is given. |
| `NS_HOST_SESSION_ENV` | Variables that name the conversation a command runs in. |
| `NS_HOST_ACCOUNT_ENV`, `NS_HOST_SETTINGS_DIR` | The variable the host takes its settings folder from, sign-in included, and that folder under the user's home when the variable is not set. Each account a person adds gets a settings folder of its own through it. An empty variable means one sign-in for the whole computer, and the host takes no second account. |
| `NS_HOST_KEEPS_SIGN_IN_ENV` | Variables that make the host keep its own sign-in over an API key. A launch on a key starts with them empty. |
| `NS_HOST_LEGACY_DEFAULT` | `1` on the one host that records written before hosts were named belong to. |
| `NS_HOST_DETECT_ENV` | Variables whose presence says a command runs under this host. |
| `NS_HOST_AGENT_SHELL_ENV` | Variables set in a command an agent of this host runs. A command that carries one is never taken for one a person typed in a terminal. |
| `NS_HOST_APPLICATIONS` | The host's applications, by the names their programs carry, separated by spaces. What runs as a part of one belongs to the host's agents. |
| `NS_HOST_SERVES` | Words that make the CLI answer other programs, such as `app-server`, instead of holding a conversation of its own. Below one of the host's applications it is a part of it. Empty means it has none. |
| `NS_HOST_DETECT_MASKED_BY` | Hosts whose own signals, when present, mean this host's are an alias and do not count. |
| `NS_HOST_DETECT_WINS` | `1` when this host wins a tie the installing copy does not settle. |
| `NS_HOST_INPUT_ENV` | Variables that carry the payload when stdin is empty and no argument was passed. |
| `NS_HOST_TRANSCRIPT_ENV` | Variables that carry the transcript path when the payload has none. |
| `NS_HOST_IN_SESSION`, `NS_HOST_IN_TRANSCRIPT`, `NS_HOST_IN_TOOL`, `NS_HOST_IN_COMMAND`, `NS_HOST_IN_CWD`, `NS_HOST_IN_FILEPATH`, `NS_HOST_IN_PROMPT`, `NS_HOST_IN_STOP_STATUS`, `NS_HOST_IN_IDLE`, `NS_HOST_IN_TOOL_INPUT` | Paths to the payload fields whose place differs by host. `a // b` tries `a`, then `b`. |
| `NS_HOST_PROMPT_REPEATS` | `1` for a host whose prompt hook runs before every model call with the person's last message, so the same words are one message. Empty for a host that runs it once for each message. |
| `NS_HOST_SHELL_TOOLS` | Tools that run shell commands: their command text meets every command guard. |
| `NS_HOST_TOOLS_NEEDED` | The tools Nightshift keeps for a worker on a host that can select tools, because the worker cannot run without them, separated by spaces. A list in `agents.toolSelection` misses one only when the list can name it: on a host with `NS_HOST_TOOL_FAMILIES`, only a needed tool that is one of those families. Empty means none; a host that cannot select tools leaves it empty. |
| `NS_HOST_TOOLS_FLAG` | The flag that gives a worker the built-in tools `agents.toolSelection` lists, the names joined by commas right after it as one argument; the worker's MCP tools stay. Empty, with no `NS_HOST_TOOL_FAMILIES`, means the CLI takes no list of tools. |
| `NS_HOST_TOOL_FAMILIES` | For a CLI that switches its tools off by family: the families a list in `agents.toolSelection` names, separated by spaces. A tool no family names, such as the shell or file edits, stays. |
| `NS_HOST_RESUME_SUBCOMMAND` | The words after the CLI's name that resume a recorded conversation, separated by spaces: a launch whose words hold them in this order before any `--`, with any other words before or between them, is a resumed one, which takes each `NS_HOST_TOOL_OFF_ON_RESUME_<family>`. Empty means none. |
| `NS_HOST_TOOL_OFF_<family>`, `NS_HOST_TOOL_OFF_ON_RESUME_<family>` | The arguments that switch `<family>` off, split on blanks: on a fresh launch, and on a resumed one where they differ. Each is an option, then the value it takes as the next word, if any. An option whose value sets a key, `<key>=<value>`, is left out when the owner's passthrough arguments give the same option, in its short or long form, a value on the same key, with or without blanks around it: the owner's own setting decides that key. |
| `NS_HOST_TOOL_ON_<family>` | The owner's own arguments that turn `<family>` on, split on blanks: each an option and the value it takes, if any. When the owner's passthrough arguments set one of them, written this way, with `=` before the value, with a short option's value straight after its letter, with the option's long form, or with blanks around the key a value sets and around what it sets it to, the family's switch-off arguments are left out. Apart from a setting of the same key, as `NS_HOST_TOOL_OFF_<family>` says, an owner's argument that turns the family off never leaves them out. Absent means no argument does. |
| `NS_HOST_OPTION_ALIASES` | The CLI's long options that spell one of its short options, each as `<long>=<short>`, separated by spaces. In the owner's passthrough arguments, each is read as its short option. Empty means none. |
| `NS_HOST_IN_CALL`, `NS_HOST_IN_EVENT`, `NS_HOST_IN_OUTPUT`, `NS_HOST_IN_ERROR_OUTPUT`, `NS_HOST_IN_INTERRUPTED`, `NS_HOST_IN_EXIT` | Paths in a post-tool payload: the host's id for the call, the event's name, what the command printed, its error output, whether it was interrupted, and an exit status given as a field. Empty where the host reports none. |
| `NS_HOST_FAILED_EVENTS`, `NS_HOST_SUCCESS_EVENTS` | The post-tool events that mean the call failed, and that mean it succeeded. A host whose one event fires for any ended command names neither; a command whose result it does not report is recorded as unknown. |
| `NS_HOST_READ_TOOLS`, `NS_HOST_IN_DURATION` | For the loop guard: the tools that only read, which neither count nor end a streak of identical failures, and the path in a post-tool payload to how long the call took, in milliseconds. Empty where the host reports none; Doctor names what the guard then cannot see. |
| `NS_HOST_ASK_ARGS` | What the CLI takes to answer one request and exit, with `@PROMPT@` where the request goes. The app tries an agent with it, and its first word tells an agent at work from one a person opened. Empty for a CLI that cannot. |
| `NS_HOST_ASK_ALIASES` | Its other verbs that answer and exit, separated by spaces. Empty or absent when there is none. |
| `NS_HOST_ASK_READ_ARGS`, `NS_HOST_ASK_JSON_ARGS` | The options that keep such a request to reading, and that print its answer and its tokens as one JSON result. Empty for a CLI without them. |
| `NS_HOST_PROMPT_LIMIT` | The longest prompt the CLI takes on its standard input, in characters. A longer one is refused before a launch. Empty means the host states no limit. |
| `NS_HOST_UNTRUSTED_WORDS`, `NS_HOST_TRUST_FLAG` | The words the CLI refuses a launch with in a folder the person has not trusted yet, and the flag that trusts it. The app passes the flag only when the person says so. Empty for a CLI that asks no such thing. |
| `NS_HOST_TERMINAL_ERRORS`, `NS_HOST_RESULT_ERROR`, `NS_HOST_RESULT_TURNS`, `NS_HOST_RESULT_TOKENS`, `NS_HOST_RESULT_MS` | How a launch of the CLI ended, for moving a shift's coordinator along its fallback: the words in its output that mean an error trying again cannot fix (separated by `\|`), and the paths in its last JSON result line to whether it failed, its turns, its tokens (several paths are added up) and its run time in milliseconds. Empty where the CLI reports none; a figure not reported is unknown, never zero. |
| `NS_HOST_WRITE_TOOLS` | Tools whose payload names the files they write. |
| `NS_HOST_QUESTION_TOOLS` | The host's question tools. Each reads its own required `toolDeny` entry. |
| `NS_HOST_UNFENCED_QUESTIONS` | What Start says when the host asks through a tool no hook sees, so the deny cannot be enforced. |
| `NS_HOST_OWNER_PING` | The tool that reaches the owner's phone and whose reply returns to the session, for `askOwner`. Unset means the host has none and decisions are parked. |
| `NS_HOST_BINDING_TOOLS` | Tools whose first call may claim an unbound shift for the conversation. |
| `NS_HOST_DENY`, `NS_HOST_BLOCK`, `NS_HOST_PROMPT_BLOCK` | Reply templates for a refused tool, a held stop, and a prompt turned back. `@R@` is replaced by the reason as a JSON string. Empty means the host has no such reply. |
| `NS_HOST_RELEASE` | What a permitted stop prints. Empty means silence. |
| `NS_HOST_CONTEXT`, `NS_HOST_CONTEXT_EVENTS` | The template that hands the model extra context, with `@EVENT@` for the event name, and the events that carry it. |
| `NS_HOST_CORE_NOTICE` | The reply to the `core-check` hook, which runs as a session starts, when the core is not installed. The launcher reads it, since no core is there to. `@TEXT@` is replaced by `runtime/core-missing.txt`, so it sits inside a JSON string. |
| `NS_HOST_TELLS_COMPACTION` | `1` when a hook tells that this host shortened a conversation: a session start of the source `compact`, or the `pre-compact` hook. Empty means none does, and `ns punch-list` prints the contract and the gates with each item. |
| `NS_HOST_SILENT_EVENTS` | Space-separated events whose hook output this host ignores. The pulse for one of them returns once the payload is read and finishes with its streams closed. |
| `NS_HOST_OWNER_END_REASONS`, `NS_HOST_END_REASON_DEFAULT` | Session-end reasons that are the owner's hand on the door (`*` for every reason), and the reason a payload without one reports. |
| `NS_HOST_END_REASONS_WITHOUT_STOP` | Session-end reasons before which the host runs no stop hook: a shift with every item ticked is clocked out then. Left out where a stop hook always runs. |
| `NS_HOST_VOUCHES_ANCESTRY` | `1` when the hook's process ancestry identifies the interactive conversation, so its pid and start time are recorded. |
| `NS_HOST_SUBAGENTS` | `1` when a subagent of the Coordinator's own conversation can work an item, with `ns start-agent --subagent`. It promises a hook when a subagent stops, and a record of its own whose end the core can read. Left out where the host has neither. |
| `NS_HOST_IN_STARTED`, `NS_HOST_IN_GOES_ON` | For a host with `NS_HOST_SUBAGENTS`: the paths in a post-tool payload to the id of a subagent the call started, and to whether it goes on working after the call. The Coordinator is then told how to put it on its item. |
| `NS_HOST_USAGE_SOURCE` | `transcript` when token use is read from the transcript the payload names, `payload` when it rides on the payload itself. |
| `NS_HOST_USAGE_OVERLAP` | What is already counted inside what in the host's token figures, said once in the receipts. |
| `NS_HOST_SCOPE_ENV`, `NS_HOST_SCOPE_FROM_ARGS` | Where the session's launch scope is read: variables the host sets with it, or the ancestor process arguments when one of the listed variables is set. |
| `NS_HOST_LAUNCH_SCOPES` | The recorded scopes a revival may name on the host's command line. |
| `NS_HOST_UNRECORDED_SCOPE` | What Start says when the host records no launch scope at all, so inheriting one cannot work. |
| `NS_HOST_SANDBOX_ENV`, `NS_HOST_SANDBOXED_WATCHMAN` | Variables set in a command the host's sandbox holds, and what Start says of a watchman started there, which cannot start the host's CLI again. The shift's next hook, which the host runs outside its sandbox, starts one there in its place. A command inside the sandbox says of a process it cannot see that it cannot be checked, not that it is gone. Left out where the host has no such sandbox. |
| `NS_HOST_GIT_CLOSED` | What Start tells the person when the host's sandbox keeps the project's git folder from being written. Left out where the host has no such sandbox. |
| `NS_HOST_SCHEDULE_AGENT` | The headless command a scheduled entry runs. Empty means the host has no scheduled entry. |
| `NS_HOST_SCHEDULE_AGENT_FULL` | The scheduled entry's command with full access, for `schedule.codexAccess` `full`. Empty means the host has one access only. |
| `NS_HOST_SCHEDULE_ACCESS_NOTE` | What `ns schedule` tells the owner of an entry that runs with the narrower access. `schedule.accessNote` in `rules.json` replaces it. |
| `NS_HOST_CLI_WORKER` | `1` when a dead IDE session is handed to a CLI worker with a conversation id of its own (`.shift-worker`). |
| `NS_HOST_ADOPTS_LEASE_FROM` | A host whose hooks also run in this host's conversations; its lease is taken over for the conversation the record names. |
| `NS_HOST_HOOKS_TRUST` | What the watchman tells the owner when this host has been working and no Nightshift hook has run. |
| `NS_HOST_HOOK_SECONDS` | Seconds the host waits for a hook. A copy waiting on another copy's claim answers itself before this limit. Left out where the host states none. |

## Host adapters

A host implements only the behaviours it has; every other one keeps the adapter's default, which
does nothing.

| Behaviour | Called by | Meaning |
| --- | --- | --- |
| `stands_down` | hardhat, gate, pulse | This copy runs inside another host's conversation, whose own copy owns the surface. |
| `session_host` | hardhat, gate | The host name recorded when a conversation claims the shift. |
| `limit_turn_ended` | gate | The host ends the turn at a usage limit whatever the gate answers, so the stop is released. |
| `stop_released` | gate | The stop is the owner's interrupt: release without reinjecting or clocking out. |
| `stale_origin`, `stale_origin_message`, `prompt_allowed_at_stale_origin` | hardhat, gate, prompt-submit | The conversation the shift has moved away from, and the pointer to where it went. |
| `session_end_owner` | session-end | Whose session end counts, in place of the recorded conversation and the lease. |
| `after_pulse` | pulse | Anything the host records after each pulse. |
| `read_usage` | pulse | Take the session's token reading from the transcript or payload and record it. |
| `worker_usage` | worker end | Read a finished CLI worker's stream and record its model and tokens. |
| `schedule_check` | schedule preflight | What a headless scheduled run of this host needs, checked. |
| `install_places` | `ns hosts`, the app, a worker launch | Where the host keeps its Nightshift copies, best first, and whether its record of them could be read. |
| `hooks` | the app | Whether the host runs a copy's hooks, from the host's own record for that copy. |
| `list_models` | `ns hosts`, the app | The models the CLI lists for a connection's environment, without spending tokens. The descriptor's `MODELS_ARGS` is the default. |
| `record_of`, `heard` | the app | The host's own record of a conversation, and what it says the agent was given: its instruction files, its skills and what Nightshift's hooks told it. |
| `worker_command` | Start, a helper, a revival | The command line of a headless worker at a launch scope. None means the host has no headless launch there. |
| `limit_reset` | the watchman | When the usage limit a record shows resets. |
| `permissions` | Start, Doctor | The note on what a headless worker or revival may do. |

What Start and Doctor check per host, what a headless worker or a revival will be allowed to do and
whether the owner's phone channel can carry a reply back, is in
`core/crates/nightshift-application/src/host/host_checks.rs`.

## Watchman adapter

`core/crates/nightshift-application/src/watchman/<host>.rs` defines what the watchman loop needs from the host: how the
host shows life, how a revival and a clock-out are spawned, and what the owner is told.
