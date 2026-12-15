# ADR-005 — Découpage community/chat et API interne de permissions

- **Statut** : Accepté (rétro-documenté depuis `main`)
- **Date** : 2026-12-15

## Contexte

Les communautés, salons, rôles et adhésions sont des données de `community_service` ; les messages, l'historique et les états de lecture sont des données de `chat_service`. Pour savoir si un utilisateur peut lire, publier ou modérer un message, `chat_service` a besoin des rôles et de la visibilité du salon, sans posséder ces tables.

## Décision

- Séparer strictement les responsabilités :
  - `community_service` possède `communities`, `community_members`, `channels` et décide des permissions ;
  - `chat_service` possède `messages`, `read_states`, l'historique paginé et les compteurs de non-lus.
- Exposer dans `community_service` des **endpoints internes** protégés par `x-internal-token` :
  - `GET /internal/channels/{channel_id}/permissions/{user_id}` : retourne `{community_id, channel_id, user_id, is_member, role, can_read, can_post, can_moderate_messages}` ;
  - `GET /internal/communities/{community_id}/members/{user_id}` : retourne `{is_member, role}` (présent sur `main`, non appelé par `chat_service`).
- Calculer les permissions ainsi :
  - `is_member` = adhésion existante, salon et communauté non supprimés ;
  - `is_staff` = rôle `owner` ou `moderator` ;
  - `can_read = is_member && (visibilité == standard || is_staff)` ;
  - `can_post = can_read && (type == discussion || is_staff)` ;
  - `can_moderate_messages = is_staff`.
- `chat_service` appelle l'endpoint de permissions **avant chaque opération** (création, historique, suppression, read-state, non-lus) avec un client `reqwest` (timeouts 2 s connexion / 5 s requête) et l'en-tête `x-internal-token = INTERNAL_SERVICE_TOKEN`. Il vérifie en plus que `channel_id` et `user_id` de la réponse correspondent à la demande.
- Convertir les échecs : 404 communauté → `404 Channel not found` ; 401/403 (sur `objectif`) ou autre statut → `502` ; connexion impossible → `503 Community Service unavailable`.
- Protéger les routes internes HTTP par un middleware qui lit `INTERNAL_SERVICE_TOKEN` **à chaque requête** et compare à temps constant ; protéger gRPC par un intercepteur qui charge le jeton **au démarrage**.

## Alternatives envisagées

- **Inclure les rôles dans le JWT** : économise un appel, mais le token devient long, les changements de rôle ne sont pas pris en compte avant expiration et le JWT divulguerait l'appartenance à toutes les communautés.
- **Dupliquer les rôles dans `messaging_db`** : supprime l'appel synchrone, mais impose une synchronisation complexe (événements/outbox) et deux sources de vérité.
- **Base partagée avec jointures** : contredit ADR-002 et le découpage de propriété.
- **API publique `/communities/...` appelée par le chat** : mélange trafic utilisateur et service-à-service, et exige de propager l'identité utilisateur.

## Conséquences

### Positives

- Une seule source de vérité pour les rôles et permissions ; `chat_service` ne stocke aucun rôle.
- Les Routes `/internal/*` ne sont pas exposées par Traefik (mais restent joignables depuis le réseau Docker et, sur `main`, via le port publié de `community_service`).
- Les réponses de permissions sont vérifiées contre la demande, ce qui limite les erreurs de routage.

### Négatives / risques

- **Couplage synchrone** : chaque requête de message dépend de la disponibilité de `community_service` ; une panne renvoie `503`/`502` côté chat.
- **Latence** : un aller-retour HTTP supplémentaire par opération, sans cache.
- **Jetons dupliqués** : `INTERNAL_SERVICE_TOKEN` est lu à chaque requête HTTP mais figé au démarrage pour gRPC ; une rotation à chaud du secret désynchronise HTTP et gRPC.
- **Surface d'attaque** : `auth_service:8081` et `community_service:8082` sont publiés sur l'hôte sur `main` ; le jeton interne doit être robuste et `.env.example` le laisse vide.
- Les routes `/internal/*` renvoient le format `ProblemDetails` de `community_service` ; `chat_service` ne lit que le statut et le corps JSON des permissions.
