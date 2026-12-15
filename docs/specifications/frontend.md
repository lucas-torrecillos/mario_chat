# Spécification — Frontend Angular

- **Statut global** : Implémenté (`main`) pour le parcours nominal (auth, chat, communautés, salons, messages, profil) ; plusieurs fonctionnalités conçues dans `objectif` ne sont pas livrées.
- **Sources** : `front/src/app/**`, `front/angular.json`, `front/package.json`, `front/proxy.conf.json`, `front/nginx.conf`, `front/Dockerfile`.
- **Documents liés** : [RFC-001](../rfc/RFC-001-authentification-sessions-profil.md), [RFC-002](../rfc/RFC-002-communautes-roles-salons-invitations.md), [RFC-003](../rfc/RFC-003-messagerie-read-states.md), [RFC-004](../rfc/RFC-004-temps-reel.md), [ADR-008](../decisions/ADR-008-frontend-angular-standalone.md), [temps réel](../architecture/temps-reel.md).

## 1. Stack et structure

- Angular `^22.3.0`, composants **standalone**, signaux (`signal`, `computed`, `effect`), nouveaux blocs de template `@if` / `@for`, `FormsModule` pour les formulaires (pas de Reactive Forms), RxJS `~7.8`.
- Build : `@angular/build:application` (angular.json), configuration `production` par défaut pour `ng build` avec budgets `500 kB` warning / `1 MB` error (initial) et `4 kB` / `8 kB` (styles de composant).
- Tests : script `npm test` → `ng test` avec le builder `@angular/build:unit-test` ; `vitest` est présent dans `devDependencies`. Il n'existe qu'`app.spec.ts`, spec générée par le CLI devenue obsolète (elle attend `Hello, front` dans un `<h1>`). Aucun test de service/composant/intercepteur sur `main`.
- Scripts npm : `start` = `ng serve --proxy-config proxy.conf.json`, `build`, `watch`, `test`.
- Proxy de développement (`front/proxy.conf.json`) : `/api/**` → `http://localhost:8080`, `/ws` → `ws://localhost:8080` (changeOrigin, ws activé).
- Environnement (`src/environments/environment.ts`) : `production: false`, `apiBaseUrl: '/api'`, `wsBaseUrl` calculé `ws:`/`wss:` + `window.location.host`. Il n'y a **pas** de `environment.production.ts` ni de `fileReplacements` sur `main` (ajoutés dans `objectif`).

### Arborescence fonctionnelle

```
front/src/app/
  app.ts / app.html / app.config.ts / app.routes.ts
  core/
    guards/auth.guard.ts
    interceptors/auth.interceptor.ts
    models/{auth,community,chat}.model.ts, avatars.ts
    services/{auth,community,chat,realtime}.service.ts
  features/
    auth/login/login.component.ts      (template inline)
    auth/register/register.component.ts (template inline)
    profile/profile.component.ts        (template inline)
    chat/chat.component.{ts,html,css}
    chat/components/{community-sidebar,channel-sidebar,user-panel,
      message-list,message-item,message-input,community-invite,
      community-settings,channel-settings,member-list,user-avatar}/
```

## 2. Routes et garde

| Route | Composant | Garde | Redirection |
|---|---|---|---|
| `''` | — | — | `login` (`pathMatch: 'full'`) |
| `login` | `LoginComponent` | — | — |
| `register` | `RegisterComponent` | — | — |
| `profile` | `ProfileComponent` | `authGuard` | — |
| `chat` | `ChatComponent` | `authGuard` | — |
| `**` | — | — | `login` |

- `authGuard` : laisse passer si `authService.isAuthenticated()` (signal `currentUser() !== null`). Sinon, si un access token est présent dans `localStorage`, appelle `authService.loadMe()` et laisse passer si l'utilisateur est rechargé, sinon redirige vers `/login`. Sans access token, redirige vers `/login`.
- `provideHttpClient(withInterceptors([authInterceptor]))` ; `provideRouter(routes)` ; `provideBrowserGlobalErrorListeners()`.
- `app.ts` (`App`) est le composant racine qui affiche `<router-outlet />` (voir `app.html`).

## 3. Authentification côté client (`AuthService`, intercepteur)

### Stockage

- Access token et refresh token dans `localStorage` sous `mario_access_token` et `mario_refresh_token` (risque XSS documenté dans [sécurité](../architecture/securite.md)).
- `_currentUser` : signal privé `PublicUser | null` ; exposés : `currentUser` (readonly), `isAuthenticated` (`computed(() => currentUser() !== null)`).

### Méthodes

| Méthode | Comportement |
|---|---|
| `login({email,password})` | `POST /api/auth/login` puis `handleAuthSuccess` (stocke les deux jetons + `user` dans le signal) |
| `register({email,username,password,avatar_key?})` | `POST /api/auth/register` puis `handleAuthSuccess` |
| `refresh()` | Sans refresh token → erreur `No refresh token available` ; sinon `POST /api/auth/refresh {refresh_token}` ; en succès stocke la nouvelle paire + `user` ; en erreur `clearSession()` et propage l'erreur |
| `loadMe()` | Sans access token → `of(null)` ; sinon `GET /api/users/me` et met à jour le signal ; en erreur `clearSession()` et `of(null)` |
| `getUserProfile(id)` | `GET /api/users/{id}` → `UserProfile` |
| `logout()` | Si refresh token présent : `POST /api/auth/logout {refresh_token}` en fire-and-forget (erreurs ignorées) ; puis `clearSession()` et navigation `/login` |
| `clearSession()` | Supprime les deux clés `localStorage` et met le signal utilisateur à `null` |

### `authInterceptor`

- Ajoute `Authorization: Bearer <access_token>` à toute requête sauf si l'URL contient `/auth/login`, `/auth/register` ou `/auth/refresh` (comparaison par sous-chaîne).
- Sur `401` hors endpoints d'auth, **si un refresh token existe** :
  - un seul refresh à la fois (`isRefreshing` module + `BehaviorSubject<string|null>`) ;
  - les requêtes concurrentes attendent le nouveau token ;
  - après succès, la requête d'origine est rejouée avec le nouveau Bearer ;
  - après échec du refresh, `clearSession()` et l'erreur est propagée.
- Limite : sur `401` sans refresh token, l'erreur remonte sans déconnexion automatique ni redirection.

### Modèles (`auth.model.ts`)

- `PublicUser { id, email, username, avatar_key, created_at?, updated_at? }`.
- `AuthTokensResponse { access_token, refresh_token, expires_in, user }` : le champ `token_type` renvoyé par le serveur est **ignoré** par le type front.
- `RegisterRequest`, `LoginRequest`, `UserProfile { id, username, avatar_key }`.

### Avatars (`avatars.ts`)

`AVATAR_OPTIONS` : `mario_default` (`/avatars/Mario.png`, libellé Mario), `luigi` (`/avatars/Luigi.png`), `peach` (`/avatars/Peach.jpg`), `toad` (`/avatars/Toad.jpeg`). `getAvatarByKey(key)` retourne l'option correspondante ou l'avatar par défaut (`mario_default`) si clé absente/inconnue. Les images sont servies depuis `front/public/avatars/`.

## 4. Écrans

### 4.1 Connexion (`LoginComponent`)

- Champs `email` (type email) et `password` (type password), obligatoires côté template ; validation locale : si l'un est vide → message `Veuillez renseigner votre email et votre mot de passe.` sans appel réseau.
- `loading` désactive le bouton (`Connexion...`).
- En succès : navigation `/chat`.
- En erreur : affiche `err.error.message` si présent (format `auth_service`) sinon `Identifiants invalides ou serveur indisponible.`.
- Lien vers `/register`.

### 4.2 Inscription (`RegisterComponent`)

- Champs `username`, `email`, `password`, `avatar_key` (select avec 4 clés : `mario_default`, `luigi`, `peach`, `toad`).
- Contrôle local : champs obligatoires non vides → sinon `Veuillez remplir tous les champs obligatoires.`. Aucune validation locale de longueur/format (c'est le serveur qui tranche).
- En succès : navigation `/chat` (session ouverte immédiatement).
- En erreur : affiche `err.error.message` (ex. `bad request: ...`, `email or username already exists`) sinon `Erreur lors de l'inscription.`.

### 4.3 Profil (`ProfileComponent`)

- Affiche l'avatar de l'utilisateur courant (`getAvatarByKey`), son nom d'utilisateur et les informations du compte lues depuis `authService.currentUser()`.
- Bouton « Retour » (`Location.back()`).
- **Lecture seule** sur `main` : aucun formulaire ne permet de modifier `username` ou `avatar_key`, alors que `PATCH /users/me` existe côté serveur. (Le formulaire d'édition existait peut-être dans `objectif` via `WorkspaceComponent` ; vérifier l'inventaire `objectif`.)

### 4.4 Chat (`ChatComponent` et sous-composants)

`ChatComponent` orchestre l'état via des signaux et des composants enfants :

| Sous-composant | Rôle / entrées-sorties principales |
|---|---|
| `community-sidebar` | Liste des communautés, formulaire de création, formulaire de rejoindre par code d'invitation |
| `channel-sidebar` | Liste des salons du salon courant, badges de non-lus, formulaire de création (si `canManage`), panneau paramètres communauté et code d'invitation |
| `community-settings` | Modification (`name`, `description`, `icon_key`, `is_public`) et suppression (owner), quitter (non-owner) |
| `channel-settings` | Modification/suppression d'un salon (owner/modérateur) |
| `community-invite` | Affichage du code et régénération (owner/modérateur) |
| `member-list` | Membres, présence, changement de rôle (owner), exclusion (owner/mod selon cible) |
| `message-list` / `message-item` | Messages, avatars, profils publics en cache, suppression (auteur/modérateur) |
| `message-input` | Saisie, envoi, indicateur « X is typing... », état `canPost` |
| `user-panel` | Utilisateur courant, point de connexion temps réel, déconnexion |

#### Chargement initial (`ngOnInit`)

1. Souscrit à `realtimeService.events$` (avec `takeUntilDestroyed`) puis appelle `realtimeService.connect()`.
2. `loadCommunities()` : appelle en parallèle `GET /api/communities/me` et `GET /api/communities?limit=50` ; fusionne par `id` (les communautés dont je suis membre prioritaire), puis sélectionne la première communauté si la liste n'est pas vide. En erreur : `Unable to load communities.`.
3. Démarre un intervalle de **10 secondes** qui appelle `refreshUnreadCounts()` et `refreshPresences()`.

`ngOnDestroy` : nettoie les timers de typing, déconnecte le WebSocket (`realtimeService.disconnect()`), arrête l'intervalle et invalide les requêtes en cours.

#### Sélection communauté (`selectCommunity`)

- Réinitialise les panneaux et compteurs ; incrémente des compteurs de requête pour ignorer les réponses obsolètes (`communityRequest`, `historyRequest`, …).
- Appelle `GET /communities/{id}/channels` puis `GET /communities/{id}/members`. Pour une communauté privée, recharge le détail via `GET /communities/{id}` (pour obtenir `invite_code`/`role`).
- En cas de `403` sur ces appels : `canJoin.set(community.is_public)`. Le template affiche alors un bouton **Join community** (qui appelle `POST /communities/{id}/join` puis resélectionne). Pour une communauté privée non membre, un message d'erreur générique s'affiche (`Unable to load community.`) — le parcours normal passe par le code d'invitation.
- Sélectionne automatiquement le premier salon s'il y en a.

#### Sélection salon (`selectChannel`)

- `realtimeService.watchChannel(channel.id)` (désabonne l'ancien, abonne le nouveau si connecté).
- `GET /api/channels/{id}/messages` (limite par défaut 50) ; les messages renvoyés du plus récent au plus ancien sont **inversés** pour un affichage chronologique.
- Les événements temps réel reçus pendant le chargement sont mis en file (`pendingEvents`) puis rejoués après l'historique.
- En `finally` : arrête l'état `loading` et appelle `markChannelAsRead()`.
- `refreshMessages()` resélectionne le salon courant.

#### Envoi / suppression de messages

- `sendMessage()` : `content = messageContent.trim()` ; refuse si vide, si `!canPost()`, ou si un envoi est en cours. `POST /api/channels/{id}/messages {content}` ; en succès ajoute le message s'il n'est pas déjà présent (dédoublonnage par `id`), vide le champ et marque le salon comme lu. En erreur : `Unable to send message.`.
- `canDelete(message)` : auteur du message ou `canModerate()` (owner/modérateur).
- `deleteMessage()` : `DELETE /api/channels/{id}/messages/{messageId}`, puis retire le message localement. En erreur : `Unable to delete message.`.

#### Read-state et non-lus

- `markChannelAsRead()` : ne fait rien si aucun message, si `loading()` ou si `document.visibilityState !== 'visible'`. Envoie `PUT /api/channels/{id}/read-state {message_id: dernierMessage.id}` puis rafraîchit les compteurs de non-lus. Les erreurs sont seulement journalisées (`console.warn`).
- `refreshUnreadCounts()` : pour **tous** les salons chargés, `GET /api/channels/{id}/unread-count` en parallèle (les erreurs par salon sont ignorées) ; les réponses obsolètes sont ignorées via `unreadRequest`.

#### Présence et frappe

- `refreshPresences()` (toutes les 10 s) interroge `GET /communities/{id}/presences` et remplit `presences: Record<userId, PresenceStatus>`.
- `onTyping()` : throttlé à un envoi toutes les **2 s**, uniquement si `canPost()` et WebSocket `connected()`, envoie `TYPING_START`.
- À la réception d'un `TypingStart` d'un autre utilisateur sur le salon courant : affiche « X is typing... » (`typingText`) pendant **5 s** (timer remis à zéro à chaque événement).
- Les événements `PresenceUpdate` mettent à jour la map locale de présence, mais le backend `main` n'en diffuse pas (voir [temps réel](../architecture/temps-reel.md)) : la présence affichée provient donc du polling HTTP.
- `canPost` : salon sélectionné et (`channel_type === 'discussion'` ou `canModerate()`).
- `canModerate` : rôle courant `owner` ou `moderator` (calculé à partir de la liste des membres).
- `currentRole`, `isOwner` : dérivés de la liste des membres et de l'utilisateur courant.

#### Profils publics

- Un `effect` collecte les `author_id` des messages, les `user_id` des membres et les utilisateurs en train de taper ; `loadUserProfiles` appelle `GET /api/users/{id}` pour les profils manquants et les met en cache dans `userProfiles` (dédoublonnage via `pendingProfiles`). En cas d'erreur, l'affichage retombe sur `User {8 premiers caractères de l'id}`.

#### Gestion communautés / salons / membres

- Création communauté (`POST /communities`) : ajoute la communauté en tête et la sélectionne ; erreur générique `Unable to create community.`.
- Rejoindre par invitation (`POST /invites/{code}/join`) : messages dédiés sur `404` (`Invalid invitation code.`) et `409` (`You are already a member of this community.`), sinon `Unable to join community.`. En succès, charge `GET /communities/{id}` puis sélectionne.
- Régénération d'invitation : met à jour `invite_code` dans la liste et la communauté sélectionnée.
- Mise à jour / suppression communauté et salon, changement de rôle, exclusion : actions réservées côté UI selon rôle (`isOwner`, `canModerate`) ; les erreurs sont génériques (souvent `Unable to ...`).
- La création de salon calcule `position = max(positions existantes) + 1`.
- La suppression de communauté demande confirmation via `window.confirm`.
- **Note** : les messages d'erreur du front sont en anglais et génériques ; le format d'erreur `ProblemDetails` de community (`detail`) n'est pas exploité (le front lit `err.error.message` uniquement pour l'auth). Les erreurs texte de chat ne sont pas affichées précisément.

## 5. `RealtimeService`

- Connexion : `new WebSocket(environment.wsBaseUrl + '/ws')` ; refuse si un socket existe déjà ou si aucun access token n'est présent.
- Signals exposés : `connected` (boolean), `error` (string).
- Flux `events$` : `Subject<RealtimeEvent>`.
- À la réception :
  - `HELLO` : démarre un `setInterval` envoyant `HEARTBEAT` toutes les `heartbeat_interval_ms` (30 000 ms côté serveur) puis envoie `IDENTIFY { token: accessToken }` ;
  - `READY` : `connected = true`, efface l'erreur, envoie `SUBSCRIBE { channel_id }` si un salon est mémorisé ;
  - `DISPATCH` : émet `d.event` sur `events$` ;
  - `ERROR` : `error = d.message` ;
  - `HEARTBEAT_ACK` : ignoré.
- Méthodes : `connect()`, `watchChannel(channelId | null)` (UNSUBSCRIBE/SUBSCRIBE), `sendTyping(channelId)`, `updatePresence(status)` (non utilisé dans `ChatComponent` sur `main`), `disconnect()`.
- **Pas de reconnexion automatique** : `onclose` nettoie heartbeat, `connected`, `socket` et s'arrête là ; l'utilisateur doit recharger la page pour se reconnecter. `onerror` positionne `error = 'WebSocket connection failed.'` ; un message non JSON positionne `Invalid WebSocket message.`.
- Types d'événements attendus (contrat `main`) :
  - `MessageCreate` : payload `Omit<Message, 'deleted_at'>` (`id`, `channel_id`, `author_id`, `content`, `created_at`) ;
  - `MessageDelete` : `{ message_id, channel_id }` ;
  - `TypingStart` : `{ channel_id, user_id, started_at }` ;
  - `PresenceUpdate` : `{ user_id, status, updated_at }`.
- `PresenceStatus` front : `'ONLINE' | 'IDLE' | 'DND' | 'OFFLINE'` (concat avec le backend Rust `SCREAMING_SNAKE_CASE`).
- Les événements `MessageCreate`/`MessageDelete` reçus pour un autre salon que le salon courant sont ignorés ; si `loading()` est vrai, ils sont mis en file.

## 6. Services HTTP et modèles

### `CommunityService` (base `/api`)

| Méthode | Endpoint |
|---|---|
| `getCommunities(limit=50, cursor?)` | `GET /communities?limit=&cursor=` |
| `getCommunity(id)` | `GET /communities/{id}` |
| `createCommunity(payload)` | `POST /communities` |
| `joinCommunity(id)` | `POST /communities/{id}/join` (corps `{}`) |
| `joinByInvite(code)` | `POST /invites/{encodeURIComponent(code)}/join` (corps `{}`) |
| `leaveCommunity(id)` | `DELETE /communities/{id}/leave` |
| `getChannels(communityId)` | `GET /communities/{id}/channels` |
| `createChannel(communityId, payload)` | `POST /communities/{id}/channels` |
| `getMembers(communityId)` | `GET /communities/{id}/members` |
| `getPresences(communityId)` | `GET /communities/{id}/presences` |
| `regenerateInvite(communityId)` | `POST /communities/{id}/invite/regenerate` |
| `updateCommunity(communityId, payload)` | `PATCH /communities/{id}` |
| `deleteCommunity(communityId)` | `DELETE /communities/{id}` |
| `updateChannel(channelId, payload)` | `PATCH /channels/{id}` |
| `deleteChannel(channelId)` | `DELETE /channels/{id}` |
| `updateMemberRole(communityId, userId, role)` | `PATCH /communities/{id}/members/{user_id}/role` |
| `kickMember(communityId, userId)` | `DELETE /communities/{id}/members/{user_id}` |
| `getMyCommunities()` | `GET /communities/me` |

### `ChatService` (base `/api`)

| Méthode | Endpoint |
|---|---|
| `getMessages(channelId, limit=50, before?)` | `GET /channels/{id}/messages?limit=&before=` |
| `createMessage(channelId, {content})` | `POST /channels/{id}/messages` |
| `deleteMessage(channelId, messageId)` | `DELETE /channels/{id}/messages/{messageId}` |
| `getReadState(channelId)` | `GET /channels/{id}/read-state` (`ReadState \| null`) |
| `updateReadState(channelId, {message_id})` | `PUT /channels/{id}/read-state` |
| `getUnreadCount(channelId)` | `GET /channels/{id}/unread-count` |

### Modèles et incohérences connues

- `Community.invite_code: string | null` alors que le serveur **omet** le champ (`skip_serializing_if`) quand il est `None` : le front reçoit `undefined` et non `null` (toléré par `?? null` dans le template, mais le contrat TypeScript est inexact).
- Être membre `role` n'est pas dans le type `Community` côté front ; le rôle est déduit de `GET .../members` et de la position de l'utilisateur courant.
- `UpdateChannelRequest` est défini **deux fois** : une classe vide dans `community.model.ts` et une interface complète dans `chat.model.ts` ; les services importent celle de `chat.model.ts`. La classe vide de `community.model.ts` est du code mort.
- `MemberPresence.status` est typé `'ONLINE' | 'IDLE' | 'DND' | 'OFFLINE'` (dupliqué avec `PresenceStatus` de `RealtimeService`).
- `AuthTokensResponse` omet `token_type` (sans impact fonctionnel).
- `PublicUser.created_at`/`updated_at` sont optionnels côté front alors que le serveur les envoie toujours.

## 7. Build et conteneur

- `front/Dockerfile` multi-étapes : `node:22-alpine` (builder : `npm ci`, `npm run build`) → `nginx:alpine` ; copie `nginx.conf` vers `/etc/nginx/conf.d/default.conf` et `dist/front/browser` vers `/usr/share/nginx/html` ; expose `80`.
- `nginx.conf` : SPA fallback `try_files $uri $uri/ /index.html` ; sert aussi les fichiers statiques (avatars dans `public/avatars` copiés dans le bundle).
- Aucun healthcheck dans le Dockerfile ni dans Compose pour le service `frontend`.

## 8. Matrice de statut

| Fonctionnalité | Statut | Précision |
|---|---|---|
| Connexion, inscription, session persistée, refresh automatique sur 401 | Implémenté (`main`) | File d'attente de refresh dans l'intercepteur |
| Guard des routes protégées | Implémenté (`main`) | Recharge `/users/me` si token présent |
| Chat : communautés, salons, messages, temps réel, frappe | Implémenté (`main`) | Reconnect WebSocket manuelle (pas d'auto-reconnexion) |
| Gestion communauté : création, rejoindre, invitation, réglages, membres | Implémenté (`main`) | UI conditionnée par rôle |
| Gestion salons : création, réglages, suppression | Implémenté (`main`) | |
| Non-lus, read-state, présence | Implémenté (`main`) | Polling 10 s ; read-state seulement onglet visible |
| Profil | Partiel (`main`) | Lecture seule ; pas d'édition |
| `WorkspaceComponent` `/app`, `UserService` cache, `api-error.ts` | Conçu non développé (`objectif`) | Voir [fonctionnalités non développées](../plans/fonctionnalites-non-developpees.md) |
| Messages d'erreur localisés/exploitables | Partiel | Génériques en anglais, n'exploite pas `ProblemDetails.detail` |
| `environment.production.ts` | Conçu non développé (`objectif`) | `main` n'a qu'un seul fichier d'environnement |
| Tests frontend pertinents | Écart / dette | `app.spec.ts` obsolète, aucun test métier |

## 9. Critères d'acceptation vérifiables

1. Sans jeton, naviguer vers `/chat` redirige vers `/login` ; avec un access token valide mais un signal utilisateur vide, la garde appelle `GET /api/users/me` et autorise l'accès si le profil est chargé.
2. Une requête API protégée reçoit `Authorization: Bearer <access_token>` ; les appels `/auth/login`, `/auth/register` et `/auth/refresh` n'en reçoivent pas.
3. Un `401` sur une requête protégée déclenche un seul `POST /api/auth/refresh`, puis la requête initiale est rejouée avec le nouveau jeton ; en cas d'échec, la session est vidée.
4. À l'inscription, le champ `avatar_key` envoie la clé sélectionnée parmi les 4 options ; en succès, l'utilisateur est redirigé vers `/chat`.
5. À la connexion au chat, le front ouvre `/ws`, répond au `HELLO` par `IDENTIFY` puis `SUBSCRIBE` au premier salon dès `READY`.
6. Envoyer un message l'affiche localement une seule fois et vide le champ ; un `MessageCreate` reçu pour le salon courant est ajouté sans doublon.
7. Changer de salon envoie `UNSUBSCRIBE` pour l'ancien puis `SUBSCRIBE` pour le nouveau, et inverse l'ordre de l'historique pour un affichage chronologique.
8. Le compteur de non-lus et la présence sont rafraîchis toutes les 10 s ; la mise à jour du read-state n'est envoyée que si l'onglet est visible.
9. La page `/profile` affiche l'avatar et le pseudo mais ne propose aucun formulaire d'édition.
