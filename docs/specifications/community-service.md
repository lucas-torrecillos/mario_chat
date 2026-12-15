# Spécification — `community_service`

- **Statut global** : Implémenté (`main`) avec des limites et plusieurs comportements contre-intuitifs à connaître (listés explicitement).
- **Sources** : `back/community_service/src/*`, `back/community_service/migrations/*`, `back/shared/contracts/src/lib.rs`, `back/proto/realtime.proto`.
- **Documents liés** : [RFC-002](../rfc/RFC-002-communautes-roles-salons-invitations.md), [RFC-004](../rfc/RFC-004-temps-reel.md), [temps réel](../architecture/temps-reel.md), [modèle de données](../architecture/modele-donnees.md), [sécurité](../architecture/securite.md).

Ce service cumule trois rôles :

1. API HTTP des communautés, membres, invitations, salons et présence ;
2. API interne consommée par `chat_service` (`x-internal-token`) ;
3. serveur temps réel : WebSocket `/ws`, présence Redis, bus Redis Pub/Sub et serveur gRPC `RealtimeService`.

Le détail du protocole temps réel et du gRPC est dans [`../architecture/temps-reel.md`](../architecture/temps-reel.md) ; cette spécification fixe les contrats HTTP, les règles métier et les statuts.

## 1. Configuration

### 1.1 Champs de `Config` (`Config::from_env`)

| Variable | Obligatoire | Défaut | Rôle |
|---|---|---|---|
| `HOST` | non | `0.0.0.0` | Adresse d'écoute HTTP |
| `PORT` | non | `8082` | Port HTTP |
| `DATABASE_URL` | oui | — | PostgreSQL `community_db` |
| `JWT_PUBLIC_KEY_PEM` | oui | — | Clé publique de vérification des JWT |
| `JWT_ISSUER` | non | `mario-chat-auth` | Issuer attendu (HTTP) |
| `JWT_AUDIENCE` | non | `mario-chat-services` | Audience attendue (HTTP) |

### 1.2 Variables lues hors `Config` (ad hoc)

| Variable | Obligatoire | Défaut | Où elle est lue / rôle |
|---|---|---|---|
| `REDIS_URL` | non | `redis://127.0.0.1:6379` | `main.rs` : présence, Pub/Sub, `/ready` |
| `GRPC_ADDR` | non | `0.0.0.0:50051` | `main.rs` : adresse du serveur gRPC |
| `INTERNAL_SERVICE_TOKEN` | non dans `Config` | chaîne vide | Middleware HTTP interne et intercepteur gRPC (comparés en temps constant) |
| `OTLP_ENDPOINT` | non | désactivé | `main.rs` : si non vide, initialise OpenTelemetry (`community_service`) sinon logs JSON |
| `RUST_LOG` | non | `info` | Filtre des logs JSON (mode sans OTLP) |
| `JWT_PUBLIC_KEY_PATH` | non | — | Repli de `ws::session::load_jwt_validator` si `JWT_PUBLIC_KEY_PEM` absent |

**Point critique (`main`) — double validateur JWT** : `main.rs` construit d'abord un `JwtValidator` avec `Config` (issuer/audience par défaut `mario-chat-auth` / `mario-chat-services`), puis **l'écrase** par `ws::session::load_jwt_validator()`. Ce second validateur lit `JWT_PUBLIC_KEY_PEM` ou `JWT_PUBLIC_KEY_PATH`, avec des défauts **différents** : `JWT_ISSUER` défaut `auth_service`, `JWT_AUDIENCE` défaut `mario_chat`. C'est ce validateur écrasé qui sert au WebSocket **et** au middleware HTTP `AuthUser`. En Docker Compose, les variables `JWT_ISSUER`/`JWT_AUDIENCE` étant définies, l'écart est masqué ; en lancement local sans ces variables, la vérification échoue. Voir [écarts](../plans/ecarts-documentation-et-dette.md).

Aucun CORS n'est configuré dans `community_service` sur `main`.

## 2. Modèle de données (`community_db`)

Enums PostgreSQL : `community_role` (`owner`, `moderator`, `member`), `channel_type` (`discussion`, `announcement`), `channel_visibility` (`standard`, `moderator_only`).

### `communities`

| Colonne | Contrainte |
|---|---|
| `id` | `UUID PRIMARY KEY` |
| `name` | `VARCHAR(100)`, `CHECK` longueur `trim` 2..100 |
| `description` | `TEXT`, `CHECK` longueur ≤ 1000 |
| `icon_key` | `VARCHAR(64) NOT NULL DEFAULT 'mushroom'` |
| `is_public` | `BOOLEAN NOT NULL DEFAULT TRUE` |
| `invite_code` | `VARCHAR(16) UNIQUE NULL` |
| `owner_id` | `UUID NOT NULL` (aucune FK inter-bases vers `users`) |
| `deleted_at` | `TIMESTAMPTZ NULL` (suppression logique) |
| `created_at`, `updated_at` | `TIMESTAMPTZ NOT NULL DEFAULT NOW()` |

### `community_members`

- Clé primaire composite `(community_id, user_id)` ; `community_id` FK → `communities(id) ON DELETE CASCADE`.
- `role community_role NOT NULL DEFAULT 'member'`, `joined_at TIMESTAMPTZ NOT NULL DEFAULT NOW()`.
- Aucune FK vers `identity_db.users` : un `user_id` est accepté sans vérifier son existence.

### `channels`

| Colonne | Contrainte |
|---|---|
| `id` | `UUID PRIMARY KEY` |
| `community_id` | FK → `communities(id) ON DELETE CASCADE` |
| `name` | `VARCHAR(64)`, `CHECK` regex `^[a-z0-9][a-z0-9-]{0,62}[a-z0-9]?$` |
| `channel_type` | `channel_type NOT NULL DEFAULT 'discussion'` |
| `visibility` | `channel_visibility NOT NULL DEFAULT 'standard'` |
| `position` | `INTEGER NOT NULL DEFAULT 0` |
| `deleted_at` | `TIMESTAMPTZ NULL` (suppression logique) |
| `created_at`, `updated_at` | `TIMESTAMPTZ NOT NULL DEFAULT NOW()` |

Index unique partiel sur `(community_id, name)` pour les salons actifs (`deleted_at IS NULL`) + index d'ordre.

## 3. Règles transverses

### 3.1 Authentification HTTP (`AuthUser`)

- En-tête `Authorization: Bearer <token>` obligatoire sur **toutes** les routes `/communities*`, `/invites*`, `/channels*` et `/communities/{id}/presences`. En particulier, `GET /communities` (annuaire public) exige un JWT valide sur `main`, alors que le résultat ne dépend pas de l'utilisateur.
- Erreurs `401` au format `ProblemDetails` :
  - en-tête absent : `"Missing Authorization header"` ;
  - schéma différent de `Bearer ` : `"Invalid Authorization scheme"` ;
  - validateur absent : `"JWT validator not initialized"` ;
  - jeton invalide/expiré : `"Invalid or expired token"`.

### 3.2 Format d'erreur (`ProblemDetails`)

```json
{
  "type": "https://mario-chat.local/errors/{bad-request|unauthorized|forbidden|not-found|conflict|internal}",
  "title": "Bad Request | Unauthorized | Forbidden | Not Found | Conflict | Internal Server Error",
  "status": 400,
  "detail": "message"
}
```

- `500` : le détail est toujours `"An unexpected error occurred"` ; l'erreur réelle est journalisée via `tracing::error!`.
- `sqlx::Error::RowNotFound` → `404` `"Resource not found"`.
- Violations SQL autres (y compris `23505` sur un salon ou `22001` sur `icon_key` trop long) → `500` générique, pas de mapping `409` systématique.

### 3.3 Rôles et permissions

| Rôle | Droits synthétiques |
|---|---|
| `owner` | Tous : modifier/supprimer la communauté, gérer rôles et salons, exclure modérateurs et membres, régénérer l'invitation, voir code d'invitation |
| `moderator` | Gérer les salons, régénérer l'invitation, exclure les membres simples, voir code d'invitation en privé, modérer les messages (`can_moderate_messages`) |
| `member` | Lire la communauté/ses salons standards, poster dans les salons `discussion`, lire la liste des membres, publier sa présence |

Le rôle `owner` est attribué à la création de la communauté et ne peut être ni retiré ni transféré via l'API (`update_role` le refuse).

### 3.4 Communautés privées et `invite_code`

- Code généré à la création **uniquement** si `is_public == false` : `Uuid::new_v4().simple().to_string()[..8].to_uppercase()` (8 caractères hexadécimaux majuscules).
- `CommunityResponse.invite_code` est sérialisé avec `skip_serializing_if = "Option::is_none"` : le champ **disparaît** du JSON quand il vaut `None`.
- Le code n'est exposé que :
  - pour une communauté privée,
  - à l'owner ou à un modérateur,
  - et seulement sur les réponses « détail » (`GET /communities/{id}`, création, mise à jour).
- Il est systématiquement masqué dans l'annuaire `GET /communities` et dans `GET /communities/me|mine` (même pour l'owner).
- **Écart** : une communauté publique passée en privée via `PATCH` ne reçoit pas de nouveau code d'invitation (le champ reste `NULL`) ; `POST /communities/{id}/invite/regenerate` fonctionne aussi sur une communauté publique et écrit un code.

### 3.5 `role` dans les réponses communauté

- `GET /communities/{id}` : le rôle de l'appelant n'est calculé que pour une communauté **privée** (et si l'appelant en est membre). Une communauté publique renvoie donc `role` absent même pour son owner.
- `GET /communities/me` et `/communities/mine` : `role` est toujours renseigné pour chaque communauté (public ou privée).
- `GET /communities` (annuaire) : ni `role` ni `invite_code`.

## 4. Endpoints HTTP publics (JWT utilisateur)

### 4.1 Communautés — `api/communities.rs`

| Méthode | Route | Auth | Succès |
|---|---|---|---|
| `POST` | `/communities` | JWT | `201` + `CommunityResponse` |
| `GET` | `/communities?cursor=&limit=` | JWT | `200` + `PaginatedCommunitiesResponse` |
| `GET` | `/communities/me` | JWT | `200` + `Vec<CommunityResponse>` |
| `GET` | `/communities/mine` | JWT | `200` + `Vec<CommunityResponse>` (alias exact de `/me`) |
| `GET` | `/communities/{id}` | JWT | `200` + `CommunityResponse` |
| `PATCH` | `/communities/{id}` | JWT (owner) | `200` + `CommunityResponse` |
| `DELETE` | `/communities/{id}` | JWT (owner) | `204` (soft delete) |

#### `POST /communities`

Corps `CreateCommunityRequest` :

```json
{
  "name": "Royaume Champignon",
  "description": "La communauté des plombiers",
  "icon_key": "mushroom",
  "is_public": true
}
```

- `description` : défaut `""` si absent. `is_public` : défaut `true`. `icon_key` : défaut `"mushroom"` s'il est absent ; **non validé** sur `main` (ni longueur, ni liste blanche) — une valeur > 64 caractères provoque une erreur SQL `22001` → `500` générique.
- Validations :
  - `name` : `trim()` puis 2..100 **caractères** (`chars().count()`), sinon `400 "Community name must be between 2 and 100 characters"`.
  - `description` : ≤ 1000 caractères, **non trimmée** (stockée telle quelle), sinon `400 "Community description must be at most 1000 characters"`.
- Transaction : insertion de la communauté, ajout de l'appelant comme membre `owner`, création du salon `general` (`discussion`, `standard`, position `0`). Si `is_public == false`, génération d'un `invite_code`.
- Réponse : `201` avec `role: "owner"` et, si privée, `invite_code`.

#### `GET /communities` (annuaire public)

- Paramètres de requête : `cursor` (optionnel), `limit` (optionnel, défaut `20`, borné à `1..50` par `clamp` — une valeur hors bornes est ramenée dans l'intervalle, pas rejetée).
- Filtre : communautés non supprimées et `is_public = true`, triées par `created_at DESC, id DESC`.
- Curseur : chaîne `"<RFC3339>|<uuid>"` (par ex. `2026-12-15T10:00:00+00:00|<uuid>`). Erreurs `400` :
  - sans `|` : `"Invalid pagination cursor"` ;
  - timestamp invalide : `"Invalid cursor timestamp"` ;
  - UUID invalide : `"Invalid cursor id"`.
- Pagination : lecture de `limit + 1` lignes ; `next_cursor` non nul seulement s'il reste des éléments, formaté `created_at.to_rfc3339() + "|" + id`.
- Réponse : `PaginatedCommunitiesResponse { items: CommunityResponse[], next_cursor: Option<String> }`. Aucun `role` ni `invite_code`. `member_count` est calculé par requête.

#### `GET /communities/me` et `GET /communities/mine`

- Renvoie les communautés non supprimées dont l'appelant est membre, avec `role` renseigné, `invite_code` absent.

#### `GET /communities/{id}`

- Communauté supprimée ou inexistante → `404 "Community not found"`.
- Communauté privée et appelant ni owner ni membre → `403 "Private community access denied"`.
- Communauté publique : accessible à tout utilisateur authentifié ; `role` absent.

#### `PATCH /communities/{id}`

- Appelant non owner → `403 "Only the community owner can update community settings"` (communautés inexistantes/supprimées → `404` avant ce contrôle via `get_by_id`).
- Corps `UpdateCommunityRequest` : tous champs optionnels (`name`, `description`, `icon_key`, `is_public`).
- Mêmes validations que la création pour `name` et `description` lorsqu'ils sont fournis. `icon_key` n'est toujours pas validé.
- **Écart** : passage `is_public: true → false` sans génération de code d'invitation.
- Réponse `200` + `CommunityResponse` (avec `role` et `invite_code` éventuel calculés pour l'owner).

#### `DELETE /communities/{id}`

- Non owner → `403 "Only the community owner can delete this community"`.
- Suppression logique (`deleted_at = NOW()`), réponse `204`.

### 4.2 Membres, invitations, présence — `api/members.rs`

| Méthode | Route | Auth | Succès |
|---|---|---|---|
| `POST` | `/communities/{id}/join` | JWT | `201 MemberResponse` |
| `POST` | `/invites/{code}/join` | JWT | `201 MemberResponse` |
| `DELETE` | `/communities/{id}/leave` | JWT | `204` |
| `POST` | `/communities/{id}/invite/regenerate` | JWT (owner/mod) | `200 InviteCodeResponse` |
| `GET` | `/communities/{id}/members` | JWT (membre) | `200 Vec<MemberResponse>` |
| `PATCH` | `/communities/{id}/members/{user_id}/role` | JWT (owner) | `200 MemberResponse` |
| `DELETE` | `/communities/{id}/members/{user_id}` | JWT (owner/mod selon cible) | `204` |
| `GET` | `/communities/{id}/presences` | JWT (membre) | `200 Vec<PresenceUpdate>` |

#### `POST /communities/{id}/join` (adhésion publique)

- Communauté inexistante/supprimée → `404`.
- Communauté privée → `403 "Private communities require an invitation code"`.
- Déjà membre → `409 "User is already a member of this community"`.
- Sinon ajout avec rôle `member` et `201`.

#### `POST /invites/{code}/join` (adhésion par invitation)

- `code` normalisé `trim` + majuscules.
- Code inconnu (ou communauté supprimée) → `404 "Invalid invitation code"`.
- Déjà membre → `409 "User is already a member of this community"`.
- Sinon ajout rôle `member`, `201`. Fonctionne aussi avec un code d'une communauté publique si un code existe.

#### `DELETE /communities/{id}/leave`

- Communauté inexistante/supprimée → `404`.
- Non membre → `404 "User is not a member of this community"`.
- Owner → `400 "Community owner cannot leave without deleting the community"`.
- Sinon suppression de l'adhésion, `204`.

#### `POST /communities/{id}/invite/regenerate`

- Communauté inexistante/supprimée → `404`.
- Acteur non membre → `403 "Not a member of this community"`.
- Acteur `member` → `403 "Only owners or moderators can regenerate invitation codes"`.
- Ne vérifie **pas** si la communauté est publique : génère et enregistre un nouveau code dans tous les cas.
- Réponse `200 InviteCodeResponse { community_id, invite_code }`.

#### `GET /communities/{id}/members`

- Seuls les membres peuvent lister : sinon `403 "Only community members can view the member list"`.
- Tri : owner, puis moderator, puis member ; à rôle égal, `joined_at ASC`.
- `MemberResponse { community_id, user_id, role, joined_at }`.

#### `PATCH /communities/{id}/members/{user_id}/role`

- Corps : `{"role": "owner" | "moderator" | "member"}`.
- Acteur non membre → `403 "Not a member of this community"`.
- Acteur non owner → `403 "Only the community owner can appoint or revoke moderators"`.
- Cible = acteur lui-même **ou** rôle demandé = `owner` → `400 "Cannot assign or modify the owner role"` (empêche aussi de rétrograder l'owner).
- Cible absente des membres → `404 "Membership not found"` (via `RowNotFound`).
- Sinon mise à jour et `200` avec `MemberResponse`.

#### `DELETE /communities/{id}/members/{user_id}` (exclusion)

- Cible = acteur → `400 "Use the leave endpoint instead of kicking yourself"`.
- Acteur non membre → `403 "Not a member of this community"`.
- Cible absente → `404 "Target user is not a member"`.
- Matrice :
  - owner peut exclure `moderator` ou `member` ;
  - moderator peut exclure `member` uniquement, sinon `403 "Moderators can only kick regular members"` ;
  - tout autre cas → `403 "Insufficient permissions to kick this member"`.
- Réponse `204`.

#### `GET /communities/{id}/presences`

- Réutilise `list_members` (donc réservé aux membres, `403` sinon).
- Pour chaque membre, lit Redis via `PresenceManager::get_presence` (statut `OFFLINE` et `updated_at = Utc::now()` si clé absente/invalide).
- Réponse : tableau de `PresenceUpdate { user_id, status, updated_at }` avec `status` en `SCREAMING_SNAKE_CASE` (`ONLINE`, `IDLE`, `DND`, `OFFLINE`).

### 4.3 Salons — `api/channels.rs`

| Méthode | Route | Auth | Succès |
|---|---|---|---|
| `GET` | `/communities/{id}/channels` | JWT (membre) | `200 Vec<ChannelResponse>` |
| `POST` | `/communities/{id}/channels` | JWT (owner/mod) | `201 ChannelResponse` |
| `PATCH` | `/channels/{id}` | JWT (owner/mod) | `200 ChannelResponse` |
| `DELETE` | `/channels/{id}` | JWT (owner/mod) | `204` (soft delete) |

`CreateChannelRequest` : `name` (requis), `channel_type` (défaut `discussion`), `visibility` (défaut `standard`), `position` (optionnel, défaut `0`).
`UpdateChannelRequest` : tous optionnels (`name`, `channel_type`, `visibility`, `position`).

#### Validation du nom de salon

- `trim()` + minuscules ; longueur en **octets** 1..64 ; caractères autorisés `[a-z0-9-]` uniquement ; ne peut commencer ni finir par `-`.
- Sinon `400 "Channel name must be 1..64 lowercase alphanumeric or hyphen characters"`.
- Doublon de nom actif dans la même communauté → violation d'index unique → `409 "A channel with this name already exists in the community"` (mapping spécifique dans le dépôt). Vérifier le code exact dans `channel_repo` si le message diffère.

#### Liste `GET /communities/{id}/channels`

- Communauté inexistante/supprimée → `404`.
- Non membre → `403 "Not a member of this community"`.
- Les salons `moderator_only` sont masqués aux `member` ; visibles pour owner/moderator. Tri par `position` puis creation (voir dépôt `channel_repo`).

#### Création / modification / suppression

- `create` vérifie l'existence de la communauté puis `require_staff` :
  - non membre → `403 "Not a member of this community"` ;
  - membre simple → `403 "Only owners or moderators can manage channels"`.
- `update`/`delete` chargent le salon (`404 "Channel not found"` si absent/supprimé), puis `require_staff` sur sa communauté.
- `delete` fait un soft delete (`deleted_at = NOW()`), `204`.
- `ChannelResponse` : `{ id, community_id, name, channel_type, visibility, position, created_at, updated_at }`.

## 5. API interne (HTTP et gRPC)

### 5.1 Authentification interne HTTP

- Middleware `require_internal_token` appliqué aux routes `/internal/*`.
- Lit `INTERNAL_SERVICE_TOKEN` **à chaque requête**. Si vide → `401 "Internal service token not configured"`.
- En-tête attendu : `x-internal-token` (insensible à la casse HTTP). Absent → `401 "Missing X-Internal-Token header"`. Valeur différente → `401 "Invalid X-Internal-Token header"`.
- Comparaison en temps constant (`constant_time_eq`, testée unitairement).
- Erreurs au format `ProblemDetails`.

### 5.2 `GET /internal/channels/{channel_id}/permissions/{user_id}`

- Réponse `200 ChannelPermissionsResponse` :

```json
{
  "community_id": "<uuid>",
  "channel_id": "<uuid>",
  "user_id": "<uuid>",
  "is_member": true,
  "role": "member",
  "can_read": true,
  "can_post": true,
  "can_moderate_messages": false
}
```

- Si le salon ou sa communauté est inexistant/supprimé → `404` (via `RowNotFound`).
- Formules :
  - `is_member = role.is_some()` ;
  - `can_read = is_member && (visibility == standard || role ∈ {owner, moderator})` ;
  - `can_post = can_read && (channel_type == discussion || role ∈ {owner, moderator})` ;
  - `can_moderate_messages = role ∈ {owner, moderator}`.
- Consommé par `chat_service` à chaque requête messages/read-state.

### 5.3 `GET /internal/communities/{community_id}/members/{user_id}`

- Réponse `200 { "is_member": bool, "role": "owner|moderator|member" | null }`.
- Vérifie que la communauté n'est pas supprimée. Utilisé pour les contrôles d'adhésion internes ; non utilisé par `chat_service` sur `main`.

### 5.4 gRPC `RealtimeService` (`GRPC_ADDR`, défaut `0.0.0.0:50051`)

Voir [`../architecture/temps-reel.md`](../architecture/temps-reel.md) pour le détail complet. Points contractuels :

- Intercepteur `InternalTokenInterceptor` : metadata `x-internal-token` égale à `INTERNAL_SERVICE_TOKEN` chargé au démarrage (comparaison temps constant). Si le token configuré est vide, un avertissement est loggé et les appels sont rejetés (`unauthenticated`).
- `PublishEvent(PublishEventRequest { event_type, target, payload_json, trace_parent })` :
  - `payload_json` désérialisé en `RealtimeEvent` ; échec → `invalid_argument` ;
  - cible `ChannelId` → publication Redis `channel:{uuid}` ;
  - cible `GuildId` → simple log debug, réponse `delivered: true` (non implémenté) ;
  - cible `UserId` → `DISPATCH` direct aux sessions locales de l'utilisateur (sans fermeture) ;
  - cible `None` → `invalid_argument` ;
  - réponse `PublishEventResponse { delivered: true }` (sauf erreur). `event_type` et `trace_parent` ne sont pas utilisés pour le routage/la trace.
- `GetPresences(GetPresencesRequest { user_ids })` → `GetPresencesResponse { presences: Vec<UserPresence { user_id, status, updated_at_unix }> }`.
- `DisconnectUser(DisconnectUserRequest { user_id, reason })` → supprime les sessions **locales** de l'utilisateur (drop du sender, pas de trame WebSocket `close`) et renvoie `sessions_closed`.

## 6. WebSocket `/ws` (résumé contractuel)

- Connexion sans JWT HTTP ; le premier message serveur est `HELLO { heartbeat_interval_ms: 30000 }`.
- Timeout heartbeat : 45 s sans aucune activité (texte, Ping/Pong) → fermeture. Chaque message texte valide réinitialise le compteur.
- Messages client (`{"op":"...", "d": {...}}`) : `IDENTIFY`, `HEARTBEAT`, `SUBSCRIBE`, `UNSUBSCRIBE`, `PRESENCE_UPDATE`, `TYPING_START`.
- Messages serveur (`{"op":"...", "d": ...}`) : `HELLO`, `HEARTBEAT_ACK`, `READY`, `DISPATCH { event, extra? }`, `ERROR { message }`.
- `IDENTIFY { token }` valide le JWT (validateur décrit en § 1.2), marque la session, passe la présence à `ONLINE` (TTL 45 s) et répond `READY { user_id }`. Erreurs : `"Token JWT invalide ou expiré"`, `"Authentification JWT indisponible côté serveur"`.
- `SUBSCRIBE { channel_id }` exige d'être identifié (`"Authentification requise avant Subscribe"`) et vérifie en SQL l'accès au salon (membre, ou staff pour `moderator_only`) : refus `"Accès refusé à ce salon"`, erreur SQL `"Erreur interne lors de la vérification des droits"`.
- `TYPING_START { channel_id }` exige authentification + abonnement (`"Authentification requise avant TypingStart"` / `"Abonnement au salon requis avant TypingStart"`) puis publie un `RealtimeEvent::TypingStart` sur `channel:{channel_id}`.
- `PRESENCE_UPDATE { status }` exige authentification (`"Authentification requise avant PresenceUpdate"`), écrit la présence dans Redis (`Offline` → suppression de clé, sinon TTL 45 s), erreur Redis → `ERROR "Impossible de mettre à jour la présence"`. **Aucun événement n'est diffusé aux autres clients.**
- Déconnexion : passe l'utilisateur à `OFFLINE` (supprime la clé) même s'il a d'autres sessions ouvertes (limite multi-session).
- Limite : `UNSUBSCRIBE` fonctionne même sans authentification ; `PRESENCE_UPDATE` n'émet pas de `DISPATCH`.
- Les événements `MessageCreate`/`MessageDelete` proviennent de `chat_service` via gRPC puis Redis Pub/Sub ; le listener ne se reconnecte pas automatiquement en cas de coupure Redis.

## 7. Observabilité et cycle de vie

- **Logs** : JSON via `tracing_subscriber` (filtre `RUST_LOG`, défaut `info`) ou OpenTelemetry si `OTLP_ENDPOINT` non vide (`shared_telemetry::init_telemetry("community_service", endpoint)`).
- **Probes** :
  - `GET /health` → `200` texte `"Community Service is alive"` (sans dépendance).
  - `GET /ready` → vérifie PostgreSQL (`SELECT 1`) puis Redis (`PING`). Réponses texte :
    - `200 "Community Service is ready"` ;
    - `503 "Database unavailable"` ;
    - `503 "Redis unavailable"` (y compris réponse PING inattendue).
- **Arrêt gracieux** : `SIGINT`/Ctrl+C et `SIGTERM` (Unix) via `with_graceful_shutdown`.
- **Migrations** : `connect_and_migrate` au démarrage.

## 8. Matrice de statut

| Élément | Statut | Précision |
|---|---|---|
| CRUD communautés, annuaire paginé, mes communautés | Implémenté (`main`) | Annuaire exige un JWT |
| Adhésion publique / par invitation, quitter, exclure, rôles | Implémenté (`main`) | |
| Invitation : génération, régénération, masquage | Partiel (`main`) | Pas de code généré au passage public→privé ; regenerate accepté sur publique |
| Salons : liste, création, modification, suppression | Implémenté (`main`) | Pas de `GET /channels/{id}` sur `main` |
| API interne permissions / adhésion, token temps constant | Implémenté (`main`) | Token lu par requête |
| Présence Redis + `GET /communities/{id}/presences` | Implémenté (`main`) | TTL 45 s ; pas de diffusion WS lors de `PRESENCE_UPDATE` |
| WebSocket `/ws`, heartbeat, subscribe, typing | Implémenté (`main`) | Voir [temps réel](../architecture/temps-reel.md) |
| gRPC `RealtimeService` | Partiel (`main`) | `GuildId` non implémenté mais `delivered=true` |
| Health / readiness | Implémenté (`main`) | `/ready` vérifie DB + Redis |
| Arrêt gracieux HTTP | Implémenté (`main`) | Le serveur gRPC reste une tâche détachée |
| Télémétrie OTLP | Partiel (`main`) | `OTLP_ENDPOINT` non propagé par Compose |
| CORS | Non implémenté | Aucun CORS sur `community_service` |
| `GET /channels/{id}`, validation `icon_key` 1..64, refus regenerate sur publique, séparation des tokens internes, CORS configurable | Conçu non développé (`objectif`) | Voir [fonctionnalités non développées](../plans/fonctionnalites-non-developpees.md) |
| Double validateur JWT aux défauts divergents | Écart / dette | Voir § 1.2 |

## 9. Critères d'acceptation vérifiables

1. `POST /communities` avec `is_public: false` renvoie `201` avec un `invite_code` de 8 caractères majuscules, l'appelant `owner` et un salon `general` créé.
2. `GET /communities` sans JWT renvoie `401` au format `ProblemDetails` ; avec JWT, renvoie uniquement les communautés publiques non supprimées, sans `invite_code` ni `role`.
3. `POST /communities/{id}/join` sur une communauté privée renvoie `403` avec `detail: "Private communities require an invitation code"`.
4. `PATCH /communities/{id}/members/{uid}/role` par un modérateur renvoie `403` ; par l'owner avec `role: "owner"` renvoie `400`.
5. Un membre ne voit pas les salons `moderator_only` dans `GET /communities/{id}/channels` ; un modérateur les voit.
6. `GET /internal/channels/{id}/permissions/{uid}` sans `x-internal-token` renvoie `401` et avec le bon token renvoie les booléens de permission conformes aux formules § 5.2.
7. `GET /ready` renvoie `503 "Redis unavailable"` si Redis est arrêté alors que PostgreSQL répond.
8. Un client WebSocket reçoit `HELLO` immédiatement à la connexion, puis `READY { user_id }` après `IDENTIFY` avec un JWT valide.
