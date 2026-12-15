# ADR-003 — JWT RS256 et refresh tokens opaques rotatifs

- **Statut** : Accepté (rétro-documenté depuis `main`)
- **Date** : 2026-12-15

## Contexte

Les trois services doivent authentifier les requêtes sans appel synchrone à `auth_service`. Le frontend est une SPA ; les sessions doivent pouvoir expirer, être révoquées à la déconnexion et être rafraîchies sans redemander le mot de passe à chaque requête.

## Décision

- **Mots de passe** : hachage `Argon2::default()` (Argon2id, sel aléatoire, format PHC), vérification via `argon2`.
- **Access token** : JWT signé **RS256** par `auth_service` avec `JWT_PRIVATE_KEY_PEM`, vérifié par `shared_auth::JwtValidator` avec `JWT_PUBLIC_KEY_PEM` dans les trois services.
  - Claims : `sub` (UUID), `username`, `iss`, `aud`, `iat`, `exp`.
  - Durée : `ACCESS_TOKEN_TTL_SECS` (défaut 900 s).
  - Validation : algorithme RS256, signature, `exp`, `iss`, `aud` et présence de `sub`/`exp`/`iss`/`aud`.
- **Refresh token** : chaîne opaque aléatoire de 32 octets encodée en hexadécimal, stockée en base uniquement sous forme de **SHA-256 hexadécimal** dans `refresh_tokens.token_hash`, avec `user_id`, `expires_at`, `revoked_at`, `created_at`.
  - Durée : `REFRESH_TOKEN_TTL_DAYS` (défaut 7 jours).
  - **Rotation** : `POST /auth/refresh` vérifie un jeton non révoqué et non expiré, marque l'ancien `revoked_at = NOW()`, puis insère et retourne une nouvelle paire.
  - **Transport** : le refresh token est renvoyé dans le corps JSON avec l'access token ; le frontend les stocke tous deux dans `localStorage` (`mario_access_token`, `mario_refresh_token`). Aucun cookie n'est utilisé sur `main`.
- **Déconnexion** : `POST /auth/logout` révoque le refresh token fourni (corps JSON requis, par exemple `{}` ou `{"refresh_token":"..."}`).
- **Rate limiting login** : compteur Redis `auth:login_attempts:{email}`, seuil `LOGIN_MAX_ATTEMPTS` (défaut 5), fenêtre `LOGIN_WINDOW_SECS` (défaut 300 s), fail-open en cas d'erreur Redis.

## Alternatives envisagées

- **Sessions opaques en Redis** : révocation immédiate et simple, mais chaque requête exige un appel ou un chargement Redis côté services et ne démontre pas la validation stateless RS256.
- **JWT symétriques HS256** : plus simples, mais imposent de partager le secret de signature avec tous les services.
- **Access tokens opaques** : même inconvénient de stockage centralisé.
- **Refresh token en cookie `HttpOnly`** : plus résistant au XSS, mais nécessite une configuration CORS/credentials plus fine ; le README `auth_service` l'affirme à tort, le code de `main` ne l'implémente pas.

## Conséquences

### Positives

- Les services vérifient l'access token localement, sans dépendre de `auth_service` pour chaque requête.
- Les refresh tokens sont inutilisables en cas de fuite de la base (hash SHA-256 seulement).
- Rotation systématique à chaque rafraîchissement.

### Négatives / risques

- **Stockage `localStorage`** : accessible au JavaScript de la page, donc vulnérable en cas de XSS.
- **Rotation non atomique** : `find_valid_refresh_token` puis `revoke_refresh_token_by_id` ne sont pas dans une transaction verrouillée ; deux refresh concurrents peuvent réussir tous les deux. De plus, aucun mécanisme de détection de réutilisation/révocation de famille n'existe.
- **Révocation incomplète** : un access token reste valide jusqu'à son `exp` après déconnexion ou suppression d'un compte.
- **Code mort ES256** : `auth_service` tente un repli `from_ec_pem`/`ES256` incohérent avec l'en-tête `RS256` imposé ; à nettoyer.
- **Logout exige un corps JSON** : un appel sans corps échoue au niveau de l'extracteur Axum.
- **Rate limiting limité** : uniquement sur login, par email, sans limite sur register/refresh et fail-open si Redis est indisponible.
