---
type: adr
title: Login uses email and password
status: superseded
date: 2026-11-02
owner: example-dev
affects:
  - src/auth/
evidence:
  - pr: 41
---

## Context
First version of sign-in.

## Decision
Email and password with a reset-by-email flow.

## Alternatives rejected
- OTP: judged too costly at the time.

## Consequences
Superseded by `auth/2026-12-10-passwordless-login`.
