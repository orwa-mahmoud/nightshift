# Punch List — Retry a failed export

Date: 2026-11-17

A plan still being reviewed. Commit locally, one conventional commit per item.

## Gates

_None configured._

## Plan

Record a write that failed, and retry that path once.

## Items

- [ ] **1. Record the failed path.** <!-- id: p3th -->
  - When a write fails, record the path and the reason.
  - Verify: a failed write leaves one line naming the path.
  - Commit: `feat: record a failed export path`

- [ ] **2. Retry that path once.** <!-- id: r4ty -->
  - Retry a recorded failure once, then stop.
  - Verify: a second failure is recorded and not tried again.
  - Commit: `feat: retry a failed export once`
