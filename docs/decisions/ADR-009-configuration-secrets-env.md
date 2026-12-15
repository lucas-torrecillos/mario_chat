# ADR-009 — Configuration et secrets par variables d'environnement

- **Statut** : Accepté (rétro-documenté depuis `main`)
- **Date** : 2026-12-15

## Contexte

Les services doivent tourner en local (Docker Compose) et hors Docker (cargo run/npm), avec des paramètres différents (URL de bases, clés JWT, jetons internes, ports). Le dépôt est public/partagé : les secrets réels ne doivent pas y être versionnés.

## Décision

- Configurer chaque service **exclusivement par variables d'environnement**, lues au démarrage dans un `Config::from_env()` / `AppConfig::from_env()` :
  - `DATABASE_URL`, `REDIS_URL`, `PORT`/`HOST` (ou `AUTH_HTTP_ADDR`) ;
  - `JWT_PRIVATE_KEY_PEM`, `JWT_PUBLIC_KEY_PEM`, `JWT_ISSUER`, `JWT_AUDIENCE` ;
  - `ACCESS_TOKEN_TTL_SECS`, `REFRESH_TOKEN_TTL_DAYS`, `LOGIN_MAX_ATTEMPTS`, `LOGIN_WINDOW_SECS` ;
  - `INTERNAL_SERVICE_TOKEN` (HTTP et gRPC côté `community_service`, HTTP+gRPC côté `chat_service`) ;
  - `COMMUNITY_SERVICE_URL`, `REALTIME_SERVICE_URL`, `GRPC_ADDR`, `RUST_LOG`, endpoints OTLP.
- Fournir un fichier `.env.example` documenté et un `.env` local non versionné (`.gitignore`).
- Utiliser l'interpolation Docker Compose avec valeurs par défaut pour les paramètres non secrets et `${VAR:?message}` pour les secrets obligatoires (`INTERNAL_SERVICE_TOKEN`), ainsi que `${JWT_PRIVATE_KEY_PEM}` / `${JWT_PUBLIC_KEY_PEM}` (sans valeur par défaut).
- Ne pas monter de fichier de configuration métier ni de coffre-fort de secrets ; les clés PEM sont passées en variables d'environnement sur `main`.

## Alternatives envisagées

- **Fichiers TOML/YAML par service** : lisibles mais moins adaptés aux conteneurs et à la surcharge par environnement.
- **Vault/Secrets Manager** : sûr pour la production mais ajoute un composant et une complexité de démarrage importants pour un projet local.
- **Docker secrets / fichiers montés** : `objectif` s'en rapproche avec `JWT_*_PEM_FILE` et `scripts/generate-keys.mjs` écrivant `infrastructure/keys/`, mais ce n'est pas implémenté sur `main`.
- **Valeurs codées en dur** : rejeté pour raisons de sécurité et de portabilité.

## Conséquences

### Positives

- Déploiement 12-factor simple ; un même binaire fonctionne en local et en conteneur.
- Les secrets ne sont pas dans le code source ; Compose échoue explicitement si `INTERNAL_SERVICE_TOKEN` manque.
- Variables majoritairement explicites et faciles à surcharger dans les tests.

### Négatives / risques

- **`.env.example` incohérent avec `main`** : `INTERNAL_SERVICE_TOKEN=` est vide, `JWT_AUDIENCE=mario-chat` alors que les défauts Compose/services sont `mario-chat-services`, et les clés PEM y figurent avec des placeholders non fonctionnels.
- **Clés PEM multiligne** : `main` attend les PEM dans des variables d'environnement, ce qui est peu pratique dans `.env` ; `objectif` ajoute `JWT_*_PEM_FILE` et un chargeur `load_pem` avec support de `\n` échappés.
- **Validation hétérogène** : certains nombres invalides retombent silencieusement sur les défauts (`access_token_ttl_secs`), d'autres variables obligatoires font échouer le démarrage.
- **Secrets en clair** dans l'environnement des conteneurs et dans `.env` local ; risque de commit accidentel ou de fuite via `docker inspect`.
- **Ports et valeurs par défaut divergents** : `AUTH_HTTP_ADDR` par défaut `0.0.0.0:8080` dans `Config` mais Compose force `8081` ; `JWT_ISSUER`/`JWT_AUDIENCE` ont des défauts différents entre `Config` et `load_jwt_validator` de `community_service`.
- L'observabilité dépend aussi de variables (`OTLP_ENDPOINT` vs `OTEL_EXPORTER_OTLP_ENDPOINT`) non harmonisées.
