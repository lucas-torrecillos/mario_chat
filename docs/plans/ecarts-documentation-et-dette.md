# Documentation Gaps and Technical Debt

## Scope and evidence

This is a source-review register for the final merged working-tree archive. Git history, other branches and complete runtime test results are not available in that archive. The root README and Chat Service README now exist in English; older design documents may still refer to the earlier `main` reference commit or an alternative `objectif` branch.

| Priority | Finding | Impact and remediation |
|---|---|---|
| High | WebSocket identity and channel permissions are checked at identification/subscription, not continuously. | An expired token or removed membership may retain access to a live subscription. Add expiry timers and distributed revocation before production. |
| High | Failed access-token refresh does not notify all queued HTTP requests in `auth.interceptor.ts`. | Waiting requests can remain pending; use a shared refresh observable with success and error propagation. |
| High | Database and Redis ports and insecure Traefik dashboard are published by local Compose. | Keep development isolated; bind to loopback or remove external ports and protect the dashboard in production. |
| High | Deployment remains single-instance. | A failed PostgreSQL, Redis or gateway instance can interrupt the application. Introduce redundancy, backup/restore procedures and failover tests. |
| Medium | Message persistence and event publication are separate operations. | A committed message can be missing from a live session. Add outbox/reconciliation; do not promise exactly-once delivery. |
| Medium | WebSocket session state is instance-local and presence is user-scoped. | Closing one session may mark another session offline; user-targeted delivery/revocation is not cluster-wide. Track session-level presence and distribute events. |
| Medium | No automatic WebSocket reconnect; history pagination not wired into the UI. | Network failures and long conversations degrade UX. Implement recovery and older history loading. |
| Medium | Presence polling performs per-member Redis lookups; public profiles are fetched per uncached ID. | Large communities increase request and Redis load. Batch requests, bound concurrency and cache with expiry. |
| Medium | Public profile cache is not invalidated when users update profiles. | Stale avatars/usernames until chat reload. Add TTL or invalidation events. |
| Medium | Profile update API exists, but current profile screen is read-only. | Users cannot edit profile details through the UI; document this distinction. |
| Medium | Unknown frontend paths redirect to login; mobile chat and alternate theme support are incomplete. | Explicit course requirements are only partially met. Add not-found UX, mobile navigation, CSS themes and accessibility tests. |
| Medium | Telemetry settings differ by service; no OTLP collector is deployed by Compose. | Logs exist, but distributed tracing and monitoring are incomplete. Standardize configuration and propagate trace context. |
| Medium | Automated tests are limited; generated Angular test may be obsolete. | Regression risks are not covered. Add contract and integration tests and validate the clean-install procedure. |
| Low | `.env.example` contains placeholders and an audience value different from service defaults. | A copied template is not sufficient; generate keys and token, keep issuer/audience consistent. Root README explains setup. |
| Low | Historical specifications and Auth README can diverge from code. | Treat source as authoritative, particularly public profile fields (`id`, `username`, `avatar_key`), refresh token JSON/localStorage, and implemented routes. |

## Release interpretation

These findings do not establish that every issue was reproduced. The project is a local MVP, not a fully hardened production deployment. Record manual test results and prioritize security, deployment reliability and required frontend behavior before optional features.

See [implementation plan](plan-implementation.md) for remediation order and [operations guide](../ops/exploitation-locale.md) for local diagnostics.
