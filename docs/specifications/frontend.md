# Specification — Angular Frontend

- **Overall status**: Implemented (`main`) for the nominal user journey (auth, chat, communities, channels, messages, profile); several capabilities designed in `objectif` are not delivered.
- **Sources**: `front/src/app/**`, `front/angular.json`, `front/package.json`, `front/proxy.conf.json`, `front/nginx.conf`, `front/Dockerfile`.
- **Related documents**: [RFC-001](../rfc/RFC-001-authentification-sessions-profil.md), [RFC-002](../rfc/RFC-002-communautes-roles-salons-invitations.md), [RFC-003](../rfc/RFC-003-messagerie-read-states.md), [RFC-004](../rfc/RFC-004-temps-reel.md), [ADR-008](../decisions/ADR-008-frontend-angular-standalone.md), [real time](../architecture/temps-reel.md).

## 1. Stack and Structure

- Angular `^22.3.0`, standalone components, signals (`signal`, `computed`, `effect`), `@if`/`@for` template blocks, `FormsModule` (not Reactive Forms), RxJS `~7.8`.
- `@angular/build:application` builder; production default for `ng build`; budgets 500 kB warning / 1 MB error initial and 4 kB / 8 kB component styles.
- `npm test` invokes `ng test` with `@angular/build:unit-test`; `vitest` is a dev dependency. Only generated obsolete `app.spec.ts` (expects `Hello, front` in an `h1`); no service/component/interceptor tests on `main`.
- Scripts: start (`ng serve --proxy-config proxy.conf.json`), build, watch, test.
- Dev proxy `/api/**` → `http://localhost:8080`, `/ws` → `ws://localhost:8080` (changeOrigin, ws enabled).
- `src/environments/environment.ts`: `production: false`, `apiBaseUrl: '/api'`, `wsBaseUrl` from `ws:`/`wss:` + `window.location.host`; no production environment or file replacements on `main` (added in `objectif`).

### Functional Directory Structure

```text
front/src/app/
  app.ts / app.html / app.config.ts / app.routes.ts
  core/
    guards/auth.guard.ts
    interceptors/auth.interceptor.ts
    models/{auth,community,chat}.model.ts, avatars.ts
    services/{auth,community,chat,realtime}.service.ts
  features/
    auth/login/login.component.ts       (inline template)
    auth/register/register.component.ts (inline template)
    profile/profile.component.ts        (inline template)
    chat/chat.component.{ts,html,css}
    chat/components/{community-sidebar,channel-sidebar,user-panel,
      message-list,message-item,message-input,community-invite,
      community-settings,channel-settings,member-list,user-avatar}/
```

## 2. Routes and Guard

| Route | Component | Guard | Redirect |
|---|---|---|---|
| `''` | — | — | `login` (`pathMatch: 'full'`) |
| `login` | `LoginComponent` | — | — |
| `register` | `RegisterComponent` | — | — |
| `profile` | `ProfileComponent` | `authGuard` | — |
| `chat` | `ChatComponent` | `authGuard` | — |
| `**` | — | — | `login` |

- Guard allows `isAuthenticated()` (`currentUser() !== null`); otherwise with stored access token calls `loadMe()` and allows if loaded, else redirects to login. No access token also redirects.
- `provideHttpClient(withInterceptors([authInterceptor]))`, `provideRouter(routes)`, `provideBrowserGlobalErrorListeners()`.
- Root `App` displays `<router-outlet />` in `app.html`.

## 3. Client Authentication (`AuthService`, Interceptor)

### Storage

- `localStorage` keys `mario_access_token`, `mario_refresh_token` (XSS risk; see [security](../architecture/securite.md)).
- Private `_currentUser` signal `PublicUser | null`; readonly `currentUser`, computed `isAuthenticated`.

### Methods

| Method | Behavior |
|---|---|
| `login({email,password})` | POST `/api/auth/login`, then `handleAuthSuccess` stores both tokens and user signal |
| `register({email,username,password,avatar_key?})` | POST `/api/auth/register`, then `handleAuthSuccess` |
| `refresh()` | No refresh token → `No refresh token available`; otherwise POST `/api/auth/refresh {refresh_token}`; success stores replacement pair/user, error clears session and propagates |
| `loadMe()` | No access token → `of(null)`; else GET `/api/users/me`, update signal; error clears session and returns `of(null)` |
| `getUserProfile(id)` | GET `/api/users/{id}` → UserProfile |
| `logout()` | If refresh token, fire-and-forget POST `/api/auth/logout {refresh_token}` ignoring errors; clear session and navigate `/login` |
| `clearSession()` | Remove both localStorage keys; user signal null |

### `authInterceptor`

- Adds Bearer header except URLs containing `/auth/login`, `/auth/register`, `/auth/refresh` (substring match).
- On protected API 401 with refresh token: single refresh (`isRefreshing` module flag + `BehaviorSubject<string|null>`); concurrent requests await replacement token, then retry with new Bearer. Failure clears session and propagates error.
- 401 without refresh token propagates without automatic logout/redirect.

### Models (`auth.model.ts`)

- `PublicUser { id, email, username, avatar_key, created_at?, updated_at? }`.
- `AuthTokensResponse { access_token, refresh_token, expires_in, user }`; server `token_type` ignored by frontend type.
- `RegisterRequest`, `LoginRequest`, `UserProfile { id, username, avatar_key }`.

### Avatars (`avatars.ts`)

`AVATAR_OPTIONS`: `mario_default` (`/avatars/Mario.png`, Mario), `luigi` (`/avatars/Luigi.png`), `peach` (`/avatars/Peach.jpg`), `toad` (`/avatars/Toad.jpeg`). `getAvatarByKey(key)` resolves known option or defaults to `mario_default`. Images served from `front/public/avatars/`.

## 4. Screens

### 4.1 Login (`LoginComponent`)

- Required email/password inputs; local empty validation shows literal `Veuillez renseigner votre email et votre mot de passe.` (please enter email and password), no network call.
- `loading` disables button (`Connexion...`, signing in).
- Success navigates `/chat`.
- Error displays `err.error.message` if present (auth error format), otherwise `Identifiants invalides ou serveur indisponible.` (invalid credentials or server unavailable).
- Link to `/register`.

### 4.2 Registration (`RegisterComponent`)

- Username, email, password, avatar select with four keys `mario_default`, `luigi`, `peach`, `toad`.
- Required nonempty fields; otherwise `Veuillez remplir tous les champs obligatoires.` (fill required fields). No local length/format validation beyond required; server validates.
- Success navigates `/chat` with immediate session.
- Error uses `err.error.message` (e.g. `bad request: ...`, `email or username already exists`) or `Erreur lors de l'inscription.` (registration error).

### 4.3 Profile (`ProfileComponent`)

- Shows current user's avatar, username and account information from `authService.currentUser()`.
- Back button (`Location.back()`).
- Original specification records read-only profile on `main` despite backend PATCH `/users/me`; editing was possibly in `objectif` workspace and requires checking the branch inventory. This description is retained as a historical observation, not an independent verification of the current UI.

### 4.4 Chat (`ChatComponent` and Children)

`ChatComponent` orchestrates state through signals and child components.

| Child | Role / main inputs and outputs |
|---|---|
| `community-sidebar` | Community list, create and join-by-invite forms |
| `channel-sidebar` | Current community channels, unread badges, create form (`canManage`), community settings and invitation code area |
| `community-settings` | Update name/description/icon/visibility, delete (owner), leave (non-owner) |
| `channel-settings` | Update/delete channel (owner/moderator) |
| `community-invite` | Show/regenerate code (staff) |
| `member-list` | Members, presence, role change (owner), kick (owner/mod depending on target) |
| `message-list` / `message-item` | Messages, avatars, cached public profiles, delete (author/staff) |
| `message-input` | Compose/send, typing indicator, `canPost` |
| `user-panel` | Current user, real-time connection indicator, logout |

#### Initial Load (`ngOnInit`)

1. Subscribe to `realtimeService.events$` with `takeUntilDestroyed`, then connect.
2. `loadCommunities()` concurrently calls `/api/communities/me` and `/api/communities?limit=50`; merge by ID, favor memberships, select first if nonempty. Error `Unable to load communities.`.
3. 10-second interval calls `refreshUnreadCounts()` and `refreshPresences()`.

`ngOnDestroy` clears typing timers, disconnects WS, clears interval and invalidates outstanding requests.

#### Community Selection (`selectCommunity`)

- Reset panels/counts; increment request counters (`communityRequest`, `historyRequest`, etc.) to ignore stale responses.
- GET community channels then members. For private community, GET detail for invite code/role.
- 403 sets `canJoin` to `community.is_public`; show Join community button, POST public join then reselect. Private nonmember gets `Unable to load community.`; normal entry through invite code.
- Automatically select first channel when available.

#### Channel Selection (`selectChannel`)

- `realtimeService.watchChannel(channel.id)` unsubscribes previous, subscribes new if connected.
- GET messages, default 50, reverse newest-first history for chronological display.
- Queue events during history load (`pendingEvents`) and replay afterward.
- Finally clear loading and call `markChannelAsRead()`.
- `refreshMessages()` reselects current channel.

#### Send / Delete Messages

- `sendMessage()` trims `messageContent`; rejects blank, `!canPost()` or in-progress send. POST `{content}`; success adds only if ID not present, clears input and marks read. Error `Unable to send message.`.
- `canDelete(message)` if author or `canModerate()`.
- `deleteMessage()` calls DELETE and removes locally; error `Unable to delete message.`.

#### Read States and Unread Counts

- `markChannelAsRead()` does nothing when no messages, loading, or document not visible; PUT read state `{message_id: lastMessage.id}`, then refresh counts; errors console.warn only.
- `refreshUnreadCounts()` parallel GET counts for all loaded channels, per-channel failures ignored, stale responses ignored using `unreadRequest`.

#### Presence and Typing

- `refreshPresences()` every 10 s GET community presences into `Record<userId, PresenceStatus>`.
- `onTyping()` throttled to every 2 s when canPost and WS connected; sends TYPING_START.
- Other user's TypingStart in current channel displays `X is typing...` for five seconds, timer reset on each event.
- PresenceUpdate updates local map, but backend `main` does not broadcast such events, so HTTP polling supplies displayed presence.
- `canPost`: selected channel and discussion or canModerate.
- `canModerate`: current owner/moderator; role and isOwner derived from member list/current user.

#### Public Profiles

An effect collects message author IDs, member IDs and typing users. `loadUserProfiles` GETs missing `/api/users/{id}` profiles into `userProfiles`, deduplicates with `pendingProfiles`. On error fallback `User {first eight ID characters}`.

#### Community / Channel / Member Management

- Create community: POST, prepend and select; `Unable to create community.` on error.
- Join invite: POST; 404 `Invalid invitation code.`, 409 `You are already a member of this community.`, otherwise `Unable to join community.`; success fetches detail then selects.
- Invite regeneration updates code in list and selected community.
- Community/channel update/delete, role change and kick conditioned in UI by `isOwner`/`canModerate`; generic `Unable to ...` errors.
- Channel creation sets position = maximum existing position + 1.
- Community delete uses `window.confirm`.
- Chat UI errors generic English; community ProblemDetails.detail is not consumed, auth uses `err.error.message`, chat text errors not displayed precisely.

## 5. `RealtimeService`

- Connect using `new WebSocket(environment.wsBaseUrl + '/ws')`; refuses if socket already exists or no access token.
- Exposed `connected` boolean and `error` string signals, `events$` Subject of RealtimeEvent.
- HELLO starts interval at server `heartbeat_interval_ms` (30,000), sends IDENTIFY with access token.
- READY sets connected, clears error, subscribes remembered channel.
- DISPATCH emits `d.event`; ERROR sets `d.message`; HEARTBEAT_ACK ignored.
- Methods `connect()`, `watchChannel(channelId | null)` for unsubscribe/subscribe, `sendTyping(channelId)`, `updatePresence(status)` (unused by chat on `main`), `disconnect()`.
- No automatic reconnection: onclose clears heartbeat, connected and socket; user reloads to reconnect. onerror sets `WebSocket connection failed.`, malformed JSON `Invalid WebSocket message.`.
- Expected events: MessageCreate (`Omit<Message, 'deleted_at'>` with id/channel_id/author_id/content/created_at); MessageDelete (message_id/channel_id); TypingStart (channel_id/user_id/started_at); PresenceUpdate (user_id/status/updated_at).
- PresenceStatus `'ONLINE' | 'IDLE' | 'DND' | 'OFFLINE'`, matches Rust SCREAMING_SNAKE_CASE.
- MessageCreate/Delete for other channel ignored; queued while loading.

## 6. HTTP Services and Models

### `CommunityService` (Base `/api`)

| Method | Endpoint |
|---|---|
| `getCommunities(limit=50, cursor?)` | GET `/communities?limit=&cursor=` |
| `getCommunity(id)` | GET `/communities/{id}` |
| `createCommunity(payload)` | POST `/communities` |
| `joinCommunity(id)` | POST `/communities/{id}/join` (body `{}`) |
| `joinByInvite(code)` | POST `/invites/{encodeURIComponent(code)}/join` (body `{}`) |
| `leaveCommunity(id)` | DELETE `/communities/{id}/leave` |
| `getChannels(communityId)` | GET `/communities/{id}/channels` |
| `createChannel(communityId, payload)` | POST `/communities/{id}/channels` |
| `getMembers(communityId)` | GET `/communities/{id}/members` |
| `getPresences(communityId)` | GET `/communities/{id}/presences` |
| `regenerateInvite(communityId)` | POST `/communities/{id}/invite/regenerate` |
| `updateCommunity(communityId, payload)` | PATCH `/communities/{id}` |
| `deleteCommunity(communityId)` | DELETE `/communities/{id}` |
| `updateChannel(channelId, payload)` | PATCH `/channels/{id}` |
| `deleteChannel(channelId)` | DELETE `/channels/{id}` |
| `updateMemberRole(communityId, userId, role)` | PATCH `/communities/{id}/members/{user_id}/role` |
| `kickMember(communityId, userId)` | DELETE `/communities/{id}/members/{user_id}` |
| `getMyCommunities()` | GET `/communities/me` |

### `ChatService` (Base `/api`)

| Method | Endpoint |
|---|---|
| `getMessages(channelId, limit=50, before?)` | GET `/channels/{id}/messages?limit=&before=` |
| `createMessage(channelId, {content})` | POST `/channels/{id}/messages` |
| `deleteMessage(channelId, messageId)` | DELETE `/channels/{id}/messages/{message_id}` |
| `getReadState(channelId)` | GET `/channels/{id}/read-state` (`ReadState \| null`) |
| `updateReadState(channelId, {message_id})` | PUT `/channels/{id}/read-state` |
| `getUnreadCount(channelId)` | GET `/channels/{id}/unread-count` |

### Models and Known Inconsistencies

- `Community.invite_code: string | null` but backend omits absent field, producing undefined; template `?? null` tolerates it, type inaccurate.
- Community type omits membership role; inferred from member list/current user.
- `UpdateChannelRequest` duplicated: empty class in community model and full interface in chat model. Services use the latter; former dead code.
- `MemberPresence.status` duplicates RealtimeService PresenceStatus.
- AuthTokensResponse omits `token_type` without functional impact.
- PublicUser timestamps optional in frontend, always returned by server.

## 7. Build and Container

- Multistage `front/Dockerfile`: `node:22-alpine` (`npm ci`, `npm run build`) → `nginx:alpine`; copies nginx config to `/etc/nginx/conf.d/default.conf`, `dist/front/browser` to `/usr/share/nginx/html`; exposes 80.
- `nginx.conf`: SPA fallback `try_files $uri $uri/ /index.html`; static assets including avatars from `public/avatars`.
- No frontend healthcheck in Dockerfile or Compose.

## 8. Status Matrix

| Feature | Status | Note |
|---|---|---|
| Login/register/persistent session/refresh on 401 | Implemented | Single refresh queue |
| Protected route guard | Implemented | Reloads `/users/me` if token exists |
| Chat communities/channels/messages/real time/typing | Implemented | Manual WS reconnect |
| Community create/join/invite/settings/members | Implemented | Role-conditioned UI |
| Channel create/settings/delete | Implemented | |
| Unread/read state/presence | Implemented | 10 s polling, visible tab read-state |
| Profile | Partial in original review | Read-only observation, verify latest code |
| WorkspaceComponent `/app`, UserService cache, api-error.ts | Designed, not delivered (`objectif`) | See [future features](../plans/fonctionnalites-non-developpees.md) |
| Localized/actionable errors | Partial | Generic; no ProblemDetails.detail handling |
| Production environment | Designed, not delivered (`objectif`) | One env file on main |
| Relevant frontend tests | Technical debt | Obsolete app.spec.ts, no business tests |

## 9. Verifiable Acceptance Criteria

1. Without token `/chat` redirects to login; valid token with empty user signal calls `/api/users/me` and allows access when loaded.
2. Protected API has Bearer header; login/register/refresh do not.
3. Protected 401 triggers one refresh, then retries original request with new token; failure clears session.
4. Registration sends selected avatar key among four options and success redirects to chat.
5. Chat opens `/ws`, responds to HELLO with IDENTIFY, subscribes first channel upon READY.
6. Sending displays message once and clears input; MessageCreate deduplicated.
7. Channel switch unsubscribes old, subscribes new, reverses history into chronological display.
8. Unread count and presence refresh every 10 s; read-state updates only when tab visible.
9. The original profile criterion was avatar/username display without edit form; re-evaluate against latest profile implementation before release.
