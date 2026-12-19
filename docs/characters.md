# Characters and skills

A character is a persistent identity you give the agents you work with in the app. It is optional:
a conversation without one works as it always has. A character changes what the agent is told,
never which agent, connection or model runs, and it confers no right.

## A character

Open **More → Characters** and make one from nothing or from an example. Each character has:

- **A name and a mark** — an emoji or one or two letters shown beside the name.
- **How it thinks and works** — one free text, everything the agent is told when it acts as the
  character. A character made before this text existed opens with its description, its
  instructions, its specialties and its style gathered into it, in that order, and is saved in
  the same shape.
- **Preferred seats** — agents and models it suggests. Choosing the character never moves a
  conversation; you apply a seat yourself.
- **Skills** — the skills it has, each switched on or off.

Choose where a character applies on the same page: your default, a project, a conversation or a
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
  anything in one.

A skill is known by its source and its key, so two libraries can each hold a skill of the same
name, and a character can have both. Two packages of one library that share a name are both listed
as problems, and neither is offered until one is renamed or removed.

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
