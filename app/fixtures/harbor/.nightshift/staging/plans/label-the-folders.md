# Punch List — Label the folders

Date: 2026-11-17

A plan waiting its turn. Commit locally, one conventional commit per item.

## Gates

_None configured._

## Plan

Name each exported file from the note's title, and skip a note that has none.

## Items

- [ ] **1. Name each file from its title.** <!-- id: f1nm -->
  - The file name is the title, in lower case, with spaces as hyphens.
  - Verify: a title of two words becomes a two-word file name.
  - Commit: `feat: name each exported file from its title`

- [ ] **2. Skip a note with no title.** <!-- id: s2kp -->
  - A note with an empty title is listed and not written.
  - Verify: an empty title produces no file.
  - Commit: `fix: skip a note that has no title`
