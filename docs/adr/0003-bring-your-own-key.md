# 0003. Bring your own key

## Status

Accepted, 2026-12-10.

## Context

One way to run a speech gateway is as a hosted service that uses one provider
account and shares it among its users. Several providers' terms forbid
reselling or hosting their API: Deepgram, ElevenLabs, Sarvam and Smallest. A
hosted gateway that shares one key would break those terms.

## Decision

speakmux is self-hosted and bring-your-own-key only. Each user supplies their
own provider credentials. The project never runs a hosted service that shares
one provider key among users, and never resells provider access.

Donations fund the project. They never buy access to a provider key.

## Consequences

- Every user signs up with the providers they want and pays or uses free tiers
  under their own account and terms.
- Credentials stay in the user's own configuration. They are referenced from the
  environment or kept in a file with owner-only permissions. They are never
  written to logs or returned by the admin API after they are entered.
- The project does not run a hosted service on a shared provider account.
