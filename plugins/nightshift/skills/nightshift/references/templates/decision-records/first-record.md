---
type: adr
title: Decisions are recorded in docs/decisions, whatever tool is used
status: accepted
date: YYYY-MM-DD
owner: <name>
affects:
  - docs/decisions/
  - AGENTS.md
relates_to: []
evidence: []
---

## Context
People and AI agents work on this project with different tools, and each tool
keeps records of its own. Whoever does not see why a choice was made makes it
again, or undoes it without knowing.

## Decision
`docs/decisions/` is the single record of significant product and architecture
decisions. What a tool writes elsewhere is evidence, linked from the record.
A pull request that touches a watched path updates a record or says that no
decision changed.

## Alternatives rejected
- One tool for everyone: not enforceable across a team.
- The records of one tool: the other tools never read them.

## Consequences
Any person or agent finds the decisions that govern a file with one command.
A significant change takes a short record with it.
