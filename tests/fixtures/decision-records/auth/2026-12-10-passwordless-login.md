---
type: adr
title: Login is passwordless (OTP only)
status: accepted
date: 2026-12-10
owner: example-dev
affects:
  - src/auth/
supersedes: auth/2026-11-02-password-login
relates_to: []
evidence:
  - spec: docs/superpowers/specs/2026-12-09-otp-login-design.md
  - pr: 87
---

## Context
Password resets were the largest support category and the client asked for a
simpler sign-in.

## Decision
Remove password login. Users sign in with a one-time code only. Tunable
details live in the `auth/otp-login` feature log.

## Alternatives rejected
- Passwords plus optional OTP: keeps the reset burden.
- Social login only: client's users often lack the supported accounts.

## Consequences
No password storage or reset flow. Login depends on SMS and email delivery.
