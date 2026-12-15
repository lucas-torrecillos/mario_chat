# Designed but Not Delivered

This document separates the submitted MVP from planned improvements. Existing RFCs describe an alternative `objectif` branch; those branch-specific claims are historical design references, not verified contents of the submitted archive. Adopt changes only after inspecting that branch and reconciling its contracts.

## Future capabilities

| Capability | Current baseline | Proposed implementation |
|---|---|---|
| History pagination | REST accepts `limit` and `before`; UI loads one page. | Add a load-older action or scroll trigger, retain a cursor independently of displayed messages, deduplicate by UUID and preserve scroll position. |
| Reconnection | WebSocket closes without automatic retry. | Exponential backoff with jitter, fresh token, `IDENTIFY`, `SUBSCRIBE`, then HTTP history reconciliation; cancel retries on logout. |
| Durable real-time delivery | PostgreSQL commit followed by best-effort gRPC/Redis Pub/Sub. | Transactional outbox with event UUID, aggregate/channel ID, payload, creation time, attempt count and publication marker; retry safely and deduplicate downstream. |
| Distributed presence | One Redis presence key per user, 45-second TTL; HTTP polling every 10 seconds. | Session-specific keys with TTL; user online while any session remains active; publish changes after aggregation; batch lookups and periodically reconcile. |
| Revocation | Authorization checked on subscribe; local session hub. | Publish membership/permission revocation to every instance, remove subscriptions immediately, close expired/revoked sessions and recheck access on reconnect. |
| Community live updates | REST-driven membership, roles and channels. | Define versioned community/channel/member events, broadcast only to authorized recipients and reload on version gaps. |
| Profile editing and freshness | Backend profile update exists; current profile screen is read-only; public profile cache has no expiry. | Add an edit form, validate avatar keys, update local identity and invalidate or expire remote profile cache. |
| Accessible themeable UI | Dark chat and fixed-width columns. | CSS design tokens, persistent light/dark choice, responsive sidebar overlays, focus management and accessible live announcements. |
| Route/error UX | Unknown Angular paths redirect to login; generic error messages. | Add explicit not-found/forbidden states and safe mapping of API errors to actionable user feedback. |
| Operational maturity | Compose and logs; partial probes and optional telemetry. | CI, contract/e2e tests, readiness checks, trace propagation, dashboards, TLS and secret storage. |

## Availability and scaling design

Scale the stateless REST services behind a load balancer after removing the single-instance Compose naming constraints. WebSocket connections remain attached to their current gateway; channel events and revocations must be distributed across gateways via shared infrastructure. Redis Pub/Sub alone is not a durable queue. Use a durable event transport or recover missed notifications from PostgreSQL; preserve authorization during replay.

Use a PostgreSQL primary with automated failover and replicas, separate databases or clusters when load and isolation requirements justify it, connection pooling, backups and point-in-time recovery. Strong read-after-write requirements should use the primary or a consistency-aware replica strategy. Redis should have redundancy and monitored failover. A multi-instance gateway and health-based routing remove the single local Traefik failure point. Define measurable availability, throughput, latency, RPO and RTO objectives before load testing; none are claimed as achieved.

## Alternative branch and convergence

The historical designs in [RFC-005](../rfc/RFC-005-contrats-evenements-et-convergence.md) and [RFC-006](../rfc/RFC-006-exploitation-observabilite-configuration.md) mention revised event contracts, key-file loading, separate internal tokens, protected dashboard, readiness endpoints and additional tests. Treat these as candidate changes. Establish compatibility tests before adopting a different event schema or deployment configuration; do not merge incompatible contracts without coordinating server and client changes.

Voice/video, file attachments and advanced moderation are optional product extensions and are not required for this MVP.
