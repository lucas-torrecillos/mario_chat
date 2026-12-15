# Spécification — `auth_service`

- **Statut global** : Implémenté (`main`) avec des limites (voir sections « Partiel » et « Écart / dette »).
- **Sources** : `back/auth_service/src/*`, `back/auth_service/migrations/*`, `back/shared/auth/src/lib.rs`, `back/auth_service/Dockerfile`.
- **Documents liés** : [RFC-001](../rfc/RFC-001-authentification-sessions-profil.md), [ADR-003](../decisions/ADR-003-jwt-rs256-et-refresh-rotatif.md), [ADR-009](../decisions/ADR-009-configuration-secrets-env.md), [modèle de données](../architecture/modele-donnees.md), [sécurité](../architecture/securite.md), [écarts et dette](../plans/ecarts-documentation-et-dette.md).

## 1. Rôle et périmètre

`auth_service` gère l'identité des utilisateurs : inscription, connexion, émission et rotation des jetons, déconnexion, lecture et mise à jour du profil. Il possède la base `identity_db` et utilise Redis pour le rate limiting des échecs de connexion. Il signe les jetons d'accès JWT en RS256 ; les autres services les vérifient avec la clé publique.

Le service **n'expose pas** de serveur gRPC malgré la présence de `AUTH_GRPC_ADDR` dans sa configuration : cette variable est lue mais jamais utilisée.

## 2. Configuration

| Variable | Obligatoire | Défaut dans le code | Usage réel |
|---|---|---|---|
| `DATABASE_URL` | oui | — | Connexion PostgreSQL `identity_db` (pool max 10 connexions) |
| `REDIS_URL` | oui | — | Client Redis pour le rate limiting |
| `JWT_PRIVATE_KEY_PEM` | oui | — | Clé privée PEM pour signer les access tokens |
| `JWT_PUBLIC_KEY_PEM` | oui | — | Clé publique PEM pour vérifier les access tokens sur `/users/*` |
| `JWT_ISSUER` | non | `mario-chat-auth` | Claim `iss` émis et attendu |
| `JWT_AUDIENCE` | non | `mario-chat-services` | Claim `aud` émis et attendu |
| `AUTH_HTTP_ADDR` | non | `0.0.0.0:8080` | Adresse d'écoute HTTP ; Compose force `0.0.0.0:8081` |
| `AUTH_GRPC_ADDR` | non | `0.0.0.0:50051` | **Lue mais inutilisée** (pas de serveur gRPC) |
| `ACCESS_TOKEN_TTL_SECS` | non | `900` | Durée de vie de l'access token (secondes) |
| `REFRESH_TOKEN_TTL_DAYS` | non | `7` | Durée de vie du refresh token (jours) |
| `LOGIN_MAX_ATTEMPTS` | non | `5` | Seuil d'échecs de connexion avant `429` |
| `LOGIN_WINDOW_SECS` | non | `300` | Fenêtre de comptage des échecs (secondes) |
| `RUST_LOG` | non | `info,auth_service=debug` | Filtre des logs JSON |

Aucune variable `CORS_ALLOWED_ORIGINS` n'existe sur `main`. Le CORS est codé en dur dans `main.rs` pour exactement deux origines : `http://localhost:4200` et `http://localhost:8080`, avec les méthodes `GET, POST, PUT, PATCH, DELETE, OPTIONS` et les en-têtes `Content-Type, Authorization, Accept`.

### Partiel / Conçu non développé (`objectif`)

- `objectif` ajoute `CORS_ALLOWED_ORIGINS`, le support des clés PEM en fichiers (`*_FILE`, `JWT_PUBLIC_KEY_PATH` via `shared_auth::load_pem`), le port par défaut `8081`, `GET /ready` et l'arrêt gracieux. Sur `main`, rien de tout cela n'est implémenté.

## 3. Modèle de données (`identity_db`)

### Table `users`

| Colonne | Type / contrainte | Remarque |
|---|---|---|
| `id` | `UUID PRIMARY KEY DEFAULT gen_random_uuid()` | |
| `email` | `VARCHAR(255) NOT NULL UNIQUE` | Stocké en minuscules après `trim` |
| `username` | `VARCHAR(50) NOT NULL UNIQUE` | Stocké après `trim` |
| `password_hash` | `TEXT NOT NULL` | Hash Argon2id (format PHC) |
| `avatar_key` | `VARCHAR(100) NOT NULL DEFAULT 'mario_default'` | Chaîne libre côté serveur |
| `created_at` / `updated_at` | `TIMESTAMPTZ NOT NULL DEFAULT NOW()` | |

### Table `refresh_tokens`

| Colonne | Type / contrainte | Remarque |
|---|---|---|
| `id` | `UUID PRIMARY KEY` | |
| `user_id` | `UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE` | |
| `token_hash` | `VARCHAR(64) NOT NULL UNIQUE` | SHA-256 hexadécimal du refresh token brut |
| `expires_at` | `TIMESTAMPTZ NOT NULL` | |
| `revoked_at` | `TIMESTAMPTZ NULL` | Renseigné à la rotation ou au logout |
| `created_at` | `TIMESTAMPTZ NOT NULL DEFAULT NOW()` | |

Le token de rafraîchissement brut n'est **jamais** stocké en clair : il est constitué de 32 octets aléatoires encodés en hexadécimal (64 caractères) et seul son hash SHA-256 est persisté.

## 4. Endpoints HTTP

Préfixe public via Traefik : `/api/auth/*` et `/api/users/*` (le middleware `strip-api-prefix` retire `/api`). En direct sur le service, les routes sont sans préfixe `/api`.

### 4.1 `GET /health`

- **Auth** : aucune.
- **Réponse** : `200` `{"status":"ok","service":"auth_service"}`.
- **Partiel** : ne vérifie ni PostgreSQL ni Redis ; aucun endpoint `/ready` sur `main`.

### 4.2 `POST /auth/register`

- **Auth** : aucune.
- **Corps JSON** :

```json
{
  "email": "mario@example.com",
  "username": "mario",
  "password": "motdepasse",
  "avatar_key": "Mario"
}
```

`avatar_key` est optionnel ; s'il est absent, vide après `trim` ou composé d'espaces, la valeur `mario_default` est utilisée. Il n'y a **aucune validation** sur la clé d'avatar à l'inscription (une chaîne arbitraire est acceptée).

- **Validations** (dans l'ordre, avant insertion) :
  1. `email` : `trim()` puis minuscules ; longueur en octets ≤ 255 ; doit contenir `@` et `.` ; sinon `400 BAD_REQUEST` avec `message: "bad request: invalid email"`.
  2. `username` : `trim()` ; longueur en octets entre 3 et 50 inclus ; sinon `400` (`"bad request: username must be between 3 and 50 characters"`). Aucune contrainte de caractères autorisés.
  3. `password` : longueur en octets entre 8 et 128 inclus ; sinon `400` (`"bad request: password must be between 8 and 128 characters"`).
  4. Unicité `email` / `username` : violation PostgreSQL `23505` → `409 CONFLICT` (`message: "email or username already exists"`).
- **Effet** : hash Argon2id (`Argon2::default()`), création de l'utilisateur, émission immédiate d'une session (access token + refresh token stocké).
- **Réponse** : `201 Created` + `AuthTokensResponse` :

```json
{
  "access_token": "<jwt>",
  "refresh_token": "<64 hex>",
  "token_type": "Bearer",
  "expires_in": 900,
  "user": {
    "id": "<uuid>",
    "email": "mario@example.com",
    "username": "mario",
    "avatar_key": "Mario",
    "created_at": "2026-...",
    "updated_at": "2026-..."
  }
}
```

### 4.3 `POST /auth/login`

- **Auth** : aucune.
- **Corps JSON** : `{"email": "...", "password": "..."}`.
- **Comportement** :
  1. `email` est `trim()` + minuscules. Si `email` ou `password` est vide → `401 INVALID_CREDENTIALS` sans incrément du rate limit.
  2. Contrôle du rate limit Redis (voir § 6) ; si `attempts >= LOGIN_MAX_ATTEMPTS` → `429 RATE_LIMITED` (`message: "too many login attempts"`).
  3. Recherche par email puis vérification Argon2 du mot de passe. Email inconnu ou mot de passe faux → incrément du compteur d'échecs et `401 INVALID_CREDENTIALS` (`message: "invalid credentials"`). Le message est identique dans les deux cas.
  4. Succès → suppression de la clé Redis du compteur et émission d'une nouvelle paire de jetons.
- **Réponse** : `200 OK` + `AuthTokensResponse` (même forme qu'à l'inscription).

### 4.4 `POST /auth/refresh`

- **Auth** : aucune (le refresh token dans le corps fait foi).
- **Corps JSON** : `{"refresh_token": "<brut>"}`.
- **Comportement** :
  1. `trim()` du token ; vide → `401 UNAUTHORIZED`.
  2. Hash SHA-256 et recherche d'un enregistrement avec `revoked_at IS NULL AND expires_at > NOW()`. Absent/expiré/révoqué → `401 UNAUTHORIZED`.
  3. Révocation de l'ancien enregistrement (`revoked_at = NOW()`), puis émission d'une nouvelle paire (nouvel access token + nouveau refresh token stocké).
- **Réponse** : `200 OK` + `AuthTokensResponse`.
- **Partiel** : la rotation n'est pas atomique (recherche puis révocation puis émission en requêtes séparées). La **détection de réutilisation** d'un token déjà consommé n'existe pas : un ancien token révoqué retourne simplement `401` sans révoquer les jetons descendants.

### 4.5 `POST /auth/logout`

- **Auth** : aucune (le service révoque le refresh token fourni).
- **Corps JSON obligatoire** : `{}` ou `{"refresh_token": "..."}`. L'absence totale de corps ou un JSON invalide est rejetée par l'extracteur Axum `Json` (rejet `415/400/422` selon le cas) avant d'entrer dans le handler.
- **Comportement** : si `refresh_token` est présent et non vide après `trim`, révoque le token correspondant (`revoked_at = NOW()` s'il est encore actif). Sinon ne fait rien.
- **Réponse** : `204 No Content` (même si le token est inconnu, vide, déjà révoqué ou absent du JSON).
- **Écart** : le front envoie bien `{refresh_token}` mais l'access token courant n'est pas invalidé (JWT stateless) et il n'y a pas de liste noire.

### 4.6 `GET /users/me`

- **Auth** : en-tête `Authorization: Bearer <access_token>` obligatoire.
- **Comportement** : validation du JWT avec `JWT_PUBLIC_KEY_PEM`, `JWT_ISSUER`, `JWT_AUDIENCE` ; récupération de l'utilisateur par `sub`.
- **Réponse** : `200 OK` + `PublicUser` (mêmes champs que `user` dans `AuthTokensResponse`).
- **Erreurs** : `401 UNAUTHORIZED` si en-tête absent, préfixe autre que `Bearer ` (sensible à la casse), jeton vide, signature/claims invalides ou expirés ; `404 NOT_FOUND` si l'utilisateur n'existe plus.

### 4.7 `PATCH /users/me`

- **Auth** : identique à `GET /users/me`.
- **Corps JSON** : `{"username": "...", "avatar_key": "..."}` ; les deux champs sont optionnels et indépendants.
  - `username` fourni : `trim()` puis même validation que l'inscription (3..50 octets) ; doublon → `409 CONFLICT`.
  - `avatar_key` fourni : `trim()` ; doit être non vide et ≤ 100 octets (en octets), sinon `400 BAD_REQUEST` (`message: "bad request: invalid avatar_key"`). Aucune vérification de la liste des avatars connus côté serveur.
  - Corps `{}` accepté : met à jour `updated_at` et renvoie l'utilisateur inchangé.
- **Réponse** : `200 OK` + `PublicUser`.
- **Erreurs** : `400` validation, `401` jeton, `404` utilisateur absent, `409` conflit de pseudo.

### 4.8 `GET /users/{user_id}`

- **Auth** : en-tête `Authorization: Bearer <access_token>` obligatoire (tout utilisateur authentifié peut consulter le profil public d'un autre utilisateur).
- **Chemin** : `user_id` doit être un UUID valide (sinon rejet d'extracteur Axum).
- **Réponse** : `200 OK` + `UserProfile` : `{"id","username","avatar_key"}`.
- **Erreurs** : `401` jeton ; `404 NOT_FOUND` si utilisateur inconnu.

## 5. Format des erreurs

Les erreurs métier et d'authentification utilisent un JSON uniforme :

```json
{ "error": "CODE", "message": "texte" }
```

| Code HTTP | `error` | `message` (Display de `AuthError`) | Cas |
|---|---|---|---|
| 400 | `BAD_REQUEST` | `bad request: <détail>` | Validation email / pseudo / mot de passe / avatar |
| 401 | `INVALID_CREDENTIALS` | `invalid credentials` | Mauvais email ou mot de passe, champs vides |
| 401 | `UNAUTHORIZED` | `unauthorized` | Jeton absent/invalide/expiré, refresh inconnu/expiré/révoqué/vide |
| 404 | `NOT_FOUND` | `resource not found` | Utilisateur inexistant |
| 409 | `CONFLICT` | `email or username already exists` | Violation d'unicité SQL `23505` (y compris `PATCH /users/me`) |
| 429 | `RATE_LIMITED` | `too many login attempts` | Seuil d'échecs dépassé |
| 500 | `INTERNAL_ERROR` | `internal server error` | Erreur DB/Redis/crypto inattendue (détail journalisé, non exposé) |

Les rejets des extracteurs Axum (JSON malformé, UUID invalide, `Content-Type` incorrect) ne suivent pas ce format : ce sont les réponses texte/plain par défaut d'Axum.

## 6. Jetons et sécurité

### Access token JWT

- Algorithme : `RS256` (en-tête `alg: RS256`).
- Claims : `sub` (UUID utilisateur), `username`, `iss` (`JWT_ISSUER`), `aud` (`JWT_AUDIENCE`), `iat`, `exp` (`iat + ACCESS_TOKEN_TTL_SECS`).
- Vérification interne (sur `/users/me`, `/users/{id}`) : `Validation::new(Algorithm::RS256)` avec issuer et audience configurés. Un repli ES256 est présent dans le code mais incohérent avec la signature RS256 produite et inopérant en pratique ; il constitue un écart/dette (voir [écarts](../plans/ecarts-documentation-et-dette.md)).
- Les autres services (`community_service`, `chat_service`) vérifient le JWT via `shared_auth::JwtValidator` (RS256 uniquement).

### Refresh token

- Opaque : 32 octets aléatoires (`rand::rng().fill`), 64 caractères hexadécimaux.
- Stockage : hash SHA-256 hexadécimal dans `refresh_tokens.token_hash` (unique).
- Rotation : chaque refresh révoque l'ancien et en émet un nouveau.
- Logout : révoque le hash fourni s'il existe et est actif.

### Rate limiting de connexion

- Clé Redis : `auth:login_attempts:{email}` où `email` est normalisé (`trim` + minuscules).
- À chaque échec (email inconnu ou mot de passe faux) : `INCR` ; si le compteur passe à 1, `EXPIRE LOGIN_WINDOW_SECS`.
- Avant tentative : `GET` ; si valeur ≥ `LOGIN_MAX_ATTEMPTS` → `429 RATE_LIMITED`.
- Succès : `DEL` de la clé.
- **Fail-open** : toute erreur Redis (connexion impossible, lecture/écriture en échec) est ignorée et la tentative se poursuit.
- Non appliqué à `/auth/register`, `/auth/refresh`, `/auth/logout`, `/users/*`.
- Limite : la clé est basée sur l'email, donc un attaquant distribué peut cibler d'autres emails ou contourner par variation de casse/espaces (normalisés) ; une protection IP n'existe pas.

### Mots de passe

- Hash : `Argon2::default()` (Argon2id, paramètres par défaut de la crate `argon2`).
- Longueur contrôlée en **octets** (une chaîne UTF-8 multi-octets peut atteindre la borne plus tôt qu'en caractères).

### CORS

- Origines autorisées : `http://localhost:4200`, `http://localhost:8080` uniquement.
- Requêtes sans cookie (pas de `allow_credentials`) ; authentification par en-tête `Authorization`.

## 7. Observabilité, cycle de vie, limites

- **Logs** : `tracing_subscriber` JSON sur stdout, filtre `RUST_LOG` (défaut `info,auth_service=debug`). Erreurs DB et crypto journalisées avec `tracing::error!`.
- **Télémétrie OpenTelemetry** : **aucune** dans `auth_service` sur `main` ; le crate `shared_telemetry` n'est pas utilisé.
- **Probes** : seul `GET /health` (statique, sans dépendance). Pas de `/ready`.
- **Arrêt gracieux** : absent (`axum::serve(listener, app).await` sans `with_graceful_shutdown`).
- **Migrations** : exécutées automatiquement au démarrage via `sqlx::migrate!("./migrations")`.
- **Serveur gRPC** : absent (`AUTH_GRPC_ADDR` ignorée).

## 8. Matrice de statut

| Élément | Statut | Précision |
|---|---|---|
| Inscription / connexion / refresh rotatif / logout | Implémenté (`main`) | Voir endpoints ci-dessus |
| Profil `GET /users/me`, `PATCH /users/me`, `GET /users/{id}` | Implémenté (`main`) | |
| JWT RS256, Argon2id, hash SHA-256 des refresh | Implémenté (`main`) | |
| Rate limiting des connexions | Implémenté (`main`) | Fail-open, par email uniquement |
| `GET /health` | Implémenté (`main`) | Statique |
| Détection de réutilisation de refresh token | Non implémenté | Seule la révocation est faite |
| `GET /ready` | Conçu non développé (`objectif`) | Ajouté dans `objectif` |
| Arrêt gracieux | Conçu non développé (`objectif`) | Ajouté dans `objectif` |
| CORS configurable `CORS_ALLOWED_ORIGINS` | Conçu non développé (`objectif`) | `main` = 2 origines codées en dur |
| Clés PEM en fichiers (`*_FILE`, `JWT_PUBLIC_KEY_PATH`) | Conçu non développé (`objectif`) | `main` = variables PEM uniquement |
| Télémétrie OTLP | Non implémenté | Logs JSON seulement |
| Serveur gRPC (`AUTH_GRPC_ADDR`) | Écart / dette | Variable lue mais aucun serveur |
| Repli ES256 | Écart / dette | Code mort/incohérent |

## 9. Critères d'acceptation vérifiables

1. `POST /auth/register` avec des données valides renvoie `201`, un `AuthTokensResponse` avec `token_type: "Bearer"` et `expires_in` égal à `ACCESS_TOKEN_TTL_SECS`.
2. Un email ou pseudo déjà utilisé renvoie `409` avec `error: "CONFLICT"`.
3. Un mot de passe de moins de 8 octets renvoie `400` avec `error: "BAD_REQUEST"`.
4. Après 5 échecs de connexion pour un même email normalisé, la 6e tentative renvoie `429 RATE_LIMITED` même avec le bon mot de passe, jusqu'à expiration de la fenêtre.
5. Un refresh token valide est révoqué après usage et un nouveau couple est émis ; réutiliser l'ancien renvoie `401 UNAUTHORIZED`.
6. `POST /auth/logout` sans corps JSON est rejeté par Axum ; avec `{}` ou un `refresh_token` valide, il renvoie `204` et révoque le token fourni.
7. `GET /users/me` sans en-tête `Authorization: Bearer ...` renvoie `401` avec `error: "UNAUTHORIZED"`.
8. `GET /users/{id}` renvoie uniquement `id`, `username`, `avatar_key` (pas d'email).
