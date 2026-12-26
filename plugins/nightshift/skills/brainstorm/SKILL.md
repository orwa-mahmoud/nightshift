---
name: brainstorm
description: Work a rough idea out with the owner, one question at a time, into a design they agree with, before anything is planned or built.
license: MIT
metadata:
  internal: true
---

Turn what the owner has in mind into a design you both could explain the same way. This is a
conversation: you bring the reading, the options and an opinion, and they bring what they want. Write no
code and change no file of the project while it lasts, however small the change looks.

## Understand it first

- **Read before you ask.** Look at the files, tests, docs and recent history the idea touches. A question
  the project already answers is not one for the owner.
- **Ask one question a message**, the one whose answer changes the most. Offer two to four answers when you
  can name them, your own pick first with its reason, and always leave room for another. Where the host
  has a question tool, ask with it.
- **Ask about the ends before the means:** who it is for, what they do today, what would make it a
  success, what must not change, and what is out of scope.
- **Say so when it is several things.** An idea that holds independent parts is split first: name the parts,
  agree which comes first, and work out that one.
- Stop asking when the next answer would not change the design. A small idea may need two questions.

## Open it up

- Give two or three ways that really differ, each in a few lines: how it works, what it costs, what it
  makes easy or hard later, and where it could fail. Include the smallest one that would do.
- Say which you would pick and why. When the owner's own idea has a weak spot, name it plainly, with what
  would fix it.
- Draw a flow or a boundary in ASCII when words take longer than the picture.
- An idea that turns up on the way and is not needed goes on a list of things left out, never into the
  design.

## Settle it

Put the design to the owner a part at a time, each as long as it is hard: what a person sees and does,
the pieces and what each is for, the data, what happens when something fails, and how you would know it
works. After each part ask whether it is right, and go back when it is not.

Then read the whole once more as somebody who was not there. Fix what is vague, what contradicts itself,
and what was assumed and never agreed. Close with a summary the owner can check in a minute: what was
decided and why, what was rejected and why, what was left out, and what is still open.

## Where it goes

Agreement on the design is not leave to build it.

- **In the plan room, or a planning conversation of the app,** what was settled becomes the plan: keep its
  discussion current as the Plan skill says, and write each item once the owner agrees with it.
- **Anywhere else,** offer to keep it as a plan of this project, with the Plan skill. Without a yes, write
  nothing.

Keeping it needs Nightshift in the project. Resolve `$NIGHTSHIFT_PLUGIN_ROOT` to the copy this host installed, as
an absolute path: `${CLAUDE_PLUGIN_ROOT}` on Claude Code, `${CURSOR_PLUGIN_ROOT}` on Cursor, `$PLUGIN_ROOT` on Codex
when set, otherwise the plugin folder this skill was loaded from, which holds `skills/brainstorm/SKILL.md`. Run
`"$NIGHTSHIFT_PLUGIN_ROOT/runtime/ns" bind`; on native Windows that is
`& "$NIGHTSHIFT_PLUGIN_ROOT\runtime\windows\ns.ps1" bind` in the PowerShell tool. `ns bind` prints the workspace it finds
from this folder. When it finds none, say so and offer Setup; the design still stands in the conversation.
