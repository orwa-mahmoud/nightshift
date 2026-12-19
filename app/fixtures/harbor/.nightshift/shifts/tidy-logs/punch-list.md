# Punch List — Tidy the logs

Date: 2026-12-01

One finite shift, still open. Commit locally, one conventional commit per item. The work target is this project.

## Gates

_None configured._

## Plan

Drop blank lines from the log, then leave a note of where the pass stopped.

## Items

- [x] **1. Drop empty log lines.** <!-- id: t1dy -->
  - A blank line in the log is not an entry.
  - Verify: a log of one blank line and one entry keeps the entry.
  - Commit: `fix: drop empty log lines`

- [ ] **2. Leave the running shift a note.** <!-- id: r0un -->
  - Budget: soft 30m / 100000 tokens, hard 45m / 200000 tokens
  - Write the note the owner asked for, in the shift log.
  - Verify: the note is in the shift log.
  - Commit: `docs: note where the tidy pass stopped`
