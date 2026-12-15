# Documentation du projet Mario Chat

Cette documentation décrit l'état **réel de la branche `main`** du dépôt `projet_mario_chat` (commit de référence `58fd849`, 15 décembre 2026). Elle sert de documentation de reprise pour une équipe qui découvrirait le projet.

> **Règle de lecture.** Le code de `main` est la source de vérité. Les documents signalent explicitement les écarts entre le code, les README et les branches non fusionnées. Les éléments présents uniquement dans une autre branche sont dans la section « conçu mais non développé » et ne doivent pas être considérés comme livrés sur `main`.

## Arborescence

| Document | Contenu |
|---|---|
| [`architecture/vue-ensemble.md`](architecture/vue-ensemble.md) | Contexte, services, flux, routage, déploiement |
| [`architecture/modele-donnees.md`](architecture/modele-donnees.md) | Schémas PostgreSQL, Redis, contrats de données |
| [`architecture/securite.md`](architecture/securite.md) | Authentification, autorisations, secrets, menaces, marges de durcissement |
| [`architecture/temps-reel.md`](architecture/temps-reel.md) | WebSocket, présence, Redis Pub/Sub, gRPC Realtime |
| [`decisions/`](decisions/) | 9 ADR (Architecture Decision Records) |
| [`rfc/`](rfc/) | 6 RFC de conception et de convergence |
| [`specifications/`](specifications/) | Spécifications détaillées par composant et contrats inter-services |
| [`user-stories/user-stories.md`](user-stories/user-stories.md) | Histoires utilisateur, critères d'acceptation et traçabilité |
| [`plans/plan-implementation.md`](plans/plan-implementation.md) | Plan de reprise / feuille de route |
| [`plans/fonctionnalites-non-developpees.md`](plans/fonctionnalites-non-developpees.md) | Inventaire détaillé du conçu non livré (branche `objectif`) |
| [`plans/ecarts-documentation-et-dette.md`](plans/ecarts-documentation-et-dette.md) | Écarts doc/code, bugs connus, dette technique |
| [`ops/exploitation-locale.md`](ops/exploitation-locale.md) | Lancement, configuration, diagnostic, sécurité locale |

## Synthèse de l'état de `main`

- **4 composants exécutables** : `auth_service` (Rust/Axum/PostgreSQL/Redis), `community_service` (Rust/Axum/PostgreSQL/Redis/WebSocket + serveur gRPC Realtime), `chat_service` (Rust/Axum/PostgreSQL + client gRPC), `front` (Angular 22 standalone).
- **1 passerelle** : Traefik v3.2 exposant `/api/*` et `/ws`, plus un dashboard sur le port 8090.
- **3 bases PostgreSQL isolées** : `identity_db`, `community_db`, `messaging_db`, sur une seule instance PostgreSQL 16 (script d'init). Aucune clé étrangère inter-bases.
- **1 Redis** : rate limiting des connexions, présence (TTL 45 s), bus Pub/Sub des événements de salon.
- **Sécurité** : JWT RS256 signés par `auth_service`, refresh tokens opaques hachés SHA-256 et rotatifs, Argon2id pour les mots de passe, token de service interne `x-internal-token` entre `chat_service` et `community_service`.
- **Temps réel** : `chat_service` publie via gRPC vers `community_service`, qui diffuse par Redis Pub/Sub vers les sessions WebSocket locales abonnées à un salon.
- **Niveau de maturité** : le parcours nominal fonctionne, mais les tests sont très limités (6 tests unitaires Rust, 1 spec front générée et probablement obsolète), l'observabilité est partielle, et plusieurs contrats/documentations sont incohérents. Voir [`plans/ecarts-documentation-et-dette.md`](plans/ecarts-documentation-et-dette.md).

## Branches et statut

| Branche | Statut | Remarque |
|---|---|---|
| `main` | Référence | Documentation produite à partir de cette branche |
| `objectif` (`2d9de3b`) | Non fusionnée | Branche « cible » avec un README complet, un script E2E, un script de génération de clés et des choix de contrats différents. Inventoriée dans [`plans/fonctionnalites-non-developpees.md`](plans/fonctionnalites-non-developpees.md). |
| `local/integration-test` | Ancienne branche d'intégration | Ne contient pas de fonctionnalité nouvelle par rapport à `main` ; ne pas utiliser comme référence. |
| `origin/feat/ia1-infra-setup` | Intégrée à `main` | Infrastructure Traefik/Postgres/Compose reprise dans `main`. |

## Conventions de statut utilisées

- **Implémenté (`main`)** : comportement vérifié dans le code de `main`.
- **Partiel (`main`)** : présent mais avec une limite fonctionnelle ou un cas non couvert.
- **Conçu non développé (`objectif`)** : présent sur la branche `objectif` uniquement, avec les fichiers et règles connus pour permettre la reprise.
- **Écart / dette** : affirmation d'un README ou commentaire contredite par le code de `main`.

## Documents de décision (index rapide)

### ADR
- [ADR-001](decisions/ADR-001-microservices-rust-axum.md) — Microservices Rust/Axum et workspace partagé
- [ADR-002](decisions/ADR-002-isolation-postgresql-par-service.md) — Isolation PostgreSQL par service
- [ADR-003](decisions/ADR-003-jwt-rs256-et-refresh-rotatif.md) — JWT RS256 et refresh tokens rotatifs
- [ADR-004](decisions/ADR-004-passerelle-traefik.md) — Passerelle unique Traefik
- [ADR-005](decisions/ADR-005-decoupage-community-chat-et-api-interne.md) — Découpage community/chat et API interne
- [ADR-006](decisions/ADR-006-temps-reel-websocket-redis-grpc.md) — Temps réel WebSocket / Redis / gRPC
- [ADR-007](decisions/ADR-007-contrats-partages-et-telemetrie.md) — Contrats partagés et télémétrie
- [ADR-008](decisions/ADR-008-frontend-angular-standalone.md) — Frontend Angular standalone et signals
- [ADR-009](decisions/ADR-009-configuration-secrets-env.md) — Configuration et secrets par variables d'environnement

### RFC
- [RFC-001](rfc/RFC-001-authentification-sessions-profil.md) — Authentification, sessions et profil
- [RFC-002](rfc/RFC-002-communautes-roles-salons-invitations.md) — Communautés, rôles, salons et invitations
- [RFC-003](rfc/RFC-003-messagerie-read-states.md) — Messagerie, historique et états de lecture
- [RFC-004](rfc/RFC-004-temps-reel.md) — Temps réel : WebSocket, présence et gRPC
- [RFC-005](rfc/RFC-005-contrats-evenements-et-convergence.md) — Contrats d'événements et convergence `main` / `objectif`
- [RFC-006](rfc/RFC-006-exploitation-observabilite-configuration.md) — Exploitation, probes, observabilité et configuration
