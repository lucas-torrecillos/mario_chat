# ADR-008 — Standalone Angular frontend with signals

- **Status**: Accepted (retrospectively documented from `main`)
- **Date**: 2026-12-15

## Context

The frontend must provide registration/login, profiles, community/channel management and real-time chat. The team wanted a modern Angular application without excessive state-management complexity, easily built into a static nginx image and served behind Traefik.

## Decision

- Use **Angular 22.3** in **standalone** mode (no `NgModule`), bootstrapped via `bootstrapApplication` and `app.config.ts`:
  - `provideRouter(routes)`;
  - `provideHttpClient(withInterceptors([authInterceptor]))`;
  - `provideBrowserGlobalErrorListeners()`.
- Manage local state using **signals** (`signal`, `computed`, `effect`, `input.required`, `output`, `model`) and dependency injection via `inject()`, without NgRx or a component library.
- Define routes: `/login`, `/register`, `/profile` (guarded), `/chat` (guarded), wildcard → `/login`; `authGuard` checks `isAuthenticated()` or reloads `/users/me` if an access token exists.
- Store tokens in `localStorage` (`mario_access_token`, `mario_refresh_token`) and handle 401 via a **functional interceptor**:
  - add `Authorization: Bearer` except for `/auth/login`, `/auth/register`, `/auth/refresh`;
  - one refresh at a time (`isRefreshing` + `BehaviorSubject<string | null>`); concurrent requests wait for the new token and retry;
  - clear the session if refresh fails.
- Use `fetch`/`HttpClient` for REST and native **WebSocket** in `RealtimeService` (`HELLO` → `IDENTIFY` → `READY`, `SUBSCRIBE`/`UNSUBSCRIBE`, `HEARTBEAT`, `DISPATCH`).
- Serve production build through nginx with SPA fallback (`try_files ... /index.html`). In development, `ng serve --proxy-config proxy.conf.json` forwards `/api` and `/ws` to `localhost:8080`.

## Alternatives Considered

- **Angular with NgModules**: more traditional, but verbose and being phased out.
- **NgRx / Signals store**: useful for complex state, disproportionate for one chat area; signals suffice.
- **React/Vue**: the team had already chosen Angular and TypeScript.
- **Angular SSR**: unnecessary for an authenticated real-time SPA.

## Consequences

### Positive

- Concise code, colocated templates/styles and modern reactive API.
- Lightweight static build; nginx needs no API proxy (everything goes through Traefik).
- The interceptor shares token refreshes and avoids refresh storms.

### Negative / Risks

- **No centralized state management**: `ChatComponent` concentrates much of the logic (over 1,000 TypeScript lines), with many signals, timers and concurrent requests.
- **Polling**: unread counts and presence refresh every 10 s (`setInterval`) rather than through real-time events.
- **Almost no tests**: a single generated spec (`app.spec.ts`, obsolete because it still expects “Hello, front”); no component/service specs on `main`.
- **`localStorage`**: see ADR-003, vulnerable to XSS.
- **Duplicate type**: `UpdateChannelRequest` exists both as an empty class in `community.model.ts` and a complete interface in `chat.model.ts`.
- **Read-only profile on `main`**: no username/avatar editing form despite the existence of `PATCH /users/me`.
- On `objectif`, the frontend is redesigned around a `WorkspaceComponent` (`/app`), an `apiError` helper, a `UserService` cache and `environment.production.ts`, with `/communities/mine` prefix — unmerged changes to integrate carefully (see RFC-005).
