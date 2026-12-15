# ADR-007 — Contrats partagés et télémétrie OpenTelemetry

- **Statut** : Accepté (rétro-documenté depuis `main`)
- **Date** : 2026-12-15

## Contexte

Les services échangent des événements temps réel (via gRPC puis WebSocket) et doivent valider les mêmes JWT. Sans définition commune, les formats JSON et les claims divergent facilement entre producteur Rust, consommateur Rust et client TypeScript. Par ailleurs, le projet souhaite exposer des traces distribuées vers un collecteur OTLP.

## Décision

- Créer trois crates partagées dans le workspace :
  - **`shared/contracts`** : `PresenceStatus`, `PresenceUpdate`, `TypingIndicator`, `MessageCreated`, `MessageDeleted`, `RealtimeEvent` (enum Serde tagué `type`/`payload`) et le module proto `realtime.v1` généré par `tonic-build` (`build.rs`, feature `grpc`).
  - **`shared/auth`** : `AccessTokenClaims` et `JwtValidator` (RS256, vérification issuer/audience/exp, claims requis `sub`, `exp`, `iss`, `aud`).
  - **`shared/telemetry`** : `init_telemetry(service_name, otlp_endpoint)` configure le propagateur W3C, un exportateur OTLP tonic, un `TracerProvider` avec batch exporter et sampler `AlwaysOn`, et un subscriber `tracing` avec couche OpenTelemetry + logs (JSON en prod, filtre `RUST_LOG`). `TelemetryGuard` force le flush à l'arrêt.
- Définir le service gRPC dans `back/proto/realtime.proto` (`PublishEvent`, `GetPresences`, `DisconnectUser`) et le compiler via `tonic-build`.
- Sur `main`, la télémétrie est initialisée :
  - dans `chat_service` si `OTEL_EXPORTER_OTLP_ENDPOINT` est non vide, sinon logs `tracing_subscriber` simples ;
  - dans `community_service` si `OTLP_ENDPOINT` est non vide, sinon logs JSON ;
  - **pas** dans `auth_service`, qui se contente de logs JSON `tracing_subscriber`.

## Alternatives envisagées

- **OpenAPI / JSON Schema + génération** : adapté aux API HTTP, mais n'aurait pas couvert les événements WebSocket et les messages gRPC sans outillage supplémentaire.
- **Types dupliqués dans chaque service** : plus simple à court terme, mais risque élevé de divergence (déjà observé entre `main` et `objectif`).
- **Zéro télémétrie** : logs uniquement, suffisant pour un projet local mais insuffisant pour tracer les appels inter-services.
- **Collecteur OpenTelemetry + Jaeger/Tempo** : cible naturelle, mais aucun collecteur n'est démarré dans `compose.yaml` sur `main`.

## Conséquences

### Positives

- Les variantes d'événements et les claims JWT sont compilés dans tous les services Rust, avec un test de sérialisation possible côté crate partagé.
- Le proto gRPC est la référence unique pour les clients/serveurs.
- La télémétrie est optionnelle et n'empêche pas le démarrage sans collecteur.

### Négatives / risques

- **Pas de source de vérité pour le frontend** : les types TypeScript (`front/src/app/core/services/realtime.service.ts`, `models/*.ts`) sont écrits à la main et doivent être alignés manuellement.
- **Divergence `main` / `objectif`** : le contrat d'événements change de noms (`MessageCreate` → `MessageCreated`, `type` en SCREAMING_SNAKE_CASE) et de champs (`id` → `message_id`, ajout `author_id`/`deleted_by`) ; les deux extrémités doivent être migrées ensemble.
- **Variables d'environnement incohérentes** : `OTLP_ENDPOINT` (`community_service`) vs `OTEL_EXPORTER_OTLP_ENDPOINT` (`chat_service`) ; `auth_service` n'exporte rien.
- **Propagation incomplète** : `PublishEventRequest.trace_parent` est toujours envoyé vide et ignoré par le serveur ; les appels HTTP internes n'injectent pas d'en-tête de trace. Les traces ne sont donc pas réellement distribuées.
- **Pas de métriques** : seules des traces/logs sont configurés ; aucun endpoint Prometheus.
- Le `build.rs` / proto nécessite `protoc` ou une chaîne de build compatible dans l'image Docker.
