# Characters and skills

A character is a persistent identity you give the agents you work with, in the app's conversations and in
shifts. It is optional: an agent without one works as it always has. A character changes what the agent is told,
never which agent, connection or model runs, and it confers no right.

## A character

Open **More → Characters** and make one from nothing with **New character**, or from an example in the page's
menu. Each character has:

- **A name and a mark** — an emoji or one or two letters shown beside the name.
- **How it thinks and works** — one free text, everything the agent is told when it acts as the
  character. A character made before this text existed opens with its description, its
  instructions, its specialties and its style gathered into it, in that order, and is saved in
  the same shape.
- **Preferred seats** — agents and models it suggests. Choosing the character never moves a
  conversation; you apply a seat yourself.
- **Skills** — the skills it has, each switched on or off.

In a conversation with an agent, ask for a character by what it should be like, or for a change to one: the
agent makes it with `ns character new`, reads it with `ns character show`, changes it with
`ns character change`, and retires or restores it. `ns character all` lists the ones you have. They are the
same ones the page shows, and an open page follows each change.

Choose where a character applies on the page: your default, a project, a conversation or a
council participant. The narrowest choice applies. Retiring a character keeps it and everything it
did; it is no longer offered for new work.

When a conversation starts acting as a character, the agent is told, once, the character's name,
its text and each skill that is on. Nothing else about the character is sent.

## Skills

A skill is a standard `SKILL.md` package: a folder whose `SKILL.md` opens with a header naming the
skill (`name`) and describing it in one line (`description`), followed by its instructions. Files
beside `SKILL.md` that the instructions mention go with it.

```text
pdf/
  SKILL.md        ---
                  name: pdf
                  description: Fill and read PDF forms.
                  ---
                  Use forms.md for the field names.
  forms.md
```

The agent is offered each skill that is on by its key, its source, its description and the path of
its `SKILL.md`. It reads the instructions when the work calls for the skill, and finds the files
they mention in the same folder.

Skills come from sources, listed under **Skills** on the Characters page:

- **Your skills** — kept in the app folder, in a folder under `skills/` named by its key. Make one with
  **New skill**: a key of lowercase letters and digits joined by hyphens, which never changes, a
  one-line description and the instructions. Change its description or instructions at any time.
- **Libraries** — local folders of skill packages you add by a name and the folder's full path.
  Nightshift finds every `SKILL.md` in the folder and a few levels below it, skipping hidden
  folders, `node_modules` and `target`. A linked folder that is itself a skill counts; links to
  other folders are not followed. It only reads a library: it never changes, installs or runs
  anything in one. An agent adds one with `ns character library add` and forgets one with
  `ns character library remove`.
- **Nightshift** — the skills that ship with the plugin for any conversation. Today that is
  `brainstorm`, which works an idea out with you before anything is planned. They are only read.

A skill is known by its source and its key, so two libraries can each hold a skill of the same
name, and a character can have both. Two packages of one library that share a name are both listed
as problems, and neither is offered until one is renamed or removed.

### Importing a skill

**Import a skill**, on the Characters page and beside the message box of a
[planning conversation](plan-room.md#plan-in-the-app), copies one into your skills. It lists the skills the agents on
this computer already have, their own and those of their plugins; a skill a plugin keeps in several
versions is listed once, in its newest. You can also choose a folder, which lists every skill in it, or
a `SKILL.md` file on its own.

The whole folder is copied. Links that lead out of it, hidden folders, `node_modules` and `target` are
left out, and the window names them. When you already have a skill of that name, the copy
asks for another. The original stays as it is, later changes to it do not reach your copy, and nothing in
it is run. A skill tells your agent what to do, so import only what you trust.

### Customizing a library's skill

A library's skill is read as it is in the library. To change it, choose **Make my own copy**, on
the skill or on a character that has it, and give the copy a key. Every file of the package is
copied into your skills, the copy records which library skill it came from, and the library stays
as it is. Making the copy from a character's form swaps that character to the copy; other
characters keep the library's skill.

### A source that goes away

When a library's folder is moved or deleted, its source shows **Folder missing** and its skills are
not offered. A character that had one keeps it, marked **Missing**, and its agent is not told about
it. Bring the folder back, add the library again, or remove the skill from the character. Forgetting
a library removes it from the list and leaves its folder alone.

## In a shift

A line of a plan that names an agent can name its character too, and switch skills on or off for
that assignment alone:

```text
- Main: claude model opus as "Ada" (k3x9)
  - Builder: cursor as "Ada" (k3x9) with personal/charts without personal/pdf
  - Review: codex as no character
```

In the app, a plan's page shows who works each place, with its character and role together. **Change**
opens the agent and model, the effort, the character and its skills; what you leave out is shown as it
will be. Where the character prefers a model its agent offers, one click takes it, and **Back to** the
character's **own choices** drops what you changed. The character itself never changes. A character that
is retired or not on this computer, a skill its source lost and a model no longer offered are listed
under **Choose before you start**, on the page and in the Start window, with the clicks that solve each.
In a terminal, `ns agents --plan "<name>"` reads and writes the same lines for the whole plan, and with
`--item <id>` for one item.

`ns character list` prints every agent the plan names with the model, the character and the skills
it would work with, and what stands in its way. A character's preferred model is used when no line
names one, and only on the agent it is for. No default you set for conversations applies. The app's [3D Floor](app.md#the-3d-floor) shows each agent with its
character's name and mark.

The shift takes each character and a copy of each skill once, when it starts or when an agent first
needs them, and keeps them with its private runtime files. Retries, a resumed shift and a revived
session go on with those. A character you edit or retire, or a library that goes away, changes
nothing the shift does, and its log says so. Change the agent's line in the plan to give it another
character. A character or a skill that is missing or cannot be read at the first need is never
replaced: the Coordinator's stops the start, and another agent's stops that agent alone. So does a
text the agent's CLI cannot be given. `ns character list` and Start show both beforehand.

An agent started again on its item keeps the host, model, effort, character and skills it was given,
until you change its line in the plan or the command that starts it names another.

An agent Nightshift launches is told its role, the character's text, and each skill by its key and
description. It reads a skill, only when the work calls for it, with `ns character skill <source>/<key>`, and a file of it by adding
the file's path. Only a skill switched on for its own assignment is read. A Coordinator in your
conversation, and a subagent it starts, are told with `ns character`. The role keeps its limits: a
Reviewer or a Judge changes nothing, whoever it acts as. The agent's own tools, permissions and
other skills are left alone.

The character's text is never on a command line, which every user of the computer can read. Claude
Code, Codex, Cursor and Antigravity read it from their standard input. A custom agent, and the
command `watchAgent` names, take their prompt as an argument: that prompt tells them to run
`ns character`, which prints the text.

What the shift shares, its plan, receipts and log, names the character and its skills and never
holds the character's text. The limit on skills is what the command answers. It is not a wall
between agents that run as the same user on one computer. After a long conversation is compacted, Claude Code is
reminded of its character; on another host, `ns character` prints it again.
