# ADR-002 — Isolation PostgreSQL par service sur une instance unique

- **Statut** : Accepté (rétro-documenté depuis `main`)
- **Date** : 2026-12-15

## Contexte

Trois services ont des données de nature différente : identité/sessions (`auth_service`), communautés/salons/adhésions (`community_service`), messages/états de lecture (`chat_service`). Le projet devait rester simple à lancer localement tout en appliquant le principe « chaque service possède ses données ».

## Décision

- Démarrer **une seule instance PostgreSQL 16** dans Compose, avec trois bases et trois rôles logiques :
  - `identity_db` / `auth_service` ;
  - `community_db` / `community_service` ;
  - `messaging_db` / `chat_service`.
- Créer rôles et bases via `infrastructure/postgres/init/01-create-databases.sh`, exécuté au premier démarrage du volume. Le script accorde `pgcrypto` et révoque `public` sur chaque base.
- Laisser chaque service exécuter ses propres migrations SQLx au démarrage (`sqlx::migrate!`).
- **Interdire les clés étrangères inter-bases** : `messages.author_id`, `community_members.user_id`, `communities.owner_id`, `messages.channel_id`, etc. sont des UUID sans FK. L'intégrité est assurée par les services (JWT pour l'identité, appels internes `chat_service → community_service` pour l'appartenance et les permissions).
- Ne pas partager de schéma ni de client SQL entre services : chaque binaire reçoit uniquement l'URL de sa base via `DATABASE_URL`.

## Alternatives envisagées

- **Une instance PostgreSQL par service** : isolation physique maximale, mais lourde localement (trois conteneurs, trois volumes) et inutile pour un projet mono-machine.
- **Base unique et schéma unique** : plus simple pour les jointures et l'intégrité référentielle, mais crée un couplage fort et contredit l'autonomie des services.
- **Clés étrangères inter-bases via FDW** : complexité opérationnelle disproportionnée et dépendance réseau synchrone entre services.
- **Bases NoSQL** : adaptées au chat mais moins pertinentes pour les relations rôles/adhésions et déjà écartées par l'équipe.

## Conséquences

### Positives

- Frontières de propriété claires : un service ne lit jamais les tables d'un autre.
- Lancement local en un seul conteneur PostgreSQL ; script d'init unique.
- Les migrations restent locales à chaque service et versionnées avec lui.

### Négatives / risques

- **Pas d'intégrité référentielle** : un utilisateur supprimé côté auth laisse des `owner_id`/`author_id` orphelins ; un salon supprimé logiquement peut encore avoir des messages en base.
- **Couplage applicatif** : `chat_service` appelle `community_service` à chaque requête pour vérifier les droits, ce qui ajoute une dépendance de disponibilité.
- **Script d'init fragile** : les noms de rôles, bases et mots de passe sont interpolés directement dans du SQL shell ; les changements de mot de passe dans `.env` après création du volume ne sont pas propagés.
- Sur `main`, les ports PostgreSQL (`5432`) et Redis (`6379`) sont publiés sur toutes les interfaces de l'hôte, alors que `objectif` les restreint à `127.0.0.1`.
- Aucune contrainte de cohérence (UUID invalide, utilisateur inexistant) n'est testée par des tests d'intégration sur `main`.
