# Implementation and Handover Plan

## Delivered baseline

The MVP is organized as three Rust services, an Angular frontend, Traefik, one PostgreSQL instance with three logical databases, and Redis. Authentication, communities, memberships, channels, messages, read states and best-effort real-time messaging form the delivered product. Public profile lookup and polling-based member presence are integrated.

## Prioritized roadmap

| Phase | Work package | Deliverable / exit condition |
|---|---|---|
| 0 — Release | Validate installation, permissions and two-client workflows; record results; merge reviewed commits. | A fresh local deployment can be started using the README and the critical acceptance scenarios pass. |
| 1 — Correctness and security | Enforce socket authentication expiry and revoke subscriptions on membership/permission changes; fix failed refresh waiters; restrict published ports and dashboard. | Expired and revoked sessions cannot receive protected events; failed refresh terminates every waiting request; no unintended public infrastructure ports. |
| 2 — Frontend completeness | Add a not-found page, responsive navigation, accessible controls and persistent light/dark theme selection. Expose history pagination and reconnect/resubscribe. | Keyboard and mobile tests pass; theme survives refresh; older history loads without duplicates; reconnection restores conversation. |
| 3 — Reliable events | Introduce transactional outbox for message mutations, retrying relay, stable event IDs and client deduplication/reconciliation. | A broker outage does not lose committed messages; recovery publishes outstanding events without duplicate UI entries. |
| 4 — Scale and availability | Remove fixed container names in the production deployment; replicate stateless HTTP services and WebSocket gateways; distribute session revocation; deploy managed or replicated PostgreSQL and Redis. | Load and failure tests demonstrate agreed throughput, latency, recovery and availability objectives. |
| 5 — Operations | Add CI, automated contract and end-to-end tests, centralized traces/metrics/logs, backup/restore drills and secret rotation. | Reproducible releases, observable failures, and tested restoration procedures. |

Phases 1 and 2 can proceed in parallel; the event contract must be agreed before Phase 3. Phase 4 depends on distributed revocation and reconnection behavior. Phase 5 begins during release validation and continues throughout the roadmap.

## Validation and release gate

1. Run `docker compose config --quiet`, build services separately and verify health endpoints.
2. Run Rust tests from `back` and Angular build from `front`; update the obsolete generated Angular test before relying on its results.
3. Execute [user story acceptance criteria](../user-stories/user-stories.md) using two separate accounts, including denied actions.
4. Check that no secrets are staged, document failures honestly and verify the repository is accessible to reviewers.

## Responsibilities

The Auth Service owns identity and token contracts; Community Service owns membership, permissions and real-time transport; Chat Service owns durable message data and read states; frontend contributors own integration and accessibility. Changes crossing service boundaries require coordinated review by their owners. No individual contribution is assigned here without Git history verification.

See [future features](fonctionnalites-non-developpees.md) and [technical debt](ecarts-documentation-et-dette.md) for implementation details and risks.
