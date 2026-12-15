# RFC-001 — Authentification, sessions et profil

- **Statut** : Accepted (rétro-documentation de `main` + propositions de convergence)
- **Date** : 2026-12-15
- **Périmètre** : `auth_service`, `shared/auth`, `front` (stockage des jetons, guard, intercepteur)

## Résumé

Ce RFC fixe le comportement attendu du service d'identité et liste les écarts constatés sur `main` par rapport aux objectifs de sécurité. Il couvre : inscription, connexion, émission et rotation des jetons, déconnexion, profil et contrôle d'accès côté client.

## État implémenté sur `main`

### Endpoints (`auth_service`)

| Méthode | Route | Auth | Réponse |
|---|---|---|---|
| `GET` | `/health` | non | `200 {"status":"ok","service":"auth_service"}` |
| `POST` | `/auth/register` | non | `201` + `AuthTokensResponse` (session ouverte immédiatement) |
| `POST` | `/auth/login` | non | `200 AuthResponse` |
| `POST` | `/auth/refresh` | non | `200 AuthResponse` |
| `POST` | `/auth/logout` | non | `204`, corps JSON obligatoire (`{}` ou `{"refresh_token":"..."}`) |
| `GET` | `/users/me` | Bearer | `200 PublicUser` |
| `PATCH` | `/users/me` | Bearer | `200 PublicUser` |
| `GET` | `/users/{user_id}` | Bearer | `200 PublicProfile {id, username, avatar_key}` |

Détail des DTO et validations : voir [`../specifications/auth-service.md`](../specifications/auth-service.md).

### Décisions de conception appliquées

- Mots de passe hachés avec **Argon2id** (sel aléatoire, format PHC).
- Access token **JWT RS256**, claims `sub`, `username`, `iss`, `aud`, `iat`, `exp`, durée `ACCESS_TOKEN_TTL_SECS` (900 s par défaut), `iss` par défaut `mario-chat-auth`, `aud` par défaut `mario-chat-services`.
- Refresh token opaque de 32 octets hexadécimaux, stocké **haché en SHA-256** dans `refresh_tokens.token_hash`, durée `REFRESH_TOKEN_TTL_DAYS` (7 jours), rotation à chaque `refresh`.
- Rate limiting login dans Redis : clé `auth:login_attempts:{email}`, max 5 tentatives sur 300 s, fail-open en cas d'erreur Redis.
- Validation centralisée des jetons dans `shared/auth` (`JwtValidator`).
- Frontend : jetons stockés dans `localStorage`, intercepteur qui rafraîchit sur 401 (file d'attente unique), guard sur `/chat` et `/profile`.

### Validations

| Champ | Règle |
|---|---|
| `email` | trim + minuscules, contient `@` et `.`, longueur ≤ 255 octets, unicité |
| `username` | trim, 3..50 octets, unicité (aucune restriction de caractères ni normalisation Unicode) |
| `password` | 8..128 octets |
| `avatar_key` | trim, valeur par défaut `mario_default` à l'inscription ; non validée contre la liste `AVATAR_OPTIONS` du frontend (seule la longueur 1..100 est contrôlée au `PATCH`) |
| `PATCH /users/me` | tous les champs optionnels ; si aucun fourni, l'utilisateur est renvoyé sans modification ; `username` revalidé 3..50, `avatar_key` trim 1..100 |

## Écarts et limites constatés

1. **README `back/auth_service/README.md` faux** : il annonce des cookies, `avatar_url`, `custom_status`, la variable `SERVER_PORT`, des clés privées RSA lues dans un fichier et un refresh token « non rotatif » ou stocké en clair ; `main` utilise un corps JSON, `avatar_key`, `AUTH_HTTP_ADDR`, `JWT_PRIVATE_KEY_PEM` et la rotation.
2. **Refresh non atomique** : `find_valid_refresh_token` puis `revoke_refresh_token_by_id` ne sont pas protégés par une transaction/verrou ; deux requêtes concurrentes peuvent révoquer puis renouveler avec le même jeton. Aucune détection de réutilisation (révocation de famille) n'existe.
3. **Logout fragile** : `POST /auth/logout` exige un corps JSON décodable ; un appel sans `Content-Type: application/json` ou sans corps échoue. Un jeton absent du corps ne révoque rien (`204` tout de même).
4. **Pas de rate limiting** sur `register` ni `refresh` ; clé de login basée sur l'email fourni, donc un attaquant peut verrouiller un compte ou contourner en variant la casse si la normalisation n'est pas appliquée partout.
5. **Aucune révocation des access tokens** : après logout, l'access token reste valide jusqu'à son `exp`.
6. **Code mort ES256** : le repli de génération de jeton (`from_ec_pem`/`ES256`) est incohérent avec la validation RS256 et n'est jamais atteint.
7. **Validateur JWT dans `community_service`** : le validateur réellement utilisé (HTTP + WS) est construit par `ws::session::load_jwt_validator` avec des défauts `auth_service` / `mario_chat` et un repli fichier `JWT_PUBLIC_KEY_PATH`, contrairement aux défauts `mario-chat-auth` / `mario-chat-services` de `Config`. Voir [`../architecture/temps-reel.md`](../architecture/temps-reel.md).
8. **Configuration** : `AUTH_HTTP_ADDR` par défaut `0.0.0.0:8080` alors que Compose positionne `8081` ; `AUTH_GRPC_ADDR` existe mais aucun serveur gRPC n'est démarré ; `.env.example` a `JWT_AUDIENCE=mario-chat` et `INTERNAL_SERVICE_TOKEN=` vide.
9. **Télémétrie absente** : `auth_service` n'initialise pas `shared/telemetry` et n'a pas de shutdown gracieux ni de probe `/ready`.
10. **Profil en lecture seule sur `main`** : le frontend affiche les informations du compte mais n'expose pas de formulaire d'édition alors que `PATCH /users/me` existe.
11. **Frontend** : pas de renouvellement proactif (uniquement sur 401) ; en cas d'échec du refresh la session est effacée sans notification ; pas de gestion multi-onglets.
12. **Validation partielle** : les longueurs sont comptées en octets (`len()`) et non en caractères ; `username` accepte tout caractère (espaces internes, emojis, caractères de contrôle) et n'est pas normalisé Unicode/casse ; à l'inscription `avatar_key` n'est pas vérifiée contre `AVATAR_OPTIONS` (le frontend retombe sur l'avatar par défaut seulement à l'affichage).

## Proposition de convergence

1. **Transaction de rotation** : dans une transaction SQL, `SELECT ... FOR UPDATE` sur le jeton, vérifier `revoked_at IS NULL AND expires_at > NOW()`, marquer révoqué puis insérer le nouveau jeton. Ajouter `replaced_by` / `family_id` et, en cas de réutilisation d'un jeton déjà révoqué, révoquer toute la famille (détection de vol).
2. **Logout** : rendre le corps optionnel (`Option<Json<LogoutRequest>>`), révoquer tous les jetons de la session/famille fournie, sinon répondre `400` explicite ; côté frontend, envoyer systématiquement le refresh token.
3. **Rate limiting** : ajouter des limites sur `register` (par IP) et `refresh` (par jeton/IP), normaliser l'email avant la clé Redis, passer en échec fermé configurable.
4. **Nettoyage** : supprimer le repli ES256, harmoniser `AUTH_HTTP_ADDR` (8081 partout), supprimer `AUTH_GRPC_ADDR` s'il reste inutilisé, initialiser `shared/telemetry`, ajouter `GET /ready` (vérifie PostgreSQL + Redis) et un arrêt gracieux.
5. **Validation** : restreindre les caractères autorisés pour `username` (par ex. `^[a-zA-Z0-9_-]{3,50}$`), valider `avatar_key` contre une liste partagée, compter les longueurs en caractères pour les messages utilisateur tout en conservant une borne en octets pour Argon2.
6. **Frontend** : ajouter un formulaire d'édition de profil (`PATCH /users/me`), un rafraîchissement anticipé basé sur `exp`, et un traitement d'erreur utilisateur.
7. **Documentation** : réécrire `back/auth_service/README.md` ou le remplacer par un renvoi vers cette documentation.

## Alternatives envisagées

- **Refresh token en cookie `HttpOnly` + CSRF token** : réduit l'exposition au XSS, mais demande une configuration CORS `credentials`, SameSite et une implémentation frontend dédiée.
- **Sessions opaques** : révocation immédiate mais coût par requête et perte de la validation stateless RS256.
- **Bibliothèque d'identity provider externe (Keycloak, Ory)** : fonctionnalités complètes, mais surdimensionné pour le projet et contraire à l'objectif pédagogique.

## Questions ouvertes

- Faut-il conserver la compatibilité avec les jetons déjà émis lors du durcissement du refresh (fenêtre de transition) ?
- Quel niveau de vérification d'email est attendu (aucun sur `main`) ?
- Le profil doit-il permettre la suppression de compte, et avec quelles règles de rétention/anonymisation côté chat et communauté (pas de FK inter-bases) ?
