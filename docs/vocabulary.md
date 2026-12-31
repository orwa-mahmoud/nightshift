# Vocabulary

The people, the working files and the terms you will see during a shift. Who writes each file under
`.nightshift/`, whether it can be rebuilt, and when it changes or is filed is in the
[state map](../plugins/nightshift/skills/nightshift/references/shift/state-map.md#every-file-and-who-writes-it).

## Who works

| Term | Meaning |
|---|---|
| **shift** | the work you plan, start, pause, stop, file and read: a punch list worked to completion |
| **agents** | any mix of the roles below; one is named by its role and item, such as "the Reviewer of item ab12" |
| **Coordinator** | directs the shift, hands out items, merges and ticks them; it can do the whole shift alone |
| **Builder** | builds one item, or one candidate of a competition, in a worktree of its own |
| **Reviewer** | reads finished work in place, before it is merged, and gives a verdict |
| **Judge** | compares the candidates of a competition, in place, and votes |
| **character** | your own instructions and skills for an agent, whatever its role; [Characters and skills](characters.md#characters-and-skills) |
| **competition** | several solutions for one item and the choice of the best; an ordinary item has none |
| **candidate** | one solution of a competition; it keeps its number when its Builder is started again |

## Files and mechanisms

`<shift>` is the name of the shift's folder. [A shift from plan to archive](shift-lifecycle.md#a-shift-from-plan-to-archive)
follows that folder.

| Term | File / mechanism | Meaning |
|---|---|---|
| **punch list** | `contract.md`, `gates.md` and `items/` in `.nightshift/shifts/<shift>/` | the approved work: the shift's own contract, the checks it must pass, and one file for each item with its box |
| **state workspace** | `.nightshift/` | the folder that holds the shifts, the rules and the project's records; may sit beside or above the work target |
| **storage location** | `.nightshift/`, or [the folder you chose](setup.md#keep-the-records-in-another-folder) | the folder a project's shifts, rules and records are in; its name and place are yours to set |
| **work target** | `.nightshift/runtime/work-target` | where the work happens: a Git repository in repository mode, the chosen repositories in workspace mode, a persistent folder without Git in artifact mode |
| **work mode** | `.nightshift/runtime/work-mode` | `repository`, `workspace` or `artifact`; a folder without Git needs Setup to record its mode |
| **clock-out gate** | Stop hook + `.shift-armed` | the bound session can't clock out while the armed shift has an open item, or a receipt or the diagram your rules ask for is missing |
| **hardhat** | PreToolUse hook | mandatory safety equipment — your forbidden commands, protected dirs, secret patterns, and expected commit identity; denied, not discouraged |
| **process lease** | `.nightshift/shifts/<shift>/runtime/.shift-lease` | transient ownership of the active shift process — each watchman recovery advances its generation, admitting the recovered session and fencing stale processes on the same conversation without locking other tabs |
| **item gate** | project verification commands | checks run at the selected cadence: per item, final, custom, or none; a check that runs must pass |
| **receipt** | `.nightshift/shifts/<shift>/receipts/` | one file per item, written by the agent, plus the index and the morning receipt the runtime writes: progress, results, verification, outputs, and measured usage and duration |
| **archive** | one folder per shift, `.nightshift/archive/<name>/`; `archive.root` and `archive.layout` move and name it | where a finished shift's whole folder is filed; open decisions, findings and unfinished items go to the project first |
| **paused** | a stopped shift with items left | its folder stays whole and Start resumes it in place |
| **site inspection** | interval commands | the scheduled heavy inspection (coverage, dead code, Sonar) every N items or H hours |
| **owner walkthrough** | ready-made shift | your own objective, kept word for word, worked until quitting time or until its acceptance criteria are verified |
| **hunt** | Nightshift Hunt | composes catalog work with Guided or Automatic selection and review-first or direct execution |
| **work order** | `.nightshift/staging/work-orders.md` | a prepared job ticket — the item plus its hours, clock not running until the cut |
| **snag log** | `.nightshift/shifts/<shift>/inbox/snag-log.md`, and `.nightshift/inbox/snag-log.md` for the project | the page of the shift's findings, and of those filed shifts left open. Each one is a file under `inbox/snags/`. Cycle 4 never re-reports cycle 1 |
| **product research** | `.nightshift/product/product-research.md` | dated evidence about the product, users, comparable tools, and unmet needs; conclusions keep their source links |
| **opportunity map** | `.nightshift/product/opportunity-map.md` | ranked product opportunities with evidence, value, differentiation, effort, reversibility, risk, and an explicit status; its single `building` entry is the resumable current cycle |
| **parking lot** | `.nightshift/shifts/<shift>/inbox/parking-lot.md` | the page of the shift's parked decisions. Each one is a file under `inbox/decisions/`, and `.nightshift/decisions.md` lists them all. A default is chosen and the shift goes on |
| **park, don't ask** | `toolDeny` question entries | during a shift the host's ask tool is denied with the configured message — the question is parked with a default chosen; an empty native entry allows ask-and-wait instead |
| **quality survey** | Nightshift Quality | the optional debt audit — review findings first, or have them fixed directly |
| **doctor** | `/nightshift:doctor` | read-only diagnosis — facts, warnings, classified next actions; invoking it never repairs |
| **evidence catalog** | `catalogs/evidence/` and the shipped entries | what to capture for each sort of change, such as screenshots for a layout or figures for a speed-up; suggested per item in the plan room |
| **plan** | `.nightshift/plans/<name>/` | a complete punch list with its own contract, checks and items, written in the plan room and waiting its turn, in a folder with its record and discussion; Start turns the one you pick into a shift |
| **draft** | `.nightshift/staging/drafts/<slug>-<id>.md` | known work for a later shift, one file each; an **idea** is one not worked out yet |
| **decision** | `.nightshift/shifts/<shift>/inbox/decisions/<slug>-<id>.md` | a question only you can answer, with the default the shift chose; answered, put into a plan (**follow-up**) or put off into a draft (**later**). The record says whether you decided or the agent did, and names the agent by its program and model |
| **finding** | `.nightshift/shifts/<shift>/inbox/snags/<title>-<id>.md` | something a shift saw; open until it says what became of it |
| **priority**, **tag** | `catalogs/priorities/`, `catalogs/tags/` and the shipped entries | how urgent a decision or a draft is, and what it is about; the words are yours to change |
| **drafting table** | `.nightshift/staging/drafting-table.md` | the table of the open drafts and ideas; a line typed below its rule becomes one |
| **plan room** | `/nightshift:plan` + `.nightshift/runtime/plan-room` | a planning conversation, each with a room of its own, reminded on each owner message that it builds nothing; its edit tools write only the plan, and the owner's `planRoom` lists block what they name; only the owner leaves it, by typing `/nightshift:plan-exit` or `/nightshift:start` or running `ns plan-exit` |
| **planning discussion** | `.nightshift/plans/<name>/discussion.md` | the plan room's notebook — decisions, rejected options, open questions and where the discussion stands, so a new conversation resumes; an entry closes as captured or dropped |
| **plan record** | `.nightshift/plans/<name>/plan-record.md` | who proposed, approved, started and reviewed the plan, and at which revision |
| **contract** | `contract.md` of a plan or shift | your own rules for the work, as free text; no heading in it changes what Nightshift does |
| **gates** | `gates.md` of a plan or shift | the checks the work must pass: commands, plain words, or a command for one repository |
| **plan settings** | `rules.json` of a plan or shift | how that shift works: when checks run, what happens to a question, how long it lasts, the Coordinator and the Builders |
| **touches** | `Touches:` line of an item | the files an item changes, so items that share none can be worked side by side |
| **fallback** | `Fallback:` line of an item | who takes the item over when its Builder drops out |
| **item budget** | `Budget:` sub-bullet, `shift.itemBudget` | a soft and/or hard limit in working time and/or tokens (new input and output, without cached text); soft tells the agent once to finish up, hard allows only wrap-up |
| **stopped item** | `- [-]` with a `Stopped:` line | an item closed at its hard budget — never ticked, closed for the gate, open work for the owner |
| **issue import** | Nightshift Import issues | copies selected GitHub issues into drafts, as quoted source; never searches, never writes back to GitHub; Hunt consumes them only in repository mode |
| **quitting time** | `.nightshift/shifts/<shift>/runtime/deadline` | UNIX epoch seconds; past that instant the next stop attempt clocks the shift out and starts nothing new — a whistle, not an axe: it bounds the night without killing work mid-item |
| **red-tag** | stall guard | a stuck shift is flagged in its log and held open by default; `NIGHTSHIFT_STALL_MAX=N` clocks it out after N stuck attempts instead |
| **stop-work order** | `.nightshift/shifts/<shift>/STOP` | Nightshift Stop — or the platform-native terminal command that creates this file — lets the running command finish, starts nothing new and pauses the shift once every agent has left; the rules stay armed until then |
| **morning whistle** | `NIGHTSHIFT_NOTIFY_CMD` | optional shift-end ping (ntfy / Pushover / `say`) |
| **night watchman** | `plugins/nightshift/runtime/` | one per host and operating-system runtime — after positive death evidence it advances the process lease and resumes its recorded session; host-specific pause and close signals determine when it stands down |

## Words in each language

The app and the questions the core asks use one word for each thing in every language they ship.
Names of products, agents' programs, models, commands and paths stay as they are.

| English | العربية | 简体中文 | 日本語 | हिन्दी | Русский |
|---|---|---|---|---|---|
| shift | الوردية | 班次 | シフト | शिफ़्ट | смена |
| plan | الخطة | 计划 | 計画 | योजना | план |
| item | البند | 条目 | 項目 | आइटम | пункт |
| agent | الوكيل | 智能体 | エージェント | एजेंट | агент |
| Coordinator | المنسّق | 协调者 | コーディネーター | समन्वयक | координатор |
| Builder | المنفّذ | 构建者 | ビルダー | बिल्डर | исполнитель |
| Reviewer, review | المدقّق، المراجعة | 审阅者、审阅 | レビュアー、レビュー | समीक्षक, समीक्षा | рецензент, рецензия |
| Judge | القاضي | 评委 | ジャッジ | निर्णायक | судья |
| verdict | الحكم | 裁定 | 判定 | फ़ैसला | вердикт |
| competition | المنافسة | 竞赛 | コンペ | प्रतियोगिता | конкурс |
| candidate | المرشّح | 候选方案 | 候補 | उम्मीदवार | кандидат |
| character | الشخصية | 角色 | キャラクター | किरदार | персонаж |
| council | المجلس | 评议会 | 評議会 | परिषद | совет |
| contract | العقد | 约定 | 契約 | अनुबंध | договор |
| receipt | الإيصال | 回执 | レシート | रसीद | квитанция |
| evidence | الأدلة | 证据 | 証拠 | सबूत | подтверждения |
| decision | القرار | 决定 | 判断 | निर्णय | решение |
| parked | معلّق | 搁置 | 保留 | रोका गया | отложено |
| finding, snag | الملاحظة | 发现项 | 指摘 | समस्या | замечание |
| draft | المسودة | 草稿 | 下書き | ड्राफ़्ट | черновик |
| gate | بوابة الفحص | 门禁 | ゲート | गेट | контрольная проверка |
| check | الفحص | 检查 | チェック | जाँच | проверка |
| archive, filed | الأرشيف، مؤرشف | 归档 | アーカイブ | आर्काइव | архив, в архиве |
| history | السجل | 历史 | 履歴 | इतिहास | история |
| storage location | مكان التخزين | 存储位置 | 保存場所 | स्टोरेज स्थान | место хранения |
| worktree | شجرة العمل | 工作树 | 作業ツリー | वर्कट्री | рабочее дерево |
| revision | النسخة | 修订版 | リビジョン | संशोधन | редакция |
| conversation | المحادثة | 对话 | 会話 | बातचीत | разговор |
| session | الجلسة | 会话 | セッション | सत्र | сеанс |
| schedule | الجدول | 定时任务 | スケジュール | शेड्यूल | расписание |
| watchman | الحارس | 看守 | 監視役 | पहरेदार | сторож |
| delegation | التفويض | 委托 | 委任 | प्रतिनिधि अधिकार | поручение |
| token | الرمز | 词元 | トークン | टोकन | токен |
| effort | الجهد | 推理强度 | 推論強度 | प्रयास का स्तर | глубина рассуждений |
| profile, permission | الملف التعريفي، الصلاحية | 配置方案、权限 | プロファイル、権限 | प्रोफ़ाइल, अनुमति | профиль, разрешение |

---

[Follow a shift from plan to archive](shift-lifecycle.md#a-shift-from-plan-to-archive) · [Documentation index](README.md#documentation)
