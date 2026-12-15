# Architecture — sécurité

Ce document décrit les mécanismes effectivement présents sur `main`, les frontières de confiance, et les limites/risques connus. Il ne remplace pas un audit.

## 1. Frontières de confiance

```mermaid
flowchart TB
    subgraph Public["Zone publique (navigateur)"]
        Browser["SPA Angular\nlocalStorage: access + refresh tokens"]
    end
    subgraph Edge["Passerelle"]
        Traefik["Traefik :8080\n(strip /api)"]
        Dash["Dashboard Traefik :8090\napi.insecure=true"]
    end
    subgraph Services["Réseau Docker mario_net"]
        Auth["auth_service :8081"]
        Comm["community_service :8082 / gRPC :50051"]
        Chat["chat_service :8083"]
    end
    subgraph Data["Données"]
        PG[(PostgreSQL\n3 bases)]
        Redis[(Redis)]
    end

    Browser -->|"Bearer JWT / refresh token en JSON"| Traefik
    Traefik --> Auth
    Traefik --> Comm
    Traefik --> Chat
    Traefik -.->|"/ws"| Comm
    Dash -.->|"accès direct sans auth"| Traefik
    Auth --> PG
    Comm --> PG
    Chat --> PG
    Auth --> Redis
    Comm --> Redis
    Chat -->|"HTTP + gRPC\nx-internal-token"| Comm
```

- Les routes `/internal/*` et le serveur gRPC ne sont pas exposés par Traefik ; ils ne sont accessibles que depuis le réseau Docker (ou l'hôte via les ports publiés des services, ce qui est le cas sur `main` pour `community_service:8082` et `auth_service:8081`).
- Le dashboard Traefik est exposé sans authentification sur `8090` sur `main` (`api.insecure: true`).

## 2. Authentification et sessions (`auth_service`)

### 2.1 Mots de passe
- Hachage `Argon2::default()` (Argon2id, sel aléatoire par hash, format PHC `$argon2id$...`).
- Validation à l'inscription : email non vide, ≤ 255 octets, contenant `@` et `.` ; username trimé de 3 à 50 octets ; mot de passe de 8 à 128 octets. Aucune politique de complexité.
- `PATCH /users/me` permet de changer `username` (mêmes règles) et `avatar_key` (non vide, ≤ 100 octets) ; pas de changement d'email ni de mot de passe.

### 2.2 JWT d'accès
- Algorithme annoncé et signé : **RS256** (`Header::new(Algorithm::RS256)`), clé privée PEM RSA (`JWT_PRIVATE_KEY_PEM`).
- Claims : `sub` (UUID utilisateur), `username`, `iss` (`JWT_ISSUER`, défaut `mario-chat-auth`), `aud` (`JWT_AUDIENCE`, défaut `mario-chat-services`), `iat`, `exp`.
- Durée : `ACCESS_TOKEN_TTL_SECS` (défaut 900 s). `expires_in` dans la réponse = cette durée.
- Validation dans `shared_auth::JwtValidator` : RS256 uniquement, vérifie signature, `exp`, `iss`, `aud`, et exige la présence de `sub`, `exp`, `iss`, `aud`. `username` et `iat` sont désérialisés mais non vérifiés comme obligatoires.
- Particularité du code `auth_service` : `extract_user_id_from_bearer` et l'émission contiennent un repli EC/ES256 (`from_ec_pem`, validation ES256) incohérent avec l'en-tête RS256 imposé ; le chemin nominal est RS256. À nettoyer.

### 2.3 Refresh tokens
- Token opaque aléatoire : 32 octets générés par `rand::rng()`, encodés en hexadécimal (64 caractères).
- Stockage : SHA-256 hexadécimal dans `refresh_tokens.token_hash` (unique), avec `user_id`, `expires_at`, `revoked_at`, `created_at`.
- Durée : `REFRESH_TOKEN_TTL_DAYS` (défaut 7 jours).
- **Rotation** : `POST /auth/refresh` avec `{ "refresh_token": "..." }` cherche un jeton non révoqué et non expiré, marque l'ancien révoqué (`revoked_at = NOW()`), puis émet une nouvelle paire et retourne la réponse complète (`access_token`, `refresh_token`, `token_type`, `expires_in`, `user`).
- **Absence de transport cookie** : le refresh token est renvoyé dans le corps JSON et stocké par le frontend dans `localStorage`. Le README de `auth_service` affirme à tort un cookie `HttpOnly`.
- **Absence de détection de réutilisation** : un refresh token déjà rotaté est simplement refusé (401) ; aucune révocation en cascade de la famille de jetons n'est déclenchée.
- **Course possible** : la recherche et la révocation ne sont pas dans une transaction/verrou ; deux refresh concurrents avec le même jeton pourraient tous deux réussir la lecture avant révocation et émettre deux nouveaux jetons. À corriger avec `UPDATE ... WHERE token_hash = $1 AND revoked_at IS NULL RETURNING ...` ou transaction verrouillée.
- `POST /auth/logout` accepte un corps JSON optionnel `{refresh_token?}` ; s'il est fourni et non vide, révoque par hash. Répond toujours 204. Le corps JSON est requis par l'extracteur Axum même si le champ est optionnel (envoyer `{}` pour un logout sans jeton).

### 2.4 Rate limiting connexion
- Contrôle avant vérification : `GET auth:login_attempts:{email}` ; si compteur ≥ `LOGIN_MAX_ATTEMPTS` (défaut 5) → 429 `RATE_LIMITED`.
- Chaque échec (email inconnu ou mauvais mot de passe) fait `INCR` ; au premier incrément, `EXPIRE LOGIN_WINDOW_SECS` (défaut 300 s).
- Connexion réussie : `DEL` de la clé.
- **Fail-open** : toute erreur Redis (connexion ou lecture/écriture) est ignorée et laisse passer la tentative. Pas de rate limiting sur `/auth/register`, `/auth/refresh`, ni `/auth/logout` sur `main`.

### 2.5 CORS (auth)
- Origines autorisées codées en dur dans `main.rs` : `http://localhost:4200`, `http://localhost:8080`.
- Méthodes : GET, POST, PUT, PATCH, DELETE, OPTIONS. En-têtes : `CONTENT_TYPE`, `AUTHORIZATION`, `ACCEPT`.
- Non configurable par variable d'environnement sur `main` (la branche `objectif` ajoute `CORS_ALLOWED_ORIGINS`).

## 3. Autorisations métier (`community_service`)

### 3.1 Rôles et règles

| Action | Non-membre | `member` | `moderator` | `owner` |
|---|---|---|---|---|
| Voir annuaire public (`GET /communities`) | 401 sans JWT ; sinon oui (communautés publiques uniquement) | oui | oui | oui |
| Voir communauté publique (`GET /communities/{id}`) | 401 sans JWT ; sinon oui | oui | oui | oui |
| Voir communauté privée | non (403) | oui | oui | oui |
| Modifier / supprimer communauté | non | non (403) | non (403) | oui |
| Lister salons | 403 | oui (hors `moderator_only`) | oui (tous) | oui (tous) |
| Créer / modifier / supprimer salon | 403 | 403 | oui | oui |
| Rejoindre communauté publique | oui (si publique, 201 ; 403 si privée) | déjà membre (409) | — | — |
| Rejoindre par code | si code valide (404 sinon ; 403 n'est pas utilisé ici) | déjà membre (409) | — | — |
| Quitter | non (404 si pas membre) | oui | oui | non (400) |
| Régénérer le code d'invitation | 403 | 403 | oui | oui (et fonctionne aussi sur publique sur `main`) |
| Lister les membres | 403 | oui | oui | oui |
| Changer un rôle | 403 | 403 | 403 | oui (cible ≠ soi, nouveau rôle ≠ owner) |
| Exclure un membre | 403 | 403 | seulement un `member` | `moderator` ou `member` |

### 3.2 Permissions de salon calculées par `community_service`

Endpoint interne `GET /internal/channels/{channel_id}/permissions/{user_id}` (protégé par `x-internal-token`) :

```text
is_member = adhésion existante (canal et communauté actifs)
is_staff  = rôle ∈ {owner, moderator}
can_read  = is_member && (visibility == standard || is_staff)
can_post  = can_read && (channel_type == discussion || is_staff)
can_moderate_messages = is_staff
```

Conséquences :
- Un salon `moderator_only` est invisible pour un `member` dans la liste et refuse `can_read`.
- Un salon `announcement` est lisible par tous les membres mais seuls les `owner`/`moderator` peuvent y publier.
- `can_moderate_messages` est vrai pour tout staff, même sur un salon `standard` / `discussion`, et permet de supprimer les messages des autres via `chat_service`.

### 3.3 Contrôle des rôles dans les salons et messages
- `chat_service` ne stocke aucun rôle : chaque requête message/read-state/non-lus appelle l'endpoint interne de permissions.
- `DELETE /channels/{id}/messages/{message_id}` : exige `can_read` (403 sinon) ; l'auteur ou un utilisateur avec `can_moderate_messages = true` peut supprimer (soft delete).
- `GET /channels/{id}/messages`, `GET/PUT read-state`, `GET unread-count` : exigent `can_read`.
- `POST /channels/{id}/messages` : exige `can_post`.
- WebSocket `SUBSCRIBE` : vérifie en SQL que le salon et la communauté ne sont pas supprimés et que l'utilisateur est membre (standard) ou staff (`moderator_only`). `TYPING_START` exige un abonnement préalable à la session.

### 3.4 Jetons internes
- `community_service` et `chat_service` partagent un secret `INTERNAL_SERVICE_TOKEN` (exigé non vide par Compose et par la config de `chat_service` ; `community_service` le lit dans l'environnement).
- HTTP interne : en-tête `x-internal-token`, comparaison à temps constant (`constant_time_eq`), valeur attendue lue **à chaque requête** dans l'environnement par le middleware HTTP de `community_service`.
- gRPC : métadonnée `x-internal-token`, intercepteur `InternalTokenInterceptor` dans `community_service` ; le jeton attendu est lu **au démarrage** du serveur gRPC. Un jeton vide rejette tous les appels (avertissement loggé). `chat_service` envoie la métadonnée depuis `INTERNAL_SERVICE_TOKEN`.
- `auth_service` ne participe pas aux appels internes.

## 4. Sécurité du WebSocket
- Le handshake WebSocket n'est pas authentifié par en-tête : le serveur envoie `HELLO`, le client envoie `IDENTIFY {token}` (access JWT) dans les 45 s (timeout heartbeat). Toute trame texte/ Ping/Pong réinitialise le timeout.
- Sur `main`, une session peut envoyer plusieurs `IDENTIFY` et changer d'utilisateur (écrasement de `current_user_id` et `hub.set_user`). La branche `objectif` interdit ce changement.
- `UNSUBSCRIBE` ne vérifie pas l'identité ni l'appartenance (retire seulement la session de l'ensemble local).
- `PRESENCE_UPDATE` exige `IDENTIFY`, mais aucune vérification de rôle supplémentaire n'est nécessaire.
- À la fermeture, la présence est mise `Offline` (suppression de la clé Redis) même si l'utilisateur possède d'autres sessions ou si une autre instance a une session ouverte : ce n'est pas un comptage de sessions.

## 5. Risques et marges de durcissement (état `main`)

| Sujet | Constat dans le code | Recommandation |
|---|---|---|
| Stockage des jetons | Access et refresh tokens dans `localStorage` (vulnérables au XSS) | Envisager cookies `HttpOnly`/`Secure`/`SameSite`, ou au minimum une politique CSP stricte et éviter les injections |
| Refresh | Pas de détection de réutilisation, rotation non atomique | Transaction/UPDATE conditionnel + révocation de famille en cas de réutilisation |
| Rate limiting | Seulement login, fail-open, clé par email (énumération impossible à bloquer par IP) | Ajouter limites par IP + register/refresh, décider fail-open/fermé |
| Validation email | Vérification naïve `@` et `.` | Validation plus stricte ou vérification d'email |
| CORS | Origines codées en dur côté auth ; aucun CORS sur community/chat | Configurer par environnement si appel direct hors Traefik ; garder same-origin via Traefik en prod |
| Dashboard Traefik | `api.insecure: true`, port 8090 publié, aucune auth | Repasser en `insecure: false` + routeur avec auth basique, comme sur `objectif` |
| Bases/Redis exposés | Ports 5432 et 6379 publiés sur toutes les interfaces hôte sur `main` | Restreindre à `127.0.0.1` (déjà fait sur `objectif`) ou supprimer l'exposition |
| Secrets | Clés PEM/`INTERNAL_SERVICE_TOKEN` dans `.env` ; `.env.example` laisse `INTERNAL_SERVICE_TOKEN` vide et un `JWT_AUDIENCE=mario-chat` différent du défaut Compose `mario-chat-services` | Fournir un vrai modèle + génération de secrets ; aligner audience/issuer partout |
| Services publiés | `auth_service` et `community_service` publiés sur l'hôte en clair HTTP | En prod, n'exposer que Traefik (TLS) |
| Rabbit hole JWT | Repli ES256 incohérent dans `auth_service` | Supprimer le code mort ou standardiser réellement l'algorithme |
| WebSocket | Session ré-identifiable, présence multi-session incorrecte, pas de reconnexion Pub/Sub | Voir [`temps-reel.md`](temps-reel.md) |
| Erreurs internes | `AppError::Internal` masque le détail (bon point) mais les rejets Axum (JSON/UUID) ne suivent pas le format ProblemDetails | Uniformiser les réponses d'erreur |
