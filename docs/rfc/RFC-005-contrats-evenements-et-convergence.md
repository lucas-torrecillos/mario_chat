# RFC-005 — Contrats d'événements et convergence `main` / `objectif`

- **Statut** : Accepted (rétro-documentation de `main` + propositions de convergence)
- **Date** : 2026-12-15
- **Périmètre** : `shared/contracts`, `proto/realtime.proto`, `chat_service`, `community_service`, `front` (`models/chat.model.ts`, `RealtimeService`, `ChatComponent`/`WorkspaceComponent`)

## Résumé

La branche `objectif` (non fusionnée, commit `2d9de3b`) propose une évolution du contrat d'événements temps réel et de plusieurs DTO HTTP. Ces changements sont **incompatibles** avec le contrat sérialisé sur `main` : les noms de variantes et certains champs diffèrent. Ce RFC compare les deux contrats, inventorie les autres divergences d'API, et définit une procédure de convergence sans casser les clients existants.

## Comparaison des contrats temps réel

### `shared/contracts` — `RealtimeEvent`

| Aspect | `main` | `objectif` |
|---|---|---|
| Nom des variantes (tag `type`) | `PresenceUpdate`, `TypingStart`, `MessageCreate`, `MessageDelete` (PascalCase) | `PRESENCE_UPDATE`, `TYPING_START`, `MESSAGE_CREATED`, `MESSAGE_DELETED` (`rename_all = "SCREAMING_SNAKE_CASE"`) |
| Enveloppe | `{"type":"MessageCreate","payload":{...}}` | `{"type":"MESSAGE_CREATED","payload":{...}}` |
| Création de message | `MessageCreated { id, channel_id, author_id, content, created_at }` | `MessageCreated { message_id, channel_id, author_id, content, created_at }` |
| Suppression | `MessageDeleted { message_id, channel_id }` | `MessageDeleted { message_id, channel_id, author_id, deleted_by }` |
| Saisie | `TypingStart(TypingIndicator { channel_id, user_id, started_at })` | idem (nom de variante en SCREAMING_SNAKE_CASE) |
| Présence | `PresenceUpdate(PresenceUpdate { user_id, status, updated_at })`, `PresenceStatus` en `SCREAMING_SNAKE_CASE` | idem |

Conséquences :

- Le JSON émis par `chat_service` sur `main` (`{"type":"MessageCreate","payload":{"id":...}}`) **n'est pas reconnu** par le frontend `objectif` qui attend `type: 'MESSAGE_CREATED'` et `payload.message_id`.
- À l'inverse, un backend `objectif` ne serait pas compris par le `RealtimeService` de `main`.
- Les deux côtés doivent être migrés dans la même version (contrat partagé Rust + types TypeScript manuels).

### `proto/realtime.proto`

Le diff `main → objectif` ne modifie pas les messages gRPC (`PublishEventRequest { event_type, target, payload_json, trace_parent }`, `GetPresences`, `DisconnectUser`). Le champ `event_type` reste informatif côté serveur : `payload_json` est désérialisé en `RealtimeEvent` et sérialisé de nouveau tel quel dans le `DISPATCH`. Le changement de contrat Rust se propage donc automatiquement au WebSocket sans changement proto.

## Autres divergences `main` → `objectif` (backend et infra)

| Domaine | `main` | `objectif` |
|---|---|---|
| Auth config | `JWT_PRIVATE_KEY_PEM` / `JWT_PUBLIC_KEY_PEM`, `AUTH_HTTP_ADDR` défaut `8080:8080` | Support fichiers PEM (`*_FILE`, `JWT_PUBLIC_KEY_PATH` via `shared_auth::load_pem`), défaut `0.0.0.0:8081`, `CORS_ALLOWED_ORIGINS` |
| Auth service | pas de `/ready`, pas de shutdown | `/ready` + arrêt gracieux |
| Auth modèle | `UserProfile` (nom) | `PublicProfile` (même forme) |
| Community config | `Config` ne lit que `HOST`, `PORT`, `DATABASE_URL`, `JWT_PUBLIC_KEY_PEM`, `JWT_ISSUER`, `JWT_AUDIENCE` ; `REDIS_URL`, `GRPC_ADDR`, `INTERNAL_SERVICE_TOKEN`, `OTLP_ENDPOINT` sont lus ad hoc dans `main.rs`/middlewares ; aucun CORS | `INTERNAL_API_TOKEN` et `GRPC_INTERNAL_TOKEN` séparés, `CORS_ALLOWED_ORIGINS`, clés en fichiers (`load_pem`), `GRPC_ADDR`/`REDIS_URL` dans `Config`, audience par défaut `mario-chat` |
| Community invitations | `regenerate` autorisé sur publique ; public→privé sans code ; alias `/communities/me` et `/communities/mine` | `regenerate` refusé sur publique (`Public communities do not use invite codes`) ; public→privé génère un code ; seul `/communities/mine` subsiste |
| Community salons | `GET /communities/{id}/channels`, `PATCH /channels/{id}`, `DELETE /channels/{id}` | ajoute `GET /channels/{id}` (membre, `moderator_only` réservé au staff) |
| Community DTO / validation | `invite_code` omis si `None` ; `role` rempli uniquement en détail privé et sur `/communities/me` ; `icon_key` non validé | validation `icon_key` 1..64 ; code d'invitation masqué dans les listes et pour les non-staff ; `role` non renvoyé par la création |
| gRPC auth | `x-internal-token` uniquement | accepte `x-internal-token` **ou** `Authorization: Bearer` ; middleware `internal_auth.rs` |
| Chat | pas de `/ready` ni shutdown | `/ready` + shutdown gracieux |
| Événements | `MessageCreate`, `MessageDelete` | `MESSAGE_CREATED`, `MESSAGE_DELETED` avec `message_id`/`author_id`/`deleted_by` |
| Frontend | `ChatComponent` sur `/chat` | `WorkspaceComponent` sur `/app` (465 lignes TS + 229 HTML), helper `api-error.ts` + spec, `UserService` cache, `environment.production.ts`, routes `/app` par défaut, wildcard `/app` |
| Tests annoncés | 6 tests Rust, 1 spec obsolète | README annonce tests Rust/JWT/validation/invitations/front Vitest ; **Vitest n'est pas présent dans le diff `objectif`** |

Voir l'inventaire complet dans [`../plans/fonctionnalites-non-developpees.md`](../plans/fonctionnalites-non-developpees.md).

## Procédure de convergence proposée

### Option A — Adopter le contrat `objectif` (recommandée)

1. Fusionner/porter les changements de `shared/contracts` (`rename_all = "SCREAMING_SNAKE_CASE"`, `message_id`, `author_id`, `deleted_by`).
2. Mettre à jour simultanément les constructions dans `chat_service` (`MessageCreated`, `MessageDeleted` avec `deleted_by`), le serveur gRPC (aucun changement de code de sérialisation), et `RealtimeService` + `ChatComponent`/`WorkspaceComponent` côté Angular.
3. Prévoir une période de compatibilité si des clients `main` existent : le frontend peut accepter les deux formes (`type` et `message_id ?? id`) pendant une release, avec normalisation à la réception ; le serveur peut exposer une option de contrat transitoire.
4. Ajouter un test de sérialisation de référence (snapshot JSON) dans `shared/contracts` et un test côté TypeScript pour verrouiller les deux extrémités.

### Option B — Conserver le contrat `main` et adapter `objectif`

1. Ne pas changer les noms de variantes ; ajouter seulement `author_id`/`deleted_by` de façon optionnelle (`Option<Uuid>`, `skip_serializing_if`) et conserver `id`.
2. Adapter le `WorkspaceComponent` et `RealtimeService` d'`objectif` pour lire `MessageCreate`/`MessageDelete` et `payload.id`.

### Convergence des autres divergences

- **Secrets** : généraliser `shared_auth::load_pem` et les variables `*_FILE`/`JWT_PUBLIC_KEY_PATH` ; supprimer les défauts divergents (`auth_service`/`mario_chat`, port 8080).
- **Jetons internes** : décider entre un jeton unique et deux jetons séparés (`INTERNAL_API_TOKEN`, `GRPC_INTERNAL_TOKEN`) ; documenter la rotation et refuser un jeton vide.
- **Invariants métier** : reprendre de `objectif` la génération de code au passage public→privé et le refus de `regenerate` sur publique ; ajouter les endpoints salon manquants si le frontend `WorkspaceComponent` les utilise.
- **Exploitation** : reprendre `/ready`, shutdown gracieux, `CORS_ALLOWED_ORIGINS`, exposition réseau restreinte, dashboard Traefik protégé (voir RFC-006).
- **Frontend** : choisir entre `ChatComponent` (`/chat`) et `WorkspaceComponent` (`/app`) ; conserver `/chat` en redirection si l'URL change ; porter `api-error.ts` et `UserService` cache indépendamment.
- **Tests** : ne pas se fier aux affirmations du README `objectif` ; vérifier la présence réelle de Vitest et des tests avant de les annoncer.

## Risques

- Migration non coordonnée = messages temps réel silencieusement ignorés par le frontend (le `Subject` émet un type inconnu, aucun événement affiché).
- Les branches `objectif` et `main` ont divergé sur de nombreux fichiers ; un merge direct produira des conflits et des incohérences de compilation Rust.
- Le double contrat temporaire doit être retiré rapidement pour éviter la dette.

## Questions ouvertes

- Y a-t-il des clients hors dépôt à supporter ?
- Faut-il versionner le protocole WebSocket (champ `version` dans `HELLO`) pour les évolutions futures ?
