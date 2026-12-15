# RFC-002 — Communautés, rôles, salons et invitations

- **Statut** : Accepted (rétro-documentation de `main` + propositions de convergence)
- **Date** : 2026-12-15
- **Périmètre** : `community_service` (HTTP, permissions, invitations, presences), frontend espace de travail

## Résumé

`community_service` est le propriétaire des communautés, adhésions, rôles, salons et invitations. Ce RFC décrit le modèle et les règles réellement en vigueur sur `main`, puis les corrections proposées pour les incohérences fonctionnelles (annuaire, codes d'invitation, permissions internes).

## Modèle et règles sur `main`

### Entités

- **Communauté** : `name` (2..100 après trim), `description` (≤ 1000), `icon_key` (défaut `mushroom` ; borné 1..64 en base, mais non validé à l'écriture sur `main` ; `objectif` ajoute `validate_icon_key`), `is_public`, `invite_code` optionnel, `owner_id`, horodatages, suppression logique (`deleted_at`).
- **Adhésion** (`community_members`) : `(community_id, user_id, role)` avec `role ∈ {owner, moderator, member}`, suppression physique au départ.
- **Salon** (`channels`) : `name` (1..64, minuscules/chiffres/tirets), `channel_type ∈ {discussion, announcement}` (défaut `discussion`), `visibility ∈ {standard, moderator_only}` (défaut `standard`), `position` (défaut 0), suppression logique.
- **Création** : transactionnelle — la communauté, l'adhésion `owner` et un salon `general` (`discussion`, `standard`, position 0) sont créés ensemble.

### Rôles et permissions

| Action | Owner | Moderator | Member | Non-membre |
|---|---|---|---|---|
| Voir communauté publique | oui | oui | oui | oui (si authentifié, voir limites) |
| Voir communauté privée | oui | oui | oui | non (sauf détail via invitation) |
| Rejoindre publique | — | — | — | oui |
| Rejoindre privée via code | — | — | — | oui avec code valide |
| Modifier / supprimer communauté | oui | non | non | non |
| Générer/régénérer invitation | oui | oui | non | non |
| Changer un rôle (moderator/member) | oui | non | non | non |
| Exclure un membre | oui (mod/member) | oui (member uniquement) | non | non |
| Créer / modifier / supprimer salon | oui | oui | non | non |
| Lire salon `standard` | oui | oui | oui | non |
| Lire salon `moderator_only` | oui | oui | non | non |
| Poster dans `discussion` | oui | oui | oui (si abonné) | non |
| Poster dans `announcement` | oui | oui | non | non |
| Modérer les messages | oui | oui | non | non |

Les règles exactes de matrice sont dans [`../architecture/securite.md`](../architecture/securite.md) et les endpoints dans [`../specifications/community-service.md`](../specifications/community-service.md).

### Invitations

- Une communauté privée reçoit un `invite_code` aléatoire à la création ; une communauté publique n'en a pas.
- `POST /invites/{code}/join` ajoute l'utilisateur comme `member` (idempotent si déjà membre).
- `GET` du détail d'une communauté privée par un owner/modérateur expose `invite_code` ; les listes l'omettent (`skip_serializing_if`).
- `POST /communities/{id}/invite/regenerate` génère un nouveau code pour un owner **ou un modérateur** (un simple membre reçoit `403`).

### Réponses d'erreur

Format **ProblemDetails** `{type, title, status, detail}` avec préfixe `https://mario-chat.local/errors/` (voir [`../specifications/community-service.md`](../specifications/community-service.md)).

### API interne

- `GET /internal/channels/{channel_id}/permissions/{user_id}` protégé par `x-internal-token` (comparaison à temps constant, jeton lu à chaque requête) ;
- `GET /internal/communities/{community_id}/members/{user_id}`.

## Écarts et limites constatés

1. **Annuaire « public » mais authentifié** : `GET /communities` exige un JWT (`AuthUser`), donc un utilisateur non connecté ne peut pas parcourir les communautés publiques. Le frontend ne montre l'annuaire qu'après connexion.
2. **Frontend fusionne annuaire et adhésions** : le chat charge `/communities/me` et `/communities` puis fusionne, avec un signal `canJoin` et une gestion du 403 ; risque de doublons/incohérences de rôle. `objectif` expose `/communities/mine` (alias présent sur `main`) et un `WorkspaceComponent` dédié.
3. **`invite_code` nullable côté front** : `main` omet le champ quand il est `None`, alors que le modèle TypeScript le déclare `string | null` ; le front doit tolérer l'absence.
4. **Passage public → privé** : `PATCH` qui met `is_public=false` **ne génère pas** de code d'invitation, laissant une communauté privée sans code jusqu'à un appel manuel à `regenerate`.
5. **Régénération sur publique** : `regenerate_invite` fonctionne aussi sur une communauté publique, ce qui crée un code inutile ; `objectif` la refuse (`Public communities do not use invite codes`).
6. **Code visible dans les listes ?** Non : seules les réponses détail l'exposent ; le frontend qui n'ouvre pas le détail ne peut pas afficher le code.
7. **`GET /communities/me` et `/communities/mine`** : alias conservés ; `role` est rempli dans les listes utilisateur.
8. **Absence de pagination par défaut claire** : curseur `RFC3339|uuid`, limite 1..50 (défaut 20) sur les listes concernées ; le frontend charge sans paramètre explicite.
9. **Suppression logique sans cascade inter-services** : supprimer une communauté/salon ne supprime pas les messages dans `messaging_db` ; ils deviennent inaccessibles via permissions mais restent stockés.
10. **Endpoints internes exposés sur le port publié** : sur `main`, `community_service:8082` est publié sur l'hôte, donc `/internal/*` est joignable directement (protégé par le seul jeton interne).
11. **Télémétrie et configuration** : endpoint OTLP nommé `OTLP_ENDPOINT` (≠ `chat_service`), aucun CORS appliqué côté `community_service` sur `main` (`CORS_ALLOWED_ORIGINS` ajouté sur `objectif`) ; `Config` ne lit que `HOST`, `PORT`, `DATABASE_URL`, `JWT_PUBLIC_KEY_PEM`, `JWT_ISSUER`, `JWT_AUDIENCE` (les autres variables sont lues ad hoc dans `main.rs`/middlewares) ; arrêt gracieux limité à SIGINT/SIGTERM.
12. **Validation `icon_key` absente** : `CreateCommunityRequest.icon_key` et `UpdateCommunityRequest.icon_key` ne sont pas trimmés/bornés dans le service ; une valeur > 64 caractères échoue en erreur SQL `500` (contrainte base), une valeur vide est acceptée tant qu'elle tient dans la colonne. `objectif` ajoute une validation 1..64.
13. **Tests** : seuls 4 tests unitaires sur `resolve_invite_code` couvrent le domaine ; aucune intégration HTTP/SQL.

## Proposition de convergence

1. **Décider la politique d'annuaire** : soit rendre `GET /communities` public (lecture seule des communautés publiques), soit assumer l'authentification et retirer le mot « public » ambigu de la documentation ; aligner le frontend.
2. **Invitations cohérentes** : générer automatiquement un code lors du passage `public → private` (dans la même transaction), refuser `regenerate` sur une communauté publique, exposer `invite_code` uniquement aux owner/moderators dans le détail.
3. **Cohérence frontend** : utiliser `/communities/mine` pour « mes communautés » et `/communities` pour l'annuaire sans fusionner les rôles ; gérer l'absence d'`invite_code` (`string | null` réel).
4. **Permissions internes** : ajouter un cache court ou un contrat versionné ; aligner la lecture du jeton gRPC/HTTP (rotation à chaud) ; restreindre l'exposition des ports internes à `127.0.0.1` (déjà dans `objectif`).
5. **Nettoyage** : renommer `OTLP_ENDPOINT` en `OTEL_EXPORTER_OTLP_ENDPOINT`, remplacer les erreurs texte de `/health` par un format JSON homogène, ajouter `SIGINT` au shutdown.
6. **Tests** : tests d'intégration sur les transactions de création/suppression, les transitions public/privé, les autorisations par rôle et la validation des noms de salons.

## Alternatives envisagées

- **Rôles dans le JWT** : supprime l'API interne mais rend les changements de rôle non immédiats et expose les adhésions.
- **Réplication des rôles dans `messaging_db`** : découple chat de community mais impose une synchronisation par événements.
- **Invitations nominatives (table `invitations`)** : traçabilité et expiration, mais complexité supérieure au besoin actuel de code partagé.

## Questions ouvertes

- Un code d'invitation doit-il expirer ou être à usage unique (non sur `main`) ?
- Faut-il autoriser un modérateur à exclure un autre modérateur ? Le code `main` limite les actions sur l'owner mais la règle exacte entre modérateurs est à confirmer dans les tests.
- Quel sort réserver aux messages d'une communauté supprimée logiquement (purge, anonymisation) ?
