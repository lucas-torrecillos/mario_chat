# RFC-003 — Messagerie, historique et états de lecture

- **Statut** : Accepted (rétro-documentation de `main` + propositions de convergence)
- **Date** : 2026-12-15
- **Périmètre** : `chat_service`, appels internes de permissions, `front` (composant chat)

## Résumé

`chat_service` stocke les messages et les états de lecture dans `messaging_db` et s'appuie sur `community_service` pour toute décision de permission. Ce RFC documente le comportement exact de `main`, les limites de l'API, et propose un plan de durcissement et d'extension.

## État implémenté sur `main`

### Endpoints

| Méthode | Route | Permission nécessaire | Réponse |
|---|---|---|---|
| `GET` | `/health` | non (vérifie la base) | `200` / erreur texte |
| `GET` | `/channels/{id}/messages` | `can_read` | `200` liste de messages (limit 1..100, défaut 50, curseur `before` UUID) |
| `POST` | `/channels/{id}/messages` | `can_post` | `201` message créé ; publie `MessageCreate` en gRPC (best-effort) |
| `DELETE` | `/channels/{id}/messages/{message_id}` | auteur ou `can_moderate_messages` | `204` ; suppression logique ; publie `MessageDelete` (best-effort) |
| `GET` | `/channels/{id}/read-state` | `can_read` | `200` état ou `null` si absent |
| `PUT` | `/channels/{id}/read-state` | `can_read` | `200` état (upsert monotone) |
| `GET` | `/channels/{id}/unread-count` | `can_read` | `200` compteur |

### Règles métier

- **Contenu** : trim, non vide, maximum 2000 caractères ; le contenu stocké est le texte trimé.
- **Suppression** : auteur du message ou utilisateur avec `can_moderate_messages` ; suppression logique via `deleted_at` (les messages supprimés ne sont plus retournés par l'historique ni comptés).
- **Read state** : `PUT` valide que `last_read_message_id` est un message **actif du salon demandé** ; l'état est monotone (on ne recule jamais : si le message fourni est antérieur ou égal à l'état existant, l'état existant est renvoyé inchangé).
- **Unread count** : nombre de messages actifs du salon créés après le `last_read_message_id` de l'état utilisateur (ou tous les messages actifs si aucun état).
- **Historique** : tri du plus récent au plus ancien, filtre `created_at`/`id` avant le curseur `before`.
- **Permissions** : chaque opération appelle `GET {COMMUNITY_SERVICE_URL}/internal/channels/{channel_id}/permissions/{user_id}` avec `x-internal-token`, timeouts 2 s/5 s. Mapping des erreurs : 404 → `404 Channel not found` ; réponse incohérente (mauvais channel/user) → `502` ; connexion impossible → `503 Community Service unavailable`.
- **Format d'erreur** : texte brut (ex. `401 Invalid or expired token`, `403 Forbidden`), pas de JSON uniforme.
- **Événements** : `POST`/`DELETE` publient vers `community_service` via gRPC (`PublishEvent`, `Target::ChannelId`) ; un échec est logué en warning sans faire échouer la requête HTTP.

### Configuration

- `DATABASE_URL`, `JWT_PUBLIC_KEY_PEM`, `JWT_ISSUER`, `JWT_AUDIENCE`, `COMMUNITY_SERVICE_URL`, `REALTIME_SERVICE_URL`, `INTERNAL_SERVICE_TOKEN`, `HOST`/`PORT` (8083 par défaut), `OTEL_EXPORTER_OTLP_ENDPOINT`, `RUST_LOG`.
- Pas de serveur gRPC entrant, pas de shutdown gracieux sur `main` (ajouté dans `objectif`).

## Écarts et limites constatés

1. **Couplage synchrone fort** : chaque requête (lecture incluse) dépend de `community_service` ; une latence ou une panne de celui-ci dégrade tout le chat.
2. **Format d'erreur non structuré** : texte brut, codes non uniformes, difficile à consommer par le frontend (qui affiche parfois des messages génériques).
3. **Événements best-effort** : si gRPC ou Redis échoue, le message est enregistré mais n'est pas diffusé en temps réel ; pas d'outbox ni de retry. Le client doit recharger l'historique.
4. **`MessageDelete` incomplet** : le payload `main` (`{message_id, channel_id}`) ne contient pas `author_id`/`deleted_by`, alors que le frontend `objectif` les attend ; voir RFC-005.
5. **`read-state` sans contrôle de progression explicite** : l'upsert est monotone mais aucune transaction/verrou n'empêche deux `PUT` concurrents de s'écraser ; le calcul d'antériorité repose sur l'ordre des messages.
6. **`unread-count` potentiellement coûteux** : comptage par requête sans index dédié documenté (voir [`../architecture/modele-donnees.md`](../architecture/modele-donnees.md) pour les index existants).
7. **Pas de pagination retournée structurée** : le client reçoit une liste et doit utiliser le premier/dernier message comme curseur ; le frontend charge les 50 derniers sans « charger plus ».
8. **Pas de réactions, édition, pièces jointes, threads, mentions** : hors périmètre de `main` et non conçus dans `objectif` non plus.
9. **Validation minime** : pas de limite de fréquence par utilisateur (spam), pas de filtrage de contenu, longueur en caractères (pas en octets).
10. **Profil absent** : les messages ne contiennent que `author_id` ; l'affichage du nom/avatar nécessite des appels `/users/{id}` non groupés (pas d'enrichissement côté serveur).
11. **Tests** : aucun test dans `chat_service` sur `main`.
12. **Dette d'API** : `GET /read-state` renvoie littéralement `null` (JSON) quand rien n'existe, ce qui impose un traitement spécifique côté client.

## Proposition de convergence

1. **Résilience** : introduire un cache local court des permissions (TTL quelques secondes) ou un cache Redis invalidé par événement ; circuit breaker sur `community_service` ; messages d'erreur JSON homogènes (`ProblemDetails` ou format aligné).
2. **Fiabilité des événements** : publier via une table outbox dans `messaging_db` + relais asynchrone avec retry/DLQ, ou au minimum journaliser les échecs et exposer une métrique.
3. **Contrat d'événement enrichi** : adopter `MessageCreated {message_id, channel_id, author_id, content, created_at}` et `MessageDeleted {message_id, channel_id, author_id, deleted_by}` (aligné `objectif`), avec migration coordonnée du frontend (RFC-005).
4. **Read-state atomique** : faire l'upsert en une requête SQL conditionnelle (`WHERE excluded.last_read_message_id` plus récent) ou dans une transaction ; valider l'appartenance du message au salon dans la même requête.
5. **API** : renvoyer un objet `{items, next_cursor}` pour l'historique, ajouter un endpoint d'édition (`PATCH`), limiter le débit de création de messages par utilisateur (Redis), borner la taille en octets.
6. **Observabilité** : ajouter `/ready`, un shutdown gracieux, des traces propagées via gRPC (`trace_parent`) et les en-têtes HTTP internes.
7. **Tests** : tests d'intégration des permissions, de la suppression par auteur/modérateur, de la monotonie des read-states et des compteurs non lus.

## Alternatives envisagées

- **Historique complet côté client** : simple mais non scalable et ne règle pas les read-states.
- **Compteurs non lus en Redis** : plus rapide mais source de vérité double et perte au redémarrage si non persisté.
- **Stockage des messages dans une base NoSQL** : adapté au volume mais perd les transactions et l'écosystème SQLx déjà en place.

## Questions ouvertes

- Faut-il conserver les messages supprimés logiquement pour audit/modération ou les purger après délai ?
- L'édition de message doit-elle être autorisée à l'auteur uniquement, avec quel historique ?
- Quel contrat d'enrichissement (username/avatar) côté serveur sans créer de dépendance forte vers `auth_service` ?
