---
type: feature-log
title: OTP login
status: accepted
date: 2026-12-28
owner: example-dev
affects:
  - src/auth/
relates_to:
  - auth/2026-12-10-passwordless-login
evidence:
  - spec: docs/superpowers/specs/2026-12-09-otp-login-design.md
---

## Current state
- OTP by SMS and email, 6 digits, expires in 5 minutes
- 3 attempts, then a 15 minute lockout
- No password fallback

## Changelog
- 2026-12-28 | Expiry 10 -> 5 min | security review | PR #112
- 2026-12-20 | Added email channel | SMS delivery failures in one region | PR #104
- 2026-12-14 | Lockout after 3 attempts, was 5 | client request, 12 Dec call | PR #97
- 2026-12-10 | Initial: SMS OTP | see ADR | PR #87
