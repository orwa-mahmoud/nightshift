# Punch List — Export notes to a folder

Date: 2026-11-18

One finite shift. Commit locally, one conventional commit per item. Helpers may use Cursor. Use at most one helper.

The work target is this project. Pushing waits for the owner.

## Gates

_None configured._

## Plan

Export each note into its own file, and keep the column heading the files already use.

## Items

- [x] **1. Write the folder export.** <!-- id: w1ex -->
  - Write one file per note, named from its title.
  - Verify: a note with a title becomes one file of that name.
  - Commit: `feat: write one file per note`

- [x] **2. Keep the column heading.** <!-- id: n2co -->
  - Worker: cursor
  - Keep the heading "Title". The notes already use it.
  - Verify: the written file's first line is Title.
  - Commit: `fix: keep the Title column heading`
