# ADR-001 — Microservices Rust/Axum et workspace Cargo partagé

- **Statut** : Accepté (rétro-documenté depuis `main`)
- **Date** : 2026-12-15

## Contexte

Mario Chat doit fournir une messagerie temps réel avec comptes, communautés, salons, messages et présence. Le dépôt `main` contient trois services backend distincts (`auth_service`, `community_service`, `chat_service`) et un frontend Angular. Le choix technologique devait permettre une compilation statique, des performances prévisibles pour les WebSockets et un partage de contrats entre services.

## Décision

- Écrire les trois services en **Rust** (édition 2024) avec **Axum** pour HTTP, **SQLx** pour PostgreSQL, **tonic** pour gRPC et **tracing** pour les logs.
- Regrouper ces services dans un **workspace Cargo unique** (`back/Cargo.toml`) avec trois crates métier (`auth_service`, `community_service`, `chat_service`) et trois crates partagées :
  - `shared/contracts` : structures d'événements temps réel (`RealtimeEvent`, `PresenceUpdate`, etc.) et module proto généré (`feature = "grpc"`), build via `tonic-build` ;
  - `shared/auth` : `JwtValidator` RS256 et `AccessTokenClaims` ;
  - `shared/telemetry` : initialisation OpenTelemetry OTLP et logs `tracing`.
- Construire une image Docker par service avec un builder `rust:1.94-bookworm` et une image d'exécution `debian:bookworm-slim` (les Dockerfile copient tout `back/` pour satisfaire le workspace).

## Alternatives envisagées

- **Monolithe Axum** : plus simple à déployer et à tester, mais contraire à l'objectif pédagogique d'architecture microservices et au découpage par bases.
- **Node.js/NestJS** : écosystème plus familier pour le frontend, mais typage moins fort sur les contrats partagés et intérêt moindre pour le temps réel Rust.
- **Go** : bon compromis pour les WebSockets, mais n'apportait pas le partage de crates et le typage générique déjà choisis par l'équipe.
- **Workspace multi-dépôts** : isole mieux les versions, mais complique les changements de contrat et la CI ; le monorepo a été préféré pour un projet d'école.

## Conséquences

### Positives

- Contrats d'événements et validation JWT partagés, donc cohérents à la compilation tant que les services utilisent la même version du workspace.
- Typage fort des DTO, des erreurs et des requêtes SQL.
- Images autonomes, pas de runtime lourd côté services.

### Négatives / risques

- Tout changement dans `shared/contracts` impacte les trois services et le frontend (qui duplique les types TypeScript à la main).
- Les Dockerfile reconstruisent le workspace entier à chaque service (temps de build et taille de contexte) ; `objectif` ajoute des `.dockerignore` et des Dockerfile plus ciblés, non présents sur `main`.
- Aucune CI n'est présente sur `main` ; les tests se limitent à 6 tests unitaires Rust (4 sur `resolve_invite_code`, 2 sur `constant_time_eq`).
- Le crate `shared/telemetry` n'est pas utilisé par `auth_service` sur `main`, ce qui crée une asymétrie d'observabilité.
