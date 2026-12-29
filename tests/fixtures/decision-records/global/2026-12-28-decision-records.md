---
type: adr
title: Decisions are recorded in docs/decisions, independent of tooling
status: accepted
date: 2026-12-28
owner: example-dev
affects:
  - docs/decisions/
  - AGENTS.md
evidence: []
---

## Context
Developers use different AI tools, each with its own spec folder, so decisions
were scattered and agents re-derived or contradicted earlier choices.

## Decision
`docs/decisions/` is the single record. Tool folders are evidence. PRs that
touch watched paths must reference a record or state that none changed.

## Alternatives rejected
- Standardise on one tool: not enforceable across the team.
- Graph database: extra infrastructure before the volume justifies it.

## Consequences
Small overhead per PR. Any agent can find the governing decisions with one
command.
